//! Everything IPC message framing (WM_COPYDATA / COPYDATASTRUCT), pure logic.
//!
//! Phase 1a target: encode/decode the Everything SDK query messages sent via
//! WM_COPYDATA to its hidden window, per docs/SEARCH.md. IPC-only — never HTTP,
//! never auto-start Everything. The actual send is behind a trait; tests verify
//! framing hermetically on Linux without a real Everything process.
//!
//! # Wire format
//!
//! A query is an `EVERYTHING_IPC_QUERYW` message (`dwData = 2`) whose payload
//! is a packed little-endian header followed by a NUL-terminated UTF-16 search
//! string:
//!
//! ```text
//! offset 0  u32 reply_hwnd
//! offset 4  u32 reply_copydata_message
//! offset 8  u32 search_flags
//! offset 12 u32 offset
//! offset 16 u32 max_results
//! offset 20 UTF-16LE search string + NUL
//! ```
//!
//! The reply (`dwData = reply_copydata_message`) is a packed `EVERYTHING_IPC_LISTW`
//! header, an array of `EVERYTHING_IPC_ITEMW` records, then a pool of UTF-16
//! strings referenced by byte offset from the start of the payload:
//!
//! ```text
//! offset 0  u32 total_folders
//! offset 4  u32 total_files
//! offset 8  u32 total_items
//! offset 12 u32 num_folders
//! offset 16 u32 num_files
//! offset 20 u32 num_items
//! offset 24 u32 offset (paging)
//! offset 28 [item; 12 bytes each]
//!              u32 flags            (bit 0 = folder, bit 1 = drive/root)
//!              u32 filename_offset
//!              u32 path_offset
//! offset 28 + 12*num_items: UTF-16LE NUL-terminated strings
//! ```
//!
//! # Assumptions (validated in the Phase 1b Windows spike)
//!
//! - The structs match the Everything 1.5 SDK (`EVERYTHING_IPC_QUERYW` is
//!   `#[repr(C, packed)]`, 20-byte header) rather than the older 1.4 SDK.
//!   Version detection is deliberately left to Phase 1b; if 1.4 differs, only
//!   the offsets in this module change.
//! - `reply_hwnd` is a 32-bit `DWORD` in the payload (the SDK documents it as
//!   `HWND`; the Windows shim narrows the real handle when encoding).
//! - This module implements only the plain `QUERYW`/`LISTW` messages. The
//!   `QUERY2W` variant (sorting / request flags) is not needed for Orbit Hub's
//!   filename matching and is out of scope for v0.1.

use thiserror::Error;

/// Window class of Everything's hidden notification window.
pub const WINDOW_CLASS: &str = "EVERYTHING_TASKBAR_NOTIFICATION";

/// `dwData` value for an `EVERYTHING_IPC_QUERYW` request.
pub const COPYDATA_QUERY_W: u32 = 2;

/// Size in bytes of the packed query header.
pub const QUERY_HEADER_LEN: usize = 20;

/// Size in bytes of the packed reply list header.
pub const LIST_HEADER_LEN: usize = 28;

/// Size in bytes of one packed reply item.
pub const ITEM_LEN: usize = 12;

/// Everything SDK search flag bits (v1.4/1.5 SDK values).
pub mod flags {
    /// Match case (default is case-insensitive).
    pub const MATCH_CASE: u32 = 0x0000_0001;
    /// Match whole words only.
    pub const MATCH_WHOLE_WORD: u32 = 0x0000_0002;
    /// Match the full path instead of only the filename.
    pub const MATCH_PATH: u32 = 0x0000_0004;
    /// Treat the search string as a regular expression.
    pub const REGEX: u32 = 0x0000_0008;
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let end = offset.checked_add(2)?;
    let bytes = data.get(offset..end)?;
    let arr = <[u8; 2]>::try_from(bytes).ok()?;
    Some(u16::from_le_bytes(arr))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let bytes = data.get(offset..end)?;
    let arr = <[u8; 4]>::try_from(bytes).ok()?;
    Some(u32::from_le_bytes(arr))
}

