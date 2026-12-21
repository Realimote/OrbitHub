//! Keep the key for a site independent of paths, queries, credentials and fragments.
use data_logic::config::{IconKind, Item};

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}
impl Pixels {
    /// The rendered tile is 20 logical pixels. Retain at most a 3.2x image.
    pub fn for_tile(self) -> Option<Self> {
        if self.width <= 64 && self.height <= 64 {
            return Some(self);
        }
        let raw = image::RgbaImage::from_raw(self.width, self.height, self.bgra)?;
        let tile = image::DynamicImage::ImageRgba8(raw)
            .thumbnail(64, 64)
            .into_rgba8();
        Some(Self {
            width: tile.width(),
            height: tile.height(),
            bgra: tile.into_raw(),
        })
    }
}
#[path = "favicon.rs"]
mod codec;
#[cfg(windows)]
#[path = "platform/icons.rs"]
pub mod worker;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Key {
    Site(String),
    Shell(String),
}

impl Key {
    pub fn site(url: &str) -> Option<Self> {
        let url = url::Url::parse(&crate::launch::web_url(url).ok()?).ok()?;
        if !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        Some(Self::Site(format!(
            "{}/favicon.ico",
            url.origin().ascii_serialization()
        )))
    }
    pub fn item(item: &Item) -> Option<Self> {
        if item.icon().is_some_and(|i| i.kind != IconKind::Auto) {
            return None;
        }
        match item {
            Item::Url { url, .. } => Self::site(url),
            Item::Folder { path, .. }
            | Item::App {
                target: Some(path), ..
            } => Some(Self::Shell(path.clone())),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_tiles_are_bounded_without_swapping_channels() {
        let pixels = Pixels {
            width: 256,
            height: 128,
            bgra: [20, 10, 5, 255].repeat(256 * 128),
        };
        let tile = pixels.for_tile().unwrap();
        assert_eq!((tile.width, tile.height), (64, 32));
        assert_eq!(&tile.bgra[..4], &[20, 10, 5, 255]);
    }
    #[test]
    fn site_keys_never_include_private_components() {
        let Some(Key::Site(url)) = Key::site("https://Example.org:8321/path?q=private#fragment")
        else {
            panic!()
        };
        assert_eq!(url, "https://example.org:8321/favicon.ico");
        for raw in [
            "file:///a",
            "http://user:password@example.com/path",
            "shell:AppsFolder",
        ] {
            assert!(Key::site(raw).is_none());
        }
    }
}
