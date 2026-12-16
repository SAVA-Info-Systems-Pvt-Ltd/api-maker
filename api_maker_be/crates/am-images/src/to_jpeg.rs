//! JPEG as MozJPEG writes it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use image::DynamicImage;
use mozjpeg::{ColorSpace, Compress};

use crate::{Chroma, Error, Options, pixels};

/// Where the colour space of an ICC profile is written in its header (`RGB `, `GRAY`, `CMYK`).
const ICC_SPACE: std::ops::Range<usize> = 16..20;

/// The image as a JPEG at `quality` (1 to 100). A grey image is one component ; transparency is flattened onto the
/// background ; the ICC profile is written when it is kept and its colour space is the one of the pixels.
pub(crate) fn encode(
    image: &DynamicImage,
    options: &Options,
    quality: u8,
    icc: Option<&[u8]>,
) -> Result<Vec<u8>, Error> {
    let flat = pixels::flatten(image, options.background);
    let gray = flat.pixels().all(|pixel| pixel[0] == pixel[1] && pixel[1] == pixel[2]);
    let (width, height) = (usize::try_from(flat.width()), usize::try_from(flat.height()));
    let (Ok(width), Ok(height)) = (width, height) else { return Err(Error::Encode("too large".to_owned())) };
    let (samples, space, profile_space): (Vec<u8>, ColorSpace, &[u8]) = if gray {
        (flat.pixels().map(|pixel| pixel[0]).collect(), ColorSpace::JCS_GRAYSCALE, b"GRAY")
    } else {
        (flat.into_raw(), ColorSpace::JCS_RGB, b"RGB ")
    };
    let icc = icc.filter(|profile| options.keep_icc && profile.get(ICC_SPACE) == Some(profile_space));
    // libjpeg reports its errors by unwinding (the `unwinding` feature of mozjpeg-sys) : caught here, it is the
    // error of this image and nothing else.
    let written = catch_unwind(AssertUnwindSafe(|| -> std::io::Result<Vec<u8>> {
        let mut compress = Compress::new(space);
        compress.set_size(width, height);
        compress.set_quality(f32::from(quality));
        compress.set_optimize_coding(true);
        if options.progressive {
            compress.set_progressive_mode();
        } else {
            // MozJPEG writes progressive scans by default : without a script of scans, it is one scan.
            compress.set_optimize_scans(false);
        }
        if !gray {
            let (cb, cr) = match options.chroma {
                Chroma::Quarter => ((2, 2), (2, 2)),
                Chroma::Half => ((2, 1), (2, 1)),
                Chroma::Full => ((1, 1), (1, 1)),
            };
            compress.set_chroma_sampling_pixel_sizes(cb, cr);
        }
        let mut started = compress.start_compress(Vec::with_capacity(samples.len() / 8))?;
        if let Some(profile) = icc {
            started.write_icc_profile(profile);
        }
        started.write_scanlines(&samples)?;
        started.finish()
    }));
    match written {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(error)) => Err(Error::Encode(error.to_string())),
        Err(panic) => Err(Error::Encode(
            panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|said| (*said).to_owned()))
                .unwrap_or_else(|| "MozJPEG failed".to_owned()),
        )),
    }
}
