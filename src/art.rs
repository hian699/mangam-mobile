use crate::api::Failure;
use av1oxide::avif::AvifDecodeConfig;
use av1oxide_image::AvifDecoder;
use gpui_kit::RenderImage;
use image::{
    DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType,
};
use std::{io::Cursor, sync::Arc};

pub type Art = Arc<RenderImage>;
const DECODE_BUDGET: usize = 96 * 1024 * 1024;
const AVIF_MAX_PIXELS: u64 = 24_000_000;

fn decode_avif(data: &[u8], limits: Limits, max_pixels: u64) -> Result<DynamicImage, Failure> {
    let mut decoder = AvifDecoder::with_config(
        Cursor::new(data),
        AvifDecodeConfig {
            // Image requests already run off the UI thread; don't fan out per image.
            n_threads: 1,
            max_pixels,
            allocation_limit: Some(DECODE_BUDGET),
            ..Default::default()
        },
    )
    .map_err(|_| Failure::Invalid)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > max_pixels {
        return Err(Failure::Invalid);
    }
    decoder.set_limits(limits).map_err(|_| Failure::Invalid)?;
    DynamicImage::from_decoder(decoder).map_err(|_| Failure::Invalid)
}

pub fn decode(data: &[u8], cover: bool) -> Result<Art, Failure> {
    let (width, height) = if cover { (380, 570) } else { (1200, 4800) };
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(24000);
    limits.max_alloc = Some(DECODE_BUDGET as u64);
    let image = if matches!(image::guess_format(data), Ok(ImageFormat::Avif)) {
        decode_avif(data, limits, AVIF_MAX_PIXELS)?
    } else {
        let mut reader = ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(|_| Failure::Invalid)?;
        reader.limits(limits);
        reader.decode().map_err(|_| Failure::Invalid)?
    };
    let mut pixels = if image.width() > width || image.height() > height {
        image
            .resize(width, height, FilterType::Triangle)
            .into_rgba8()
    } else {
        image.into_rgba8()
    };
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(Arc::new(RenderImage::new([Frame::new(pixels)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_brand_mark_decodes() {
        let art = decode(include_bytes!("../assets/mark.png"), true).unwrap();
        assert!(i32::from(art.size(0).width) > 0);
    }

    #[test]
    fn decodes_avif_for_pages_and_scales_covers() {
        let bytes = include_bytes!("../assets/mark.avif");
        let page = decode(bytes, false).unwrap();
        let cover = decode(bytes, true).unwrap();
        let size = page.size(0);
        assert!(i32::from(size.width) > 380);
        assert_eq!(i32::from(cover.size(0).width), 380);
        assert!(i32::from(cover.size(0).height) <= 570);
        assert_eq!(
            decode_avif(bytes, Limits::default(), 1).unwrap_err(),
            Failure::Invalid
        );
    }

    #[test]
    fn rejects_invalid_image_payloads() {
        assert_eq!(
            decode(b"<html>not an image</html>", false).unwrap_err(),
            Failure::Invalid
        );
    }
}
