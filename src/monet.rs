//! Wallpaper pixels are only needed during extraction. Keep two small palettes.
use crate::theme::Palette;
use image::{imageops::FilterType, ImageFormat, ImageReader, Limits};
use material_colors::{color::Rgb, image::extract_color, scheme::Scheme, theme::ThemeBuilder};
use std::io::{BufRead, Seek};

pub mod engine;

pub type Colors = [Palette; 2];

pub fn extract(source: impl BufRead + Seek) -> Option<Colors> {
    let mut reader = ImageReader::new(source).with_guessed_format().ok()?;
    if !matches!(
        reader.format(),
        Some(
            ImageFormat::Jpeg
                | ImageFormat::Png
                | ImageFormat::Bmp
                | ImageFormat::Gif
                | ImageFormat::WebP
        )
    ) {
        return None;
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let small = reader
        .decode()
        .ok()?
        .resize(112, 112, FilterType::Nearest)
        .to_rgba8();
    let samples: Vec<_> = small
        .pixels()
        .filter(|p| p[3] >= 128)
        .map(|p| Rgb::new(p[0], p[1], p[2]))
        .collect();
    if samples.is_empty() {
        return None;
    }
    let theme = ThemeBuilder::with_source(extract_color(&samples)).build();
    let palette = |dark, scheme: Scheme| Palette {
        dark,
        background: scheme.surface_container.as_u32(),
        surface: if dark {
            scheme.surface_container_high
        } else {
            scheme.surface_container_lowest
        }
        .as_u32(),
        ink: scheme.on_surface.as_u32(),
        accent: scheme.primary.as_u32(),
        mark: scheme.tertiary.as_u32(),
        line: scheme.outline_variant.as_u32(),
        shadow: scheme.shadow.as_u32(),
        muted: scheme.on_surface_variant.as_u32(),
    };
    Some([
        palette(false, theme.schemes.light),
        palette(true, theme.schemes.dark),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wallpaper(color: [u8; 4], width: u32) -> Option<Colors> {
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(width, 4, image::Rgba(color))
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        bytes.set_position(0);
        extract(bytes)
    }

    #[test]
    fn engine_preview_decodes_gif_first_frame_and_webp() {
        let red = image::RgbaImage::from_pixel(8, 4, image::Rgba([205, 45, 42, 255]));
        let green = image::RgbaImage::from_pixel(8, 4, image::Rgba([5, 180, 116, 255]));
        let expected = wallpaper([205, 45, 42, 255], 8).unwrap();
        let mut gif = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
            encoder
                .encode_frame(image::Frame::new(red.clone()))
                .unwrap();
            encoder.encode_frame(image::Frame::new(green)).unwrap();
        }
        assert_eq!(extract(Cursor::new(gif)), Some(expected));
        let mut webp = Cursor::new(Vec::new());
        red.write_to(&mut webp, ImageFormat::WebP).unwrap();
        assert_eq!(extract(Cursor::new(webp.into_inner())), Some(expected));
    }

    #[test]
    fn wallpaper_drives_both_modes_but_never_colors_the_glass() {
        let red = wallpaper([205, 45, 42, 255], 8).unwrap();
        let green = wallpaper([5, 180, 116, 255], 8).unwrap();
        assert_ne!(red[0].accent, red[1].accent);
        for (a, b) in red.into_iter().zip(green) {
            assert_ne!(a.background, b.background);
            assert_ne!(a.accent, b.accent);
            assert_eq!(a.capsule(true), b.capsule(true));
            for p in [a, b] {
                let y =
                    |rgb| material_colors::color::y_from_lstar(Rgb::from_u32(rgb).as_lstar()) + 5.;
                for color in [p.ink, p.muted, p.accent] {
                    let ratio = y(color) / y(p.surface);
                    assert!(ratio.max(1. / ratio) >= 4.5);
                }
            }
        }
    }

    #[test]
    fn rejects_corrupt_transparent_and_oversize_wallpapers() {
        assert!(extract(Cursor::new(b"bad")).is_none());
        assert!(wallpaper([0; 4], 2).is_none());
        assert!(wallpaper([255; 4], 8193).is_none());
        assert!(wallpaper([128, 128, 128, 255], 1).is_some());
    }
}
