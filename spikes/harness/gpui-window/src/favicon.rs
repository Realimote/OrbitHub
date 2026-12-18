//! The fixed website sample accepts only ICO and PNG data.
use provider_icon::Pixels;
use std::io;

pub fn decode(bytes: Vec<u8>) -> Option<Pixels> {
    let mut reader = image::ImageReader::new(io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Ico | image::ImageFormat::Png)
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(512);
    limits.max_image_height = Some(512);
    limits.max_alloc = Some(8 * 1024 * 1024);
    reader.limits(limits);
    let mut image = reader.decode().ok()?.into_rgba8();
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Pixels {
        width: image.width(),
        height: image.height(),
        bgra: image.into_raw(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn encode(width: u32, format: ImageFormat) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, 1, Rgba([10, 20, 30, 255]));
        let mut out = io::Cursor::new(Vec::new());
        image.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn both_formats_supply_bgra_to_gpui() {
        for format in [ImageFormat::Png, ImageFormat::Ico] {
            let icon = decode(encode(1, format)).unwrap();
            assert_eq!((icon.width, icon.height), (1, 1));
            assert_eq!(icon.bgra, [30, 20, 10, 255]);
        }
    }

    #[test]
    fn failed_decode_keeps_the_letter_avatar() {
        assert!(decode(b"<html>no icon</html>".to_vec()).is_none());
        assert!(decode(encode(513, ImageFormat::Png)).is_none());
    }
}
