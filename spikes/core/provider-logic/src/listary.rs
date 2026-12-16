//! Listary request/response types + URL builder (pure logic).
//!
//! Phase 1a target: typed Listary 7 local HTTP API request/response and URL
//! construction (default port 38431), per docs/SEARCH.md. The HTTP transport is
//! behind a trait with a mock; no reqwest dependency here (real transport lands
//! in Phase 2). Tests are hermetic — no network.
//!
//! # Assumptions (validated in the Phase 1b Windows spike)
//!
//! - Listary's local search API is `POST http://127.0.0.1:38431/api/v1/search`
//!   with a JSON body shaped like `{"query":"...","limit":N}`. The endpoint and
//!   body shape come from community usage; the response shape is not part of
//!   Listary's published docs. Parsing is therefore tolerant: top-level
//!   `results` is accepted as an alias for `items`, item fields accept
//!   camelCase/snake_case aliases, unknown fields are ignored, and a bare JSON
//!   array of items is accepted. Phase 1b records the real response shape and
//!   tightens this module if needed.
//! - Listary is only contacted after the user manually enables its HTTP API;
//!   nothing here starts Listary or changes its settings.
//! - This module never performs I/O. The Phase 2 transport (reqwest or a
//!   tiny local HTTP client) implements [`HttpTransport`] behind a timeout.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default Listary HTTP API port (docs/SEARCH.md §4.3).
pub const DEFAULT_PORT: u16 = 38_431;

/// Listary's API is documented as local-only; it is never addressed remotely.
pub const HOST: &str = "127.0.0.1";

/// Path of Listary's local search endpoint.
pub const SEARCH_PATH: &str = "/api/v1/search";

/// HTTP status the search endpoint must return for a usable reply.
pub const HTTP_OK: u16 = 200;

/// Typed errors from Listary request/response logic.
#[derive(Debug, Error)]
pub enum ListaryError {
    /// Empty queries are rejected before they reach the network.
    #[error("search query is empty")]
    EmptyQuery,
    /// A limit of zero asks for no rows and is treated as a caller bug.
    #[error("result limit must be greater than zero")]
    InvalidLimit,
    /// Port 0 is not a connectable Listary API port.
    #[error("invalid Listary API port {port}")]
    InvalidPort { port: u16 },
    /// The request body could not be serialized (should be impossible for these
    /// types; kept typed instead of unwrapping).
    #[error("failed to encode Listary request: {0}")]
    Encode(serde_json::Error),
    /// The response body is not JSON in the expected shape.
    #[error("failed to decode Listary response: {0}")]
    Decode(serde_json::Error),
    /// The response parsed as JSON but is neither an object nor an array.
    #[error("unexpected Listary response shape: expected a JSON object or array")]
    UnexpectedShape,
    /// The transport could not connect, timed out, or otherwise failed.
    #[error("Listary HTTP transport failed: {0}")]
    Transport(String),
    /// The transport received a non-200 response.
    #[error("Listary returned HTTP status {status}")]
    HttpStatus { status: u16 },
}

/// A validated Listary API endpoint (`host:port`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListaryEndpoint {
    port: u16,
}

impl ListaryEndpoint {
    /// Build an endpoint, rejecting port 0.
    pub fn new(port: u16) -> Result<Self, ListaryError> {
        if port == 0 {
            return Err(ListaryError::InvalidPort { port });
        }
        Ok(Self { port })
    }

    /// The configured port.
    pub fn port(self) -> u16 {
        self.port
    }

    /// `http://127.0.0.1:<port>/api/v1/search`.
    pub fn search_url(self) -> String {
        format!("http://{HOST}:{}{SEARCH_PATH}", self.port)
    }
}

impl Default for ListaryEndpoint {
    fn default() -> Self {
        Self { port: DEFAULT_PORT }
    }
}

/// Build the Listary search URL for `port` (default endpoint is 38431).
pub fn search_url(port: u16) -> Result<String, ListaryError> {
    Ok(ListaryEndpoint::new(port)?.search_url())
}

/// JSON body of a Listary search request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchRequest {
    /// User query text, sent verbatim.
    pub query: String,
    /// Maximum number of results Listary should return.
    pub limit: u32,
}

impl SearchRequest {
    /// Build a request, rejecting an empty query or a zero limit.
    pub fn new(query: impl Into<String>, limit: u32) -> Result<Self, ListaryError> {
        let query = query.into();
        if query.is_empty() {
            return Err(ListaryError::EmptyQuery);
        }
        if limit == 0 {
            return Err(ListaryError::InvalidLimit);
        }
        Ok(Self { query, limit })
    }
}

/// One Listary search result row.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SearchItem {
    /// File or folder name.
    #[serde(default)]
    pub name: String,
    /// Full path reported by Listary (`path` or `fullPath`).
    #[serde(alias = "fullPath", alias = "full_path")]
    pub path: String,
    /// Whether the row is a folder (`isFolder`).
    #[serde(default, alias = "isFolder", alias = "is_folder")]
    pub is_folder: bool,
}

