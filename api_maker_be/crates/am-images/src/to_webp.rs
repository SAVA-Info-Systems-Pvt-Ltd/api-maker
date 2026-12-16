//! WebP as libwebp writes it.

use image::DynamicImage;
use webp::{Encoder, WebPConfig};

use crate::{Error, MOST_SIDE, Options, WebpMode, pixels};

/// How much larger a lossless WebP may be than the lossy one and still be kept by [`WebpMode::Auto`] : every pixel
/// as it was is worth a tenth more.
const LOSSLESS_ALLOWANCE_PERCENT: usize = 110;

/// The image as a WebP, and whether it was written without loss.
pub(crate) fn encode(
    image: &DynamicImage,
    options: &Options,
    quality: u8,
    lossless_before: bool,
) -> Result<(Vec<u8>, bool), Error> {
    if image.width() > MOST_SIDE || image.height() > MOST_SIDE {
        return Err(Error::TooLarge { width: image.width(), height: image.height() });
    }
    let opaque = !image.color().has_alpha() || pixels::analyse(&image.to_rgba8()).opaque;
    let samples = if opaque { image.to_rgb8().into_raw() } else { image.to_rgba8().into_raw() };
    let encoder = if opaque {
        Encoder::from_rgb(&samples, image.width(), image.height())
    } else {
        Encoder::from_rgba(&samples, image.width(), image.height())
    };
    let effort = i32::from(options.effort.min(6));
    let write = |lossless: bool| -> Result<Vec<u8>, Error> {
        let mut config = WebPConfig::new().map_err(|()| Error::Encode("libwebp has no settings".to_owned()))?;
        config.method = effort;
        if lossless {
            config.lossless = 1;
            // Without loss, the quality is how hard it tries : as hard as the effort says.
            config.quality = f32::from(options.effort.min(6)) * 100.0 / 6.0;
            // The colour of a pixel nobody sees may change : it compresses better.
            config.exact = 0;
        } else {
            config.quality = f32::from(quality);
            config.alpha_quality = 100;
            // RGB to YUV which keeps the edges of colours sharp (libwebp's `-sharp_yuv`).
            config.use_sharp_yuv = 1;
        }
        let written = encoder.encode_advanced(&config).map_err(|error| Error::Encode(format!("{error:?}")))?;
        Ok(written.to_vec())
    };
    match options.webp {
        WebpMode::Lossless => Ok((write(true)?, true)),
        WebpMode::Lossy => Ok((write(false)?, false)),
        WebpMode::Auto if !lossless_before => Ok((write(false)?, false)),
        WebpMode::Auto => {
            let lossy = write(false)?;
            let lossless = write(true)?;
            if lossless.len() * 100 <= lossy.len() * LOSSLESS_ALLOWANCE_PERCENT {
                Ok((lossless, true))
            } else {
                Ok((lossy, false))
            }
        }
    }
}
