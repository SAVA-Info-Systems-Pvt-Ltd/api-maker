//! Images made smaller for the web.
//!
//! An image is read with `image` (JPEG, PNG, WebP, GIF, BMP), turned the way its EXIF says it is seen, made to fit a
//! box (never larger, its proportions kept), and written again :
//!
//! - **JPEG** with MozJPEG : trellis quantisation, optimised Huffman tables, progressive scans ; a grey image as one
//!   component ;
//! - **WebP** with libwebp : lossy at a quality, or lossless. `Auto` writes a photo lossy and an image which came
//!   without loss (PNG, GIF, a lossless WebP) both ways, and keeps the lossless one unless it is clearly larger ;
//! - **PNG** with the `png` crate, after the reductions which lose nothing (an alpha channel nobody sees, colours
//!   which are greys, a palette when there are 256 colours or fewer) and, when asked, a palette of 256 colours made
//!   with NeuQuant, which loses some.
//!
//! What a camera writes into a file (EXIF and its GPS position, XMP, IPTC) is not written again : its orientation is
//! applied to the pixels instead. The colour profile (ICC) of a JPEG is kept unless asked otherwise. An animation is
//! refused ([`Error::Animated`]) rather than flattened to its first frame.
//!
//! Everything here is synchronous and takes the processor : a server calls it on a thread of its own.
//!
//! The server itself reads headers only ([`info`]) : making an image smaller ([`compress`], the feature `codec`, with
//! the encoders of MozJPEG, libwebp and PNG) is done by the program `am_tools`, which the server starts when a page
//! asks for it. The options, the facts and the errors travel between the two as JSON, the bytes of an image as they
//! are.

mod format;
#[cfg(feature = "codec")]
mod pixels;
#[cfg(feature = "codec")]
mod to_jpeg;
#[cfg(feature = "codec")]
mod to_png;
#[cfg(feature = "codec")]
mod to_webp;

#[cfg(test)]
mod tests;

use std::io::Cursor;

#[cfg(feature = "codec")]
use image::DynamicImage;
#[cfg(feature = "codec")]
use image::metadata::Orientation;
use image::{ImageDecoder, ImageReader, Limits};
use serde::{Deserialize, Serialize};

pub use format::Format;

/// The widest and the highest image read, in pixels : a few bytes of PNG can say 100 000 × 100 000. It is also the
/// most a side of a WebP holds.
pub const MOST_SIDE: u32 = 16_383;
/// The most memory the decoder of one image may take (`image` counts the pixels it makes).
const MOST_MEMORY: u64 = 512 << 20;

/// The format the result is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Target {
    /// The format of the image : JPEG, PNG and WebP are written again as what they are.
    #[default]
    Keep,
    /// JPEG : a transparent image gets [`Options::background`] behind it.
    Jpeg,
    /// WebP, lossy or lossless as [`Options::webp`] says.
    Webp,
    /// PNG, without loss unless [`Options::reduce_colors`].
    Png,
}

/// How a WebP is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WebpMode {
    /// Lossy for an image which came with loss (a JPEG, a lossy WebP) ; for the others both ways, and the lossless one
    /// unless it is more than a tenth larger.
    #[default]
    Auto,
    /// At [`Options::quality`].
    Lossy,
    /// Every pixel as it is.
    Lossless,
}

/// How much of the colour a JPEG keeps (its chroma subsampling).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Chroma {
    /// 4:2:0 : a quarter of it, what cameras write. The smallest.
    #[default]
    Quarter,
    /// 4:2:2 : half of it.
    Half,
    /// 4:4:4 : all of it, for text and thin coloured lines.
    Full,
}

/// How an image is made to the size asked for (Supabase's image transformations : `resize` of `/render/image`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Resize {
    /// Inside the box, its proportions kept (`contain`) : never larger than it is.
    #[default]
    Fit,
    /// Fills the box, its proportions kept, what goes past it cut off around the centre (`cover`) : never larger than
    /// it is (a smaller image fills what it can).
    Cover,
    /// The size asked for exactly, its proportions not kept (`fill`) : never larger than it is on a side.
    Fill,
}

/// How an image is made smaller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// The widest the result may be, in pixels ; `None` (or 0) for no limit.
    pub max_width: Option<u32>,
    /// The highest the result may be, in pixels ; `None` (or 0) for no limit.
    pub max_height: Option<u32>,
    /// 1 (smallest) to 100 (best) : JPEG and lossy WebP.
    pub quality: u8,
    /// The format of the result.
    pub target: Target,
    /// How a WebP is written.
    pub webp: WebpMode,
    /// 0 (fast) to 6 (smallest) : how hard libwebp works.
    pub effort: u8,
    /// A JPEG is drawn coarse first, then sharper : smaller too, with MozJPEG.
    pub progressive: bool,
    /// How much of the colour a JPEG keeps.
    pub chroma: Chroma,
    /// The colour profile of a JPEG is written into the result : without it, its pixels are read as sRGB.
    pub keep_icc: bool,
    /// A PNG of more than 256 colours is made a palette of 256 (with dithering) : much smaller, with some loss.
    pub reduce_colors: bool,
    /// What transparent pixels become in a JPEG, which has no transparency.
    pub background: [u8; 3],
    /// How the image is made to the box of `max_width` × `max_height`.
    #[serde(default)]
    pub resize: Resize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            max_width: None,
            max_height: None,
            quality: 80,
            target: Target::Keep,
            webp: WebpMode::Auto,
            effort: 4,
            progressive: true,
            chroma: Chroma::Quarter,
            keep_icc: true,
            reduce_colors: false,
            background: [255, 255, 255],
            resize: Resize::Fit,
        }
    }
}