/// Decoded Listary search response.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SearchResponse {
    /// Total number of matching rows Listary reports, if provided.
    #[serde(default)]
    pub total: Option<u64>,
    /// Result rows (`items`, or `results` as a tolerated alias).
    #[serde(alias = "results")]
    pub items: Vec<SearchItem>,
}

/// One HTTP response at the transport boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response body decoded as UTF-8 text by the transport.
    pub body: String,
}

/// Platform/transport boundary for Listary's local HTTP API.
///
/// The real blocking client is implemented in Phase 2 (bounded timeout, never
/// starts Listary). Tests use a mock; this crate never opens a socket.
pub trait HttpTransport {
    /// POST a JSON body to `url` and return the response.
    fn post_json(&mut self, url: &str, body: &str) -> Result<HttpResponse, ListaryError>;
}

/// Parse a Listary response body into [`SearchResponse`], tolerating the shapes
/// documented in the module-level assumptions.
pub fn parse_search_response(body: &str) -> Result<SearchResponse, ListaryError> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(ListaryError::Decode)?;
    match value {
        serde_json::Value::Object(_) => serde_json::from_value(value).map_err(ListaryError::Decode),
        serde_json::Value::Array(_) => {
            let items: Vec<SearchItem> =
                serde_json::from_value(value).map_err(ListaryError::Decode)?;
            Ok(SearchResponse { total: None, items })
        }
        _ => Err(ListaryError::UnexpectedShape),
    }
}

/// A search client over an [`HttpTransport`]. It only builds the request; it
/// never starts Listary or changes its settings.
pub struct ListaryClient<T> {
    transport: T,
    endpoint: ListaryEndpoint,
}

impl<T: HttpTransport> ListaryClient<T> {
    /// Build a client for the given port (rejects port 0).
    pub fn new(transport: T, port: u16) -> Result<Self, ListaryError> {
        Ok(Self {
            transport,
            endpoint: ListaryEndpoint::new(port)?,
        })
    }

    /// Run one search. Returns a typed error for empty queries, transport
    /// failures, non-200 responses, and malformed bodies.
    pub fn search(&mut self, query: &str, limit: u32) -> Result<SearchResponse, ListaryError> {
        let request = SearchRequest::new(query, limit)?;
        let body = serde_json::to_string(&request).map_err(ListaryError::Encode)?;
        let response = self
            .transport
            .post_json(&self.endpoint.search_url(), &body)?;
        if response.status != HTTP_OK {
            return Err(ListaryError::HttpStatus {
                status: response.status,
            });
        }
        parse_search_response(&response.body)
    }

