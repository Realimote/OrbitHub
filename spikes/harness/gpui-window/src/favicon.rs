use provider_icon::Pixels;
#[path = "../../../../src/favicon.rs"]
mod codec;
#[cfg(windows)]
pub use codec::decode;