/// Typed errors from Everything IPC framing/decoding.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EverythingError {
    /// A search string containing NUL cannot be sent over NUL-terminated IPC.
    #[error("search string contains a NUL character")]
    NulInQuery,
    /// A `COPYDATASTRUCT::cbData` is a `u32`; the payload is larger.
    #[error("IPC payload of {len} bytes does not fit the u32 cbData field")]
    CopyDataTooLarge { len: usize },
    /// The reply payload is shorter than its fixed header.
    #[error("Everything reply is {len} bytes; at least {needed} bytes are required")]
    TruncatedReply { len: usize, needed: usize },
    /// The reply's item table extends past the end of the payload.
    #[error(
        "Everything reply lists {num_items} items ({items_len} bytes) but only {len} bytes are available"
    )]
    TruncatedItems {
        num_items: u32,
        items_len: usize,
        len: usize,
    },
    /// The reply points into its own fixed header or item table.
    #[error("string offset {offset} overlaps the reply metadata")]
    MetadataOffset { offset: usize },
    /// A string offset points outside the payload.
    #[error("string offset {offset} is out of bounds for a {len}-byte reply")]
    StringOutOfBounds { offset: usize, len: usize },
    /// UTF-16 code units must start on an even byte offset.
    #[error("string offset {offset} is not 2-byte aligned")]
    UnalignedStringOffset { offset: usize },
    /// A referenced string runs to the end of the payload without a NUL.
    #[error("string at offset {offset} is not NUL-terminated")]
    UnterminatedString { offset: usize },
    /// The referenced bytes are not valid UTF-16 (e.g. a lone surrogate).
    #[error("string at offset {offset} is not valid UTF-16")]
    InvalidUtf16 { offset: usize },
    /// The reply id does not match the id sent in the query.
    #[error("reply copy-data id {actual} does not match the requested id {expected}")]
    UnexpectedReplyId { expected: u32, actual: u32 },
    /// The platform transport (SendMessage / FindWindow) failed.
    #[error("Everything IPC transport failed: {0}")]
    Transport(String),
}

/// A `COPYDATASTRUCT` payload: `dwData` plus a byte buffer whose length is
/// `cbData`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyData {
    dw_data: u32,
    data: Vec<u8>,
}

impl CopyData {
    /// Wrap a `dwData` id and payload bytes, checking that `cbData` fits a `u32`.
    pub fn new(dw_data: u32, data: Vec<u8>) -> Result<Self, EverythingError> {
        if u32::try_from(data.len()).is_err() {
            return Err(EverythingError::CopyDataTooLarge { len: data.len() });
        }
        Ok(Self { dw_data, data })
    }

    /// The `COPYDATASTRUCT::dwData` value.
    pub fn dw_data(&self) -> u32 {
        self.dw_data
    }

    /// The `COPYDATASTRUCT::lpData` bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The `COPYDATASTRUCT::cbData` value.
    pub fn cb_data(&self) -> u32 {
        u32::try_from(self.data.len()).unwrap_or(u32::MAX)
    }
}

/// Parameters of one Everything filename query. The reply window and reply
/// message id are supplied by [`EverythingIpc`] so callers cannot forget them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySpec {
    /// Search string. Everything's default match mode is filename-only,
    /// case-insensitive; use [`flags`] to change it.
    pub search: String,
    /// Bitmask of [`flags`] values.
    pub search_flags: u32,
    /// Result offset for paging (0 for the first page).
    pub offset: u32,
    /// Maximum number of results Everything should return.
    pub max_results: u32,
}

impl QuerySpec {
    /// A first-page, default-flags query that returns at most `max_results`
    /// filename matches.
    pub fn new(search: impl Into<String>, max_results: u32) -> Self {
        Self {
            search: search.into(),
            search_flags: 0,
            offset: 0,
            max_results,
        }
    }
}

/// Encode an `EVERYTHING_IPC_QUERYW` `COPYDATASTRUCT` for `spec`.
pub fn encode_query(
    reply_hwnd: u32,
    reply_copydata_message: u32,
    spec: &QuerySpec,
) -> Result<CopyData, EverythingError> {
    if spec.search.contains('\0') {
        return Err(EverythingError::NulInQuery);
    }

    let mut data = Vec::with_capacity(QUERY_HEADER_LEN + 2);
    data.extend_from_slice(&reply_hwnd.to_le_bytes());
    data.extend_from_slice(&reply_copydata_message.to_le_bytes());
    data.extend_from_slice(&spec.search_flags.to_le_bytes());
    data.extend_from_slice(&spec.offset.to_le_bytes());
    data.extend_from_slice(&spec.max_results.to_le_bytes());
    for unit in spec.search.encode_utf16() {
        data.extend_from_slice(&unit.to_le_bytes());
    }
    data.extend_from_slice(&0u16.to_le_bytes());

    CopyData::new(COPYDATA_QUERY_W, data)
}

