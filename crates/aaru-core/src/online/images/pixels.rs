//! Decoding an image, and making it smaller.

use std::io::Cursor;

use anyhow::Result;
use image::imageops::FilterType;
use image::{Frame, ImageFormat, ImageReader, Limits, RgbaImage};

use super::MAX_SIDE;

/// Always decoded and written again, even when small enough: what is kept is an
/// image, whatever the site sent.
pub(super) fn shrink(bytes: &[u8], width: u32) -> Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    smaller(bytes, width)?.write_to(&mut out, ImageFormat::WebP)?;
    Ok(out.into_inner())
}

/// What a site sent, ready to be drawn without being kept.
pub(super) fn read(bytes: &[u8], width: u32) -> Result<Frame> {
    Ok(Frame::new(blue_first(smaller(bytes, width)?)))
}

fn smaller(bytes: &[u8], width: u32) -> Result<RgbaImage> {
    let format = match bytes {
        [b'R', b'I', b'F', b'F', ..] => ImageFormat::WebP,
        [0xff, 0xd8, ..] => ImageFormat::Jpeg,
        _ => ImageFormat::Png,
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let mut image = reader.decode()?;
    if image.width() > width {
        image = image.resize(width, u32::MAX, FilterType::Lanczos3);
    }
    Ok(image.into_rgba8())
}

/// The order that the graphics card expects.
fn blue_first(mut image: RgbaImage) -> RgbaImage {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    image
}

/// Whether a file kept here was cut short, emptied or filled with zeros. Only one whose length is
/// not what its header says is decoded to know: one that can be read is never refused.
pub(super) fn is_damaged(bytes: &[u8]) -> bool {
    let whole = told_length(bytes) == Some(bytes.len() as u64);
    !whole && decode(bytes, false).is_none()
}

/// Length of a WebP file, according to its header.
fn told_length(bytes: &[u8]) -> Option<u64> {
    let (size, rest) = bytes.strip_prefix(b"RIFF")?.split_first_chunk()?;
    // The size does not count what comes before "WEBP".
    rest.starts_with(b"WEBP")
        .then(|| u64::from(u32::from_le_bytes(*size)) + 8)
}

/// An image kept here, ready to be drawn. `edge`: with a border of one pixel that repeats
/// its sides, to put images side by side without a line between them.
pub fn decode(bytes: &[u8], edge: bool) -> Option<Frame> {
    let image = image::load_from_memory_with_format(bytes, ImageFormat::WebP).ok()?;
    let mut image = image.into_rgba8();
    if edge {
        let (width, height) = image.dimensions();
        image = RgbaImage::from_fn(width + 2, height + 2, |x, y| {
            let inside = |at: u32, size: u32| at.saturating_sub(1).min(size - 1);
            *image.get_pixel(inside(x, width), inside(y, height))
        });
    }
    Some(Frame::new(blue_first(image)))
}

/// A square image made here: four bytes for each pixel, blue first, then how opaque it is.
pub fn drawn(side: u32, pixels: Vec<u8>) -> Option<Frame> {
    RgbaImage::from_raw(side, side, pixels).map(Frame::new)
}
