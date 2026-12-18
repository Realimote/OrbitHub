//! Explorer `search-ms:` fallback URL builder (pure logic).
//!
//! Phase 1a target: build the explicit Explorer fallback action URL
//! `search-ms:query=<q>&crumb=location:shell%3A%2F%2FMyComputer` per
//! docs/SEARCH.md / DECISIONS S-003. Explorer is an explicit action, NOT a
//! result source. Proper percent-encoding of the query; tests hermetic.
//!
//! Explorer search may be slow and may contact the network (a Windows
//! behavior); the UI labels it accordingly. This module only builds a URL — it
//! never opens Explorer.

use thiserror::Error;

/// `search-ms:` protocol prefix.
pub const SCHEME: &str = "search-ms:";

/// The literal `crumb` parameter that scopes the search to This PC, matching
/// docs/SEARCH.md §4.4 (`location:shell://MyComputer`, percent-encoded).
pub const THIS_PC_CRUMB: &str = "crumb=location:shell%3A%2F%2FMyComputer";

/// Typed errors from the Explorer fallback URL builder.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExplorerError {
    /// An empty query would open This PC with no search filter.
    #[error("cannot build an Explorer search URL for an empty query")]
    EmptyQuery,
    /// A NUL cannot survive the trip through `ShellExecute`'s C string.
    #[error("query contains a NUL character")]
    NulInQuery,
}

/// Whether `byte` is RFC 3986 unreserved and can be emitted as-is.
fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

/// Percent-encode one URL query-component value as UTF-8 (uppercase hex).
fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        if is_unreserved(*byte) {
            encoded.push(char::from(*byte));
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

/// Build the Explorer fallback action URL for `query`.
///
/// The query is percent-encoded as one query component; everything outside
/// RFC 3986 unreserved characters is escaped, so `&`, `=`, spaces, `/`, `%`,
/// and non-ASCII text cannot break the `crumb` parameter or the protocol.
pub fn build_search_ms_url(query: &str) -> Result<String, ExplorerError> {
    build_scoped_url(query, THIS_PC_CRUMB)
}

/// Same This PC scope via the Shell known-folder name. Only for a rejected
/// S-003 path. Never accept an arbitrary location from the query or caller.
/// https://learn.microsoft.com/windows/win32/shell/search-protocol-crumb
pub fn build_this_pc_retry_url(query: &str) -> Result<String, ExplorerError> {
    build_scoped_url(query, "crumb=location:shell%3AMyComputerFolder")
}

fn build_scoped_url(query: &str, crumb: &str) -> Result<String, ExplorerError> {
    if query.is_empty() {
        return Err(ExplorerError::EmptyQuery);
    }
    if query.contains('\0') {
        return Err(ExplorerError::NulInQuery);
    }
    Ok(format!("{SCHEME}query={}&{crumb}", percent_encode(query)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_canonical_this_pc_search_url() {
        assert_eq!(
            build_search_ms_url("hello world").unwrap(),
            "search-ms:query=hello%20world&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn known_folder_retry_keeps_one_scope_and_the_same_validation() {
        assert_eq!(
            build_this_pc_retry_url("文 &crumb=location:C%").unwrap(),
            "search-ms:query=%E6%96%87%20%26crumb%3Dlocation%3AC%25&crumb=location:shell%3AMyComputerFolder"
        );
        for input in ["", "a\0b"] {
            assert_eq!(build_this_pc_retry_url(input), build_search_ms_url(input));
        }
    }

    #[test]
    fn preserves_unreserved_characters() {
        assert_eq!(
            build_search_ms_url("AZaz09-._~").unwrap(),
            "search-ms:query=AZaz09-._~&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn encodes_query_separators_and_protocol_metacharacters() {
        assert_eq!(
            build_search_ms_url("a&b=c").unwrap(),
            "search-ms:query=a%26b%3Dc&crumb=location:shell%3A%2F%2FMyComputer"
        );
        assert_eq!(
            build_search_ms_url("a/b:c?d#e%f+g").unwrap(),
            "search-ms:query=a%2Fb%3Ac%3Fd%23e%25f%2Bg&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn encodes_utf8_query_as_percent_bytes() {
        assert_eq!(
            build_search_ms_url("文件").unwrap(),
            "search-ms:query=%E6%96%87%E4%BB%B6&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn encodes_quotes_backslash_and_newline() {
        assert_eq!(
            build_search_ms_url("a\"b\\c\nd").unwrap(),
            "search-ms:query=a%22b%5Cc%0Ad&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn single_character_and_space_only_queries_are_valid() {
        assert_eq!(
            build_search_ms_url("a").unwrap(),
            "search-ms:query=a&crumb=location:shell%3A%2F%2FMyComputer"
        );
        assert_eq!(
            build_search_ms_url(" ").unwrap(),
            "search-ms:query=%20&crumb=location:shell%3A%2F%2FMyComputer"
        );
    }

    #[test]
    fn rejects_empty_query() {
        assert_eq!(build_search_ms_url(""), Err(ExplorerError::EmptyQuery));
    }

    #[test]
    fn rejects_nul_in_query() {
        assert_eq!(build_search_ms_url("a\0b"), Err(ExplorerError::NulInQuery));
    }
}