fn read_utf16_string(data: &[u8], offset: usize, pool: usize) -> Result<String, EverythingError> {
    if !offset.is_multiple_of(2) {
        return Err(EverythingError::UnalignedStringOffset { offset });
    }
    if offset < pool {
        return Err(EverythingError::MetadataOffset { offset });
    }
    if offset >= data.len() {
        return Err(EverythingError::StringOutOfBounds {
            offset,
            len: data.len(),
        });
    }

    let mut units = Vec::new();
    let mut cursor = offset;
    loop {
        let Some(unit) = read_u16(data, cursor) else {
            return Err(EverythingError::UnterminatedString { offset });
        };
        if unit == 0 {
            break;
        }
        units.push(unit);
        cursor += 2;
    }

    String::from_utf16(&units).map_err(|_| EverythingError::InvalidUtf16 { offset })
}

/// One file/folder row returned by Everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    /// File name (Everything's `filename` field).
    pub name: String,
    /// Directory path as sent by Everything; empty for drive roots.
    pub path: String,
    /// Whether the row is a folder (`EVERYTHING_IPC_ITEMFLAG_ISFOLDER`).
    pub is_folder: bool,
}

/// A decoded `EVERYTHING_IPC_LISTW` reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResults {
    /// Total folder count in Everything's index (before paging).
    pub total_folders: u32,
    /// Total file count in Everything's index (before paging).
    pub total_files: u32,
    /// Total item count in Everything's index (before paging).
    pub total_items: u32,
    /// Items included in this reply page.
    pub items: Vec<SearchItem>,
}

/// Decode one Everything reply payload.
pub fn decode_reply(reply: &CopyData) -> Result<SearchResults, EverythingError> {
    let data = reply.data();
    let len = data.len();
    if len < LIST_HEADER_LEN {
        return Err(EverythingError::TruncatedReply {
            len,
            needed: LIST_HEADER_LEN,
        });
    }

    let header = |offset: usize| {
        read_u32(data, offset).ok_or(EverythingError::TruncatedReply {
            len,
            needed: LIST_HEADER_LEN,
        })
    };
    let total_folders = header(0)?;
    let total_files = header(4)?;
    let total_items = header(8)?;
    let num_items = header(20)?;

    let items_len = u64::from(num_items) * ITEM_LEN as u64;
    let available = len - LIST_HEADER_LEN;
    if items_len > available as u64 {
        return Err(EverythingError::TruncatedItems {
            num_items,
            items_len: usize::try_from(items_len).unwrap_or(usize::MAX),
            len,
        });
    }

    let pool = LIST_HEADER_LEN + items_len as usize;
    let mut items = Vec::with_capacity(num_items as usize);
    for index in 0..num_items as usize {
        let base = LIST_HEADER_LEN + index * ITEM_LEN;
        let flags = header(base)?;
        let name_offset = header(base + 4)?;
        let path_offset = header(base + 8)?;

        let name = read_utf16_string(data, name_offset as usize, pool)?;
        let path = read_utf16_string(data, path_offset as usize, pool)?;
        items.push(SearchItem {
            name,
            path,
            is_folder: flags & 0x1 != 0,
        });
    }

    Ok(SearchResults {
        total_folders,
        total_files,
        total_items,
        items,
    })
}

/// Platform boundary for sending a `WM_COPYDATA` message to Everything.
///
/// The Phase 1b Windows shim implements this with `FindWindowW` +
/// `SendMessageTimeoutW`; tests use a mock. Sending never starts Everything: if the
/// hidden window is absent the transport returns an error and the caller
/// degrades to the next provider.
pub trait CopyDataTransport {
    /// Send `payload` to the window with `window_class` and wait for the reply
    /// payload (a separate WM_COPYDATA message after acceptance).
    fn send(&mut self, window_class: &str, payload: &CopyData)
        -> Result<CopyData, EverythingError>;
}

/// A query facade that owns the reply window/message id and the transport.
pub struct EverythingIpc<T> {
    transport: T,
    reply_hwnd: u32,
    reply_copydata_message: u32,
}

impl<T: CopyDataTransport> EverythingIpc<T> {
    /// Build a facade that sends queries from `reply_hwnd` and tags replies
    /// with `reply_copydata_message` (the Windows shim picks both values).
    pub fn new(transport: T, reply_hwnd: u32, reply_copydata_message: u32) -> Self {
        Self {
            transport,
            reply_hwnd,
            reply_copydata_message,
        }
    }

