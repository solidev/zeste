//! A copy made, on a blocking thread: the image decoded (with limits, a
//! small file can claim an enormous image) and turned as its camera said,
//! each operation applied, then encoded in the type asked for.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, Rgba, RgbaImage};

use super::{Kind, Operation, READ};

/// Decodes, transforms and encodes: the work of a copy, on a blocking
/// thread.
pub(super) fn make(
    bytes: &[u8],
    operations: &[Operation],
    kind: Kind,
    quality: f32,
) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if reader.format().is_none_or(|f| !READ.contains(&f)) {
        return Err("not a JPEG, PNG, GIF or WebP image".to_owned());
    }
    // A small file can claim an enormous image.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(512 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    for operation in operations {
        image = apply(image, *operation);
    }
    encode(&image, kind, quality)
}

/// The image resized, contained or covered as `operation` says.
fn apply(image: DynamicImage, operation: Operation) -> DynamicImage {
    let (iw, ih) = (image.width().max(1), image.height().max(1));
    match operation {
        Operation::Resize(w, h) => {
            // One side asked: it is exact, the other follows (rounded).
            // Both: the image fits in them.
            let follow = |side: u32, of: u32, by: u32| {
                ((u64::from(side) * u64::from(of) + u64::from(by) / 2) / u64::from(by)).max(1)
                    as u32
            };
            match (w, h) {
                (0, 0) => image.resize_exact(128, follow(128, ih, iw), FilterType::Lanczos3),
                (w, 0) => image.resize_exact(w, follow(w, ih, iw), FilterType::Lanczos3),
                (0, h) => image.resize_exact(follow(h, iw, ih), h, FilterType::Lanczos3),
                (w, h) => image.resize(w, h, FilterType::Lanczos3),
            }
        }
        Operation::Contain(w, h, background) => {
            let fitted = image.resize(w, h, FilterType::Lanczos3).to_rgba8();
            let mut out = RgbaImage::from_pixel(w, h, Rgba(background));
            let x = (w - fitted.width().min(w)) / 2;
            let y = (h - fitted.height().min(h)) / 2;
            image::imageops::overlay(&mut out, &fitted, i64::from(x), i64::from(y));
            DynamicImage::ImageRgba8(out)
        }
        Operation::Cover(w, h) => image.resize_to_fill(w, h, FilterType::Lanczos3),
    }
}

/// The image in `kind`, at `quality` for WebP and JPEG; what is
/// transparent is white in a JPEG.
fn encode(image: &DynamicImage, kind: Kind, quality: f32) -> Result<Vec<u8>, String> {
    let has_alpha = image.color().has_alpha();
    match kind {
        Kind::Webp => {
            let (w, h) = (image.width(), image.height());
            let memory = match has_alpha {
                true => {
                    let rgba = image.to_rgba8();
                    webp::Encoder::from_rgba(&rgba, w, h).encode(quality)
                }
                false => {
                    let rgb = image.to_rgb8();
                    webp::Encoder::from_rgb(&rgb, w, h).encode(quality)
                }
            };
            Ok(memory.to_vec())
        }
        Kind::Png => {
            let mut out = Vec::new();
            image
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            Ok(out)
        }
        Kind::Jpeg => {
            // No transparency in a JPEG: what is transparent is white.
            let rgb = match has_alpha {
                true => {
                    let rgba = image.to_rgba8();
                    let mut flat =
                        RgbaImage::from_pixel(rgba.width(), rgba.height(), Rgba([255; 4]));
                    image::imageops::overlay(&mut flat, &rgba, 0, 0);
                    DynamicImage::ImageRgba8(flat).to_rgb8()
                }
                false => image.to_rgb8(),
            };
            let mut out = Vec::new();
            let encoder =
                image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.round() as u8);
            rgb.write_with_encoder(encoder).map_err(|e| e.to_string())?;
            Ok(out)
        }
    }
}