/// What an image is, read from its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Info {
    /// Its format, read from its first bytes.
    pub format: Format,
    /// Its width in pixels, as it is stored (before its EXIF orientation).
    pub width: u32,
    /// Its height in pixels, as it is stored.
    pub height: u32,
    /// Whether it has an alpha channel (whether a pixel is transparent is not read).
    pub has_alpha: bool,
    /// More than one frame : a GIF, a WebP or a PNG (APNG) which moves.
    pub animated: bool,
    /// Whether it was stored without loss : PNG, GIF, BMP, a lossless WebP.
    pub lossless: bool,
}

/// What [`compress`] made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compressed {
    /// The file. Between am_tools and the server it is the body of the answer, not a part of its JSON.
    #[serde(skip)]
    pub bytes: Vec<u8>,
    /// Its format.
    pub format: Format,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// The image it was made from.
    pub before: Info,
    /// Whether it was written without loss (PNG without [`Options::reduce_colors`], a lossless WebP).
    pub lossless: bool,
    /// The image was turned as its EXIF orientation said.
    pub turned: bool,
    /// The image was made smaller to fit the box.
    pub resized: bool,
    /// The image had EXIF, XMP or IPTC data, which the result does not have.
    pub metadata_removed: bool,
}

/// Why an image was not made smaller.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
pub enum Error {
    /// A format which is not read here : SVG (no pixels), AVIF, TIFF, ICO, or no image at all.
    #[error("{} files are not read here", .0.name())]
    Unsupported(Format),
    /// A format which is read but not written again as itself (GIF, BMP) : another target is needed.
    #[error("{} files are not written here : choose WebP, PNG or JPEG for them", .0.name())]
    NotWritten(Format),
    /// More than one frame : the result would keep only the first.
    #[error("an animated image would lose its animation")]
    Animated,
    /// Larger than [`MOST_SIDE`] on a side.
    #[error("the image is {width} × {height} pixels : {MOST_SIDE} a side at most")]
    TooLarge {
        /// Its width.
        width: u32,
        /// Its height.
        height: u32,
    },
    /// The file is broken, or the decoder refused it.
    #[error("the image can not be read : {0}")]
    Decode(String),
    /// The encoder failed.
    #[error("the image can not be written : {0}")]
    Encode(String),
}

/// The limits every image is read with.
fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY);
    limits
}

/// The decoder of an image of a format which is read here.
fn decoder_of(bytes: &[u8], format: Format) -> Result<impl ImageDecoder + '_, Error> {
    let Some(known) = format.image_format() else { return Err(Error::Unsupported(format)) };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), known);
    reader.limits(limits());
    reader.into_decoder().map_err(|error| decode_error(&error))
}

fn decode_error(error: &image::ImageError) -> Error {
    match error {
        image::ImageError::Limits(_) => Error::Decode(format!("{error} ({MOST_SIDE} pixels a side at most)")),
        _ => Error::Decode(error.to_string()),
    }
}

/// What an image is, from its header : nothing of its pixels is decoded.
///
/// # Errors
///
/// A format which is not read here, a header which can not be read.
pub fn info(bytes: &[u8]) -> Result<Info, Error> {
    let format = Format::of(bytes);
    let decoder = decoder_of(bytes, format)?;
    let (width, height) = decoder.dimensions();
    Ok(Info {
        format,
        width,
        height,
        has_alpha: decoder.color_type().has_alpha(),
        animated: format::is_animated(bytes, format),
        lossless: format::is_lossless(bytes, format),
    })
}

/// The size an image of `width` × `height` takes to fit the box, its proportions kept : never larger than it is,
/// never 0. `None` or 0 is no limit on that side.
#[must_use]
pub fn fit(width: u32, height: u32, max_width: Option<u32>, max_height: Option<u32>) -> (u32, u32) {
    let limit = |max: Option<u32>| max.filter(|max| *max > 0);
    let (width_f, height_f) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let mut scale: f64 = 1.0;
    if let Some(max) = limit(max_width) {
        scale = scale.min(f64::from(max) / width_f);
    }
    if let Some(max) = limit(max_height) {
        scale = scale.min(f64::from(max) / height_f);
    }
    if scale >= 1.0 {
        return (width, height);
    }
    let side = |length: f64| -> u32 {
        let scaled = (length * scale).round();
        // Between 1 and the side it had : the scale is below 1.
        if scaled < 1.0 { 1 } else { side_of(scaled) }
    };
    (side(width_f).min(width), side(height_f).min(height))
}