    /// Consume the client and return the transport.
    pub fn into_transport(self) -> T {
        self.transport
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_endpoint_uses_documented_port() {
        assert_eq!(DEFAULT_PORT, 38_431);
        assert_eq!(
            ListaryEndpoint::default().search_url(),
            "http://127.0.0.1:38431/api/v1/search"
        );
    }

    #[test]
    fn url_builder_uses_custom_port() {
        assert_eq!(
            search_url(1234).unwrap(),
            "http://127.0.0.1:1234/api/v1/search"
        );
        assert_eq!(search_url(1).unwrap(), "http://127.0.0.1:1/api/v1/search");
        assert_eq!(
            search_url(65_535).unwrap(),
            "http://127.0.0.1:65535/api/v1/search"
        );
    }

    #[test]
    fn url_builder_rejects_port_zero() {
        assert!(matches!(
            search_url(0),
            Err(ListaryError::InvalidPort { port: 0 })
        ));
        assert!(matches!(
            ListaryEndpoint::new(0),
            Err(ListaryError::InvalidPort { port: 0 })
        ));
    }

    #[test]
    fn request_serializes_query_and_limit() {
        let request = SearchRequest::new("文件", 8).unwrap();
        let body = serde_json::to_string(&request).unwrap();
        assert_eq!(body, r#"{"query":"文件","limit":8}"#);
    }

    #[test]
    fn request_escapes_json_metacharacters() {
        let request = SearchRequest::new("a\"b\\c", 1).unwrap();
        let body = serde_json::to_string(&request).unwrap();
        assert_eq!(body, r#"{"query":"a\"b\\c","limit":1}"#);
    }

    #[test]
    fn request_rejects_empty_query_and_zero_limit() {
        assert!(matches!(
            SearchRequest::new("", 8),
            Err(ListaryError::EmptyQuery)
        ));
        assert!(matches!(
            SearchRequest::new("x", 0),
            Err(ListaryError::InvalidLimit)
        ));
    }

    #[test]
    fn parses_object_response_with_items() {
        let body = r#"{
            "total": 2,
            "items": [
                {"name": "report.txt", "path": "C:\\Users\\me\\report.txt", "isFolder": false},
                {"name": "Downloads", "path": "C:\\Users\\me\\Downloads", "is_folder": true}
            ]
        }"#;
        let response = parse_search_response(body).unwrap();

        assert_eq!(response.total, Some(2));
        assert_eq!(response.items.len(), 2);
        assert_eq!(response.items[0].name, "report.txt");
        assert_eq!(response.items[0].path, "C:\\Users\\me\\report.txt");
        assert!(!response.items[0].is_folder);
        assert!(response.items[1].is_folder);
    }

    #[test]
    fn parses_results_alias_and_full_path_alias() {
        let body = r#"{"results": [{"name": "a", "fullPath": "C:\\a"}]}"#;
        let response = parse_search_response(body).unwrap();
        assert_eq!(response.items.len(), 1);
        assert_eq!(response.items[0].path, "C:\\a");
        assert_eq!(response.total, None);
    }

    #[test]
    fn parses_bare_array_response() {
        let body = r#"[{"name": "a", "path": "C:\\a"}]"#;
        let response = parse_search_response(body).unwrap();
        assert_eq!(response.items.len(), 1);
        assert_eq!(response.total, None);
    }

    #[test]
    fn rejects_unrelated_services_and_error_envelopes() {
        for body in [
            "{}",
            r#"{"error":"disabled"}"#,
            r#"{"items":[{"name":"a"}]}"#,
        ] {
            assert!(parse_search_response(body).is_err());
        }
    }

    #[test]
    fn accepts_explicit_empty_result_lists() {
        for body in [r#"{"items":[]}"#, r#"{"results":[]}"#, "[]"] {
            assert!(parse_search_response(body).unwrap().items.is_empty());
        }
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(matches!(
            parse_search_response("not json"),
            Err(ListaryError::Decode(_))
        ));
    }

    #[test]
    fn rejects_non_object_non_array_shape() {
        assert!(matches!(
            parse_search_response("42"),
            Err(ListaryError::UnexpectedShape)
        ));
        assert!(matches!(
            parse_search_response("null"),
            Err(ListaryError::UnexpectedShape)
        ));
    }

    #[derive(Default)]
    struct MockTransport {
        calls: Vec<(String, String)>,
        response: Option<Result<HttpResponse, ListaryError>>,
    }

    impl HttpTransport for MockTransport {
        fn post_json(&mut self, url: &str, body: &str) -> Result<HttpResponse, ListaryError> {
            self.calls.push((url.to_owned(), body.to_owned()));
            self.response
                .take()
                .unwrap_or_else(|| panic!("mock transport response not configured"))
        }
    }

    fn client_with(response: Result<HttpResponse, ListaryError>) -> ListaryClient<MockTransport> {
        ListaryClient::new(
            MockTransport {
                calls: Vec::new(),
                response: Some(response),
            },
            DEFAULT_PORT,
        )
        .unwrap()
    }

    #[test]
    fn client_posts_expected_url_and_body() {
        let mut client = client_with(Ok(HttpResponse {
            status: 200,
            body: r#"{"items":[{"name":"a","path":"C:\\a","isFolder":false}]}"#.to_owned(),
        }));

        let response = client.search("report", 8).unwrap();
        assert_eq!(response.items.len(), 1);

        let transport = client.into_transport();
        assert_eq!(transport.calls.len(), 1);
        let (url, body) = &transport.calls[0];
        assert_eq!(url, "http://127.0.0.1:38431/api/v1/search");
        assert_eq!(body, r#"{"query":"report","limit":8}"#);
    }

    #[test]
    fn client_rejects_empty_query_before_transport() {
        let mut client = client_with(Ok(HttpResponse {
            status: 200,
            body: String::new(),
        }));
        assert!(matches!(
            client.search("", 8),
            Err(ListaryError::EmptyQuery)
        ));
        assert!(client.into_transport().calls.is_empty());
    }

    #[test]
    fn client_reports_non_200_status() {
        let mut client = client_with(Ok(HttpResponse {
            status: 503,
            body: "unavailable".to_owned(),
        }));
        assert!(matches!(
            client.search("x", 1),
            Err(ListaryError::HttpStatus { status: 503 })
        ));
    }

    #[test]
    fn client_propagates_transport_error() {
        let mut client = client_with(Err(ListaryError::Transport("conn refused".to_owned())));
        assert!(matches!(
            client.search("x", 1),
            Err(ListaryError::Transport(message)) if message == "conn refused"
        ));
    }

    #[test]
    fn client_propagates_malformed_body() {
        let mut client = client_with(Ok(HttpResponse {
            status: 200,
            body: "<html>".to_owned(),
        }));
        assert!(matches!(
            client.search("x", 1),
            Err(ListaryError::Decode(_))
        ));
    }

    #[test]
    fn client_rejects_port_zero() {
        assert!(matches!(
            ListaryClient::new(MockTransport::default(), 0),
            Err(ListaryError::InvalidPort { port: 0 })
        ));
    }
}