    /// Frame `spec`, send it to Everything, and decode the reply.
    pub fn search(&mut self, spec: &QuerySpec) -> Result<SearchResults, EverythingError> {
        let request = encode_query(self.reply_hwnd, self.reply_copydata_message, spec)?;
        let reply = self.transport.send(WINDOW_CLASS, &request)?;
        if reply.dw_data() != self.reply_copydata_message {
            return Err(EverythingError::UnexpectedReplyId {
                expected: self.reply_copydata_message,
                actual: reply.dw_data(),
            });
        }
        decode_reply(&reply)
    }

    /// Consume the facade and return the transport (for tests / shim reuse).
    pub fn into_transport(self) -> T {
        self.transport
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Build a syntactically valid `EVERYTHING_IPC_LISTW` reply payload.
    fn build_reply(totals: (u32, u32, u32), items: &[(&str, &str, bool)]) -> Vec<u8> {
        let items_start = LIST_HEADER_LEN;
        let strings_start = items_start + items.len() * ITEM_LEN;
        let mut strings = Vec::new();
        let mut item_bytes = Vec::new();

        for (name, path, is_folder) in items {
            let name_offset = strings_start + strings.len();
            strings.extend(name.encode_utf16().flat_map(|u| u.to_le_bytes()));
            strings.extend_from_slice(&0u16.to_le_bytes());

            let path_offset = strings_start + strings.len();
            strings.extend(path.encode_utf16().flat_map(|u| u.to_le_bytes()));
            strings.extend_from_slice(&0u16.to_le_bytes());

            let flags = u32::from(*is_folder);
            item_bytes.extend_from_slice(&flags.to_le_bytes());
            item_bytes.extend_from_slice(&u32::try_from(name_offset).unwrap().to_le_bytes());
            item_bytes.extend_from_slice(&u32::try_from(path_offset).unwrap().to_le_bytes());
        }

        let mut data = Vec::new();
        for value in [totals.0, totals.1, totals.2, 0, 0] {
            data.extend_from_slice(&value.to_le_bytes());
        }
        data.extend_from_slice(&u32::try_from(items.len()).unwrap().to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&item_bytes);
        data.extend_from_slice(&strings);
        data
    }

    fn reply_with(data: Vec<u8>) -> CopyData {
        CopyData::new(7, data).unwrap()
    }

    struct MockTransport {
        replies: VecDeque<Result<CopyData, EverythingError>>,
        sent: Vec<(String, CopyData)>,
    }

    impl MockTransport {
        fn new(replies: impl IntoIterator<Item = Result<CopyData, EverythingError>>) -> Self {
            Self {
                replies: replies.into_iter().collect(),
                sent: Vec::new(),
            }
        }
    }

    impl CopyDataTransport for MockTransport {
        fn send(
            &mut self,
            window_class: &str,
            payload: &CopyData,
        ) -> Result<CopyData, EverythingError> {
            self.sent.push((window_class.to_owned(), payload.clone()));
            self.replies
                .pop_front()
                .unwrap_or_else(|| panic!("mock transport ran out of queued replies"))
        }
    }

    #[test]
    fn query_header_layout_is_packed_little_endian() {
        let spec = QuerySpec {
            search: "ab".to_owned(),
            search_flags: flags::MATCH_CASE | flags::MATCH_WHOLE_WORD,
            offset: 0,
            max_results: 8,
        };
        let request = encode_query(0x1122_3344, 0x5566_7788, &spec).unwrap();

        assert_eq!(request.dw_data(), COPYDATA_QUERY_W);
        assert_eq!(request.cb_data(), 26);
        let expected: [u8; 26] = [
            0x44, 0x33, 0x22, 0x11, // reply_hwnd
            0x88, 0x77, 0x66, 0x55, // reply_copydata_message
            0x03, 0x00, 0x00, 0x00, // search_flags
            0x00, 0x00, 0x00, 0x00, // offset
            0x08, 0x00, 0x00, 0x00, // max_results
            0x61, 0x00, 0x62, 0x00, 0x00, 0x00, // "ab" + NUL
        ];
        assert_eq!(request.data(), expected);
    }

    #[test]
    fn query_encodes_utf16_units_and_terminator() {
        let spec = QuerySpec::new("文件", 4);
        let request = encode_query(1, 2, &spec).unwrap();

        assert_eq!(request.cb_data(), 26);
        assert_eq!(&request.data()[0..4], &1u32.to_le_bytes());
        assert_eq!(&request.data()[4..8], &2u32.to_le_bytes());
        assert_eq!(&request.data()[8..12], &0u32.to_le_bytes());
        assert_eq!(&request.data()[12..16], &0u32.to_le_bytes());
        assert_eq!(&request.data()[16..20], &4u32.to_le_bytes());
        let tail = &request.data()[20..];
        assert_eq!(tail, &[0x87, 0x65, 0xF6, 0x4E, 0x00, 0x00]);
    }

    #[test]
    fn query_rejects_interior_nul() {
        let spec = QuerySpec::new("a\0b", 8);
        assert_eq!(encode_query(1, 2, &spec), Err(EverythingError::NulInQuery));
    }

    #[test]
    fn query_supports_emoji_as_surrogate_pair() {
        let spec = QuerySpec::new("\u{1F600}", 1);
        let request = encode_query(0, 0, &spec).unwrap();
        assert_eq!(request.cb_data(), 26);
        assert_eq!(&request.data()[20..], &[0x3D, 0xD8, 0x00, 0xDE, 0x00, 0x00]);
    }

    #[test]
    fn decode_reads_file_and_folder_items() {
        let payload = build_reply(
            (1, 1, 2),
            &[
                ("report.txt", "C:\\Users\\me\\Documents\\", false),
                ("Downloads", "", true),
            ],
        );
        let results = decode_reply(&reply_with(payload)).unwrap();

        assert_eq!(results.total_folders, 1);
        assert_eq!(results.total_files, 1);
        assert_eq!(results.total_items, 2);
        assert_eq!(results.items.len(), 2);
        assert_eq!(results.items[0].name, "report.txt");
        assert_eq!(results.items[0].path, "C:\\Users\\me\\Documents\\");
        assert!(!results.items[0].is_folder);
        assert_eq!(results.items[1].name, "Downloads");
        assert_eq!(results.items[1].path, "");
        assert!(results.items[1].is_folder);
    }

    #[test]
    fn decode_accepts_empty_list() {
        let results = decode_reply(&reply_with(build_reply((0, 0, 0), &[]))).unwrap();
        assert!(results.items.is_empty());
        assert_eq!(results.total_items, 0);
    }

    #[test]
    fn decode_rejects_truncated_header() {
        let error = decode_reply(&reply_with(vec![0; LIST_HEADER_LEN - 1])).unwrap_err();
        assert_eq!(
            error,
            EverythingError::TruncatedReply {
                len: 27,
                needed: 28
            }
        );
    }

    #[test]
    fn decode_rejects_truncated_item_table() {
        let mut payload = vec![0u8; LIST_HEADER_LEN];
        payload[20..24].copy_from_slice(&3u32.to_le_bytes());
        let error = decode_reply(&reply_with(payload)).unwrap_err();
        assert!(matches!(
            error,
            EverythingError::TruncatedItems { num_items: 3, .. }
        ));
    }

    #[test]
    fn decode_rejects_string_offset_in_metadata() {
        for offset in [0u32, LIST_HEADER_LEN as u32] {
            let mut payload = build_reply((0, 1, 1), &[("a", "", false)]);
            payload[LIST_HEADER_LEN + 4..LIST_HEADER_LEN + 8]
                .copy_from_slice(&offset.to_le_bytes());
            assert!(matches!(
                decode_reply(&reply_with(payload)),
                Err(EverythingError::MetadataOffset { .. })
            ));
        }
    }

    #[test]
    fn decode_rejects_string_offset_out_of_bounds() {
        let mut payload = build_reply((0, 1, 1), &[("a", "", false)]);
        let out_of_bounds = u32::try_from(payload.len() + 2).unwrap();
        payload[LIST_HEADER_LEN + 4..LIST_HEADER_LEN + 8]
            .copy_from_slice(&out_of_bounds.to_le_bytes());
        let error = decode_reply(&reply_with(payload)).unwrap_err();
        assert_eq!(
            error,
            EverythingError::StringOutOfBounds {
                offset: out_of_bounds as usize,
                len: 46
            }
        );
    }

    #[test]
    fn decode_rejects_unaligned_string_offset() {
        let mut payload = build_reply((0, 1, 1), &[("a", "", false)]);
        let odd = u32::try_from(LIST_HEADER_LEN + 1).unwrap();
        payload[LIST_HEADER_LEN + 4..LIST_HEADER_LEN + 8].copy_from_slice(&odd.to_le_bytes());
        let error = decode_reply(&reply_with(payload)).unwrap_err();
        assert_eq!(
            error,
            EverythingError::UnalignedStringOffset {
                offset: LIST_HEADER_LEN + 1
            }
        );
    }

    #[test]
    fn decode_rejects_unterminated_string() {
        // One item whose filename points at a bare 'a' that runs off the end.
        let mut payload = vec![0u8; LIST_HEADER_LEN];
        payload[20..24].copy_from_slice(&1u32.to_le_bytes());
        let strings_start = LIST_HEADER_LEN + ITEM_LEN;
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&u32::try_from(strings_start).unwrap().to_le_bytes());
        payload.extend_from_slice(&u32::try_from(strings_start).unwrap().to_le_bytes());
        payload.extend_from_slice(&[0x61, 0x00, 0x00]); // 'a' + one stray byte, no NUL unit
        let error = decode_reply(&reply_with(payload)).unwrap_err();
        assert_eq!(
            error,
            EverythingError::UnterminatedString {
                offset: strings_start
            }
        );
    }