/// What [`Resize::Cover`] and [`Resize::Fill`] make of an image of `width` × `height` for the box : the size it is
/// scaled to, then the part kept (its size and where it starts), centred. Never larger than the image on a side ; a
/// side of the box which is not given follows the proportions.
#[must_use]
pub fn cut(width: u32, height: u32, max_width: Option<u32>, max_height: Option<u32>, resize: Resize) -> Cut {
    let given = |side: Option<u32>| side.filter(|side| *side > 0);
    let (width_f, height_f) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let (Some(box_width), Some(box_height)) = (given(max_width), given(max_height)) else {
        // One side : the proportions decide the other one, as for `contain`.
        let (fit_width, fit_height) = fit(width, height, max_width, max_height);
        return Cut { scaled: (fit_width, fit_height), kept: (fit_width, fit_height), at: (0, 0) };
    };
    match resize {
        Resize::Fit => {
            let (fit_width, fit_height) = fit(width, height, Some(box_width), Some(box_height));
            Cut { scaled: (fit_width, fit_height), kept: (fit_width, fit_height), at: (0, 0) }
        }
        Resize::Fill => {
            let scaled = (box_width.min(width), box_height.min(height));
            Cut { scaled, kept: scaled, at: (0, 0) }
        }
        Resize::Cover => {
            let scale = (f64::from(box_width) / width_f).max(f64::from(box_height) / height_f).min(1.0);
            let scaled = (side_of(width_f * scale).min(width), side_of(height_f * scale).min(height));
            let kept = (box_width.min(scaled.0), box_height.min(scaled.1));
            let at = ((scaled.0 - kept.0) / 2, (scaled.1 - kept.1) / 2);
            Cut { scaled, kept, at }
        }
    }
}

/// What [`cut`] makes of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    /// The size the image is scaled to.
    pub scaled: (u32, u32),
    /// The size of the part kept.
    pub kept: (u32, u32),
    /// Where the part kept starts in the scaled image.
    pub at: (u32, u32),
}

/// A side of an image computed as a float, rounded, as `u32` : at least 1.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "rounded, and `as` saturates at the ends")]
pub(crate) fn side_of(value: f64) -> u32 {
    (value.round() as u32).max(1)
}

/// Makes an image smaller : read, turned as its EXIF says, made to fit the box, written as [`Options::target`]
/// says. The caller compares the sizes : a result which is not smaller than the file is no gain.
///
/// # Errors
///
/// A format which is not read or not written here, an animation, an image which is too large or broken, an
/// encoder which failed.
#[cfg(feature = "codec")]
pub fn compress(bytes: &[u8], options: &Options) -> Result<Compressed, Error> {
    let format = Format::of(bytes);
    if !format.is_read() {
        return Err(Error::Unsupported(format));
    }
    let target = match options.target {
        Target::Keep if format.is_written() => format,
        Target::Keep => return Err(Error::NotWritten(format)),
        Target::Jpeg => Format::Jpeg,
        Target::Webp => Format::Webp,
        Target::Png => Format::Png,
    };
    if format::is_animated(bytes, format) {
        return Err(Error::Animated);
    }
    let lossless_before = format::is_lossless(bytes, format);

    let mut decoder = decoder_of(bytes, format)?;
    let (stored_width, stored_height) = decoder.dimensions();
    let has_alpha = decoder.color_type().has_alpha();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc = decoder.icc_profile().ok().flatten().filter(|profile| !profile.is_empty());
    let metadata_removed = decoder.exif_metadata().ok().flatten().is_some_and(|exif| !exif.is_empty())
        || decoder.xmp_metadata().ok().flatten().is_some_and(|xmp| !xmp.is_empty())
        || decoder.iptc_metadata().ok().flatten().is_some_and(|iptc| !iptc.is_empty());
    let mut image = DynamicImage::from_decoder(decoder).map_err(|error| decode_error(&error))?;
    let turned = orientation != Orientation::NoTransforms;
    image.apply_orientation(orientation);

    let (width, height) = (image.width(), image.height());
    let shape = cut(width, height, options.max_width, options.max_height, options.resize);
    let resized = shape.scaled != (width, height) || shape.kept != shape.scaled;
    if shape.scaled != (width, height) {
        image = pixels::resize(image, shape.scaled.0, shape.scaled.1);
    }
    if shape.kept != shape.scaled {
        image = image.crop_imm(shape.at.0, shape.at.1, shape.kept.0, shape.kept.1);
    }

    let quality = options.quality.clamp(1, 100);
    let (bytes_out, lossless) = match target {
        Format::Jpeg => (to_jpeg::encode(&image, options, quality, icc.as_deref())?, false),
        Format::Webp => to_webp::encode(&image, options, quality, lossless_before)?,
        _ => to_png::encode(&image, options.reduce_colors)?,
    };
    Ok(Compressed {
        bytes: bytes_out,
        format: target,
        width: image.width(),
        height: image.height(),
        before: Info {
            format,
            width: stored_width,
            height: stored_height,
            has_alpha,
            animated: false,
            lossless: lossless_before,
        },
        lossless,
        turned,
        resized,
        metadata_removed,
    })
}
