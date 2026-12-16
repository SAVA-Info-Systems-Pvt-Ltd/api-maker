//! What the pixels of an image are, and the changes made to them before they are written : the size, the
//! background of a JPEG.

use std::collections::HashMap;

use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, RgbImage, RgbaImage};

/// The pixels an image was found to have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Analysis {
    /// Every pixel is fully opaque.
    pub(crate) opaque: bool,
    /// Every pixel is a grey (red, green and blue the same).
    pub(crate) gray: bool,
    /// The colours, in the order they are met, when there are 256 or fewer.
    pub(crate) palette: Option<Vec<[u8; 4]>>,
}

/// Reads every pixel once : opaque, grey, the colours up to 256.
pub(crate) fn analyse(rgba: &RgbaImage) -> Analysis {
    let mut opaque = true;
    let mut gray = true;
    let mut colors: HashMap<[u8; 4], ()> = HashMap::with_capacity(257);
    let mut palette: Vec<[u8; 4]> = Vec::with_capacity(257);
    let mut counting = true;
    for pixel in rgba.pixels() {
        let [red, green, blue, alpha] = pixel.0;
        opaque &= alpha == u8::MAX;
        gray &= red == green && green == blue;
        if counting && colors.insert(pixel.0, ()).is_none() {
            palette.push(pixel.0);
            counting = palette.len() <= 256;
        }
    }
    Analysis { opaque, gray, palette: (palette.len() <= 256).then_some(palette) }
}

/// The image at `width` × `height`, made with Lanczos 3 : sharp, without the steps of a plain average. A
/// transparent image is made smaller with its colours multiplied by their alpha : the colour of a pixel nobody
/// sees (often black) does not bleed into its neighbours as a dark fringe.
pub(crate) fn resize(image: DynamicImage, width: u32, height: u32) -> DynamicImage {
    if image.dimensions() == (width, height) {
        return image;
    }
    if !image.color().has_alpha() {
        return image.resize_exact(width, height, FilterType::Lanczos3);
    }
    let mut wide = image.into_rgba16();
    for pixel in wide.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            pixel[channel] = narrow((u32::from(pixel[channel]) * alpha + 32_767) / 65_535);
        }
    }
    let mut resized = image::imageops::resize(&wide, width, height, FilterType::Lanczos3);
    for pixel in resized.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in 0..3 {
            let scaled = u32::from(pixel[channel]) * 65_535 + alpha / 2;
            // A pixel nobody sees is black.
            pixel[channel] = scaled.checked_div(alpha).map_or(0, |value| narrow(value.min(65_535)));
        }
    }
    DynamicImage::ImageRgba16(resized)
}

/// A value of 16 bits held in a `u32`.
fn narrow(value: u32) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

/// The image on a background of one colour, without alpha : what a JPEG holds.
pub(crate) fn flatten(image: &DynamicImage, background: [u8; 3]) -> RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    let mut flat = RgbImage::new(rgba.width(), rgba.height());
    for (into, pixel) in flat.pixels_mut().zip(rgba.pixels()) {
        let alpha = u16::from(pixel[3]);
        for channel in 0..3 {
            let over = u16::from(pixel[channel]) * alpha + u16::from(background[channel]) * (255 - alpha);
            into[channel] = u8::try_from((u32::from(over) + 127) / 255).unwrap_or(u8::MAX);
        }
    }
    flat
}