    #[test]
    fn decode_rejects_invalid_utf16() {
        // One item whose filename is a lone UTF-16 high surrogate.
        let mut payload = vec![0u8; LIST_HEADER_LEN];
        payload[20..24].copy_from_slice(&1u32.to_le_bytes());
        let strings_start = LIST_HEADER_LEN + ITEM_LEN;
        payload.extend_from_slice(&0u32.to_le_bytes());
        payload.extend_from_slice(&u32::try_from(strings_start).unwrap().to_le_bytes());
        payload.extend_from_slice(&u32::try_from(strings_start).unwrap().to_le_bytes());
        payload.extend_from_slice(&[0x00, 0xD8, 0x00, 0x00]);
        let error = decode_reply(&reply_with(payload)).unwrap_err();
        assert_eq!(
            error,
            EverythingError::InvalidUtf16 {
                offset: strings_start
            }
        );
    }

    #[test]
    fn facade_frames_query_and_decodes_reply() {
        let payload = build_reply((0, 1, 1), &[("notes.md", "C:\\tmp\\", false)]);
        let reply = CopyData::new(42, payload).unwrap();
        let mut ipc = EverythingIpc::new(MockTransport::new(vec![Ok(reply)]), 0xABCD, 42);

        let results = ipc.search(&QuerySpec::new("notes", 8)).unwrap();

        assert_eq!(results.items.len(), 1);
        let transport = ipc.into_transport();
        assert_eq!(transport.sent.len(), 1);
        let (class, request) = &transport.sent[0];
        assert_eq!(class, WINDOW_CLASS);
        assert_eq!(request.dw_data(), COPYDATA_QUERY_W);
        let decoded_query = decode_reply(request); // not a reply: proves it is a query payload
        assert!(decoded_query.is_err());
        assert_eq!(&request.data()[0..4], &0xABCDu32.to_le_bytes());
        assert_eq!(&request.data()[4..8], &42u32.to_le_bytes());
        let expected_tail: &[u8] = &[b'n', 0, b'o', 0, b't', 0, b'e', 0, b's', 0, 0, 0];
        assert_eq!(&request.data()[20..], expected_tail);
    }

    #[test]
    fn facade_rejects_unexpected_reply_id() {
        let payload = build_reply((0, 0, 0), &[]);
        let reply = CopyData::new(9, payload).unwrap();
        let transport = MockTransport::new(vec![Ok(reply)]);
        let mut ipc = EverythingIpc::new(transport, 0, 42);
        assert_eq!(
            ipc.search(&QuerySpec::new("x", 1)),
            Err(EverythingError::UnexpectedReplyId {
                expected: 42,
                actual: 9
            })
        );
    }

    #[test]
    fn facade_propagates_transport_errors() {
        let transport = MockTransport::new(vec![Err(EverythingError::Transport(
            "no window".to_owned(),
        ))]);
        let mut ipc = EverythingIpc::new(transport, 0, 1);
        assert_eq!(
            ipc.search(&QuerySpec::new("x", 1)),
            Err(EverythingError::Transport("no window".to_owned()))
        );
    }
}
