use crate::api::Failure;
use image::{DynamicImage, Frame, ImageReader, Limits, RgbaImage, imageops::FilterType};
use parallax::gpui::{Image, ImageFormat, RenderImage, SvgRenderer};
use std::{io::Cursor, sync::Arc};

pub type Art = Arc<RenderImage>;

pub fn decode(data: &[u8], cover: bool) -> Result<Art, Failure> {
    let (width, height) = if cover { (380, 570) } else { (1200, 4800) };
    let (image, already_bgra) = if data.get(4..8) == Some(b"ftyp") {
        // GPUI identifies AVIF by its bytes, before consulting the fallback format.
        let art = Image::from_bytes(ImageFormat::Png, data.to_vec())
            .to_image_data(SvgRenderer::new(Arc::new(())))
            .map_err(|_| Failure::Invalid)?;
        let size = art.size(0);
        let (w, h) = (i32::from(size.width), i32::from(size.height));
        if w <= 0 || h <= 0 || i64::from(w) * i64::from(h) > 24_000_000 {
            return Err(Failure::Invalid);
        }
        if w <= width as i32 && h <= height as i32 {
            return Ok(art);
        }
        let image = RgbaImage::from_raw(
            w as u32,
            h as u32,
            art.as_bytes(0).ok_or(Failure::Invalid)?.to_vec(),
        );
        (
            DynamicImage::ImageRgba8(image.ok_or(Failure::Invalid)?),
            true,
        )
    } else {
        let mut reader = ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(|_| Failure::Invalid)?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(24000);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        (reader.decode().map_err(|_| Failure::Invalid)?, false)
    };
    let mut pixels = if image.width() > width || image.height() > height {
        image
            .resize(width, height, FilterType::Triangle)
            .into_rgba8()
    } else {
        image.into_rgba8()
    };
    if !already_bgra {
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
    }
    Ok(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_avif_mark_decodes() {
        let art = decode(include_bytes!("../assets/mark.avif"), true).unwrap();
        assert!(i32::from(art.size(0).width) > 0);
    }

    #[test]
    fn rejects_invalid_image_payloads() {
        assert_eq!(
            decode(b"<html>not an image</html>", false).unwrap_err(),
            Failure::Invalid
        );
    }
}
