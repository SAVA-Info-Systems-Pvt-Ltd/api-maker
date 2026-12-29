//! Images which move : each frame is made to the box, then all of them are written again as a GIF or as a WebP which moves.

use std::io::Cursor;

use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::codecs::webp::WebPDecoder;
use image::metadata::LoopCount;
use image::{AnimationDecoder, Delay, DynamicImage, Frame, Frames, RgbaImage};
use webp::{AnimEncoder, AnimFrame, WebPConfig};

use crate::{Compressed, Error, Format, Info, MOST_FRAMES, Options, cut, decode_error, limits, pixels};

/// How hard the colours of a GIF are looked for : from 1 (the best ones) to 30 (the fastest).
const SPEED: i32 = 10;

/// A frame, and for how many thousandths of a second it is shown.
type Shown = (RgbaImage, u32);

/// Makes an animation smaller. `before` : what it is.
pub(crate) fn compress(bytes: &[u8], before: Info, target: Format, options: &Options) -> Result<Compressed, Error> {
    let (frames, times) = frames_of(bytes, before.format)?;
    let shape = cut(before.width, before.height, options);
    let made = frames.take(MOST_FRAMES).map(|frame| {
        let frame = frame.map_err(|error| decode_error(&error))?;
        let (thousandths, of) = frame.delay().numer_denom_ms();
        let mut image = DynamicImage::ImageRgba8(frame.into_buffer());
        if shape.scaled != (before.width, before.height) {
            image = pixels::resize(image, shape.scaled.0, shape.scaled.1);
        }
        if shape.kept != shape.scaled {
            image = image.crop_imm(shape.at.0, shape.at.1, shape.kept.0, shape.kept.1);
        }
        Ok((image.into_rgba8(), thousandths / of.max(1)))
    });
    let bytes = if target == Format::Gif {
        to_gif(made, Some(times))?
    } else {
        to_webp(&made.collect::<Result<Vec<Shown>, Error>>()?, times, options)?
    };
    Ok(Compressed {
        bytes,
        format: target,
        width: shape.kept.0,
        height: shape.kept.1,
        before,
        lossless: false,
        turned: false,
        resized: shape.kept != (before.width, before.height),
        metadata_removed: false,
    })
}

/// The frames of an animation, each one whole, and how many times they are shown.
fn frames_of(bytes: &[u8], format: Format) -> Result<(Frames<'_>, LoopCount), Error> {
    use image::ImageDecoder as _;
    let refused = |error: image::ImageError| decode_error(&error);
    if format == Format::Gif {
        let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(refused)?;
        decoder.set_limits(limits()).map_err(refused)?;
        let times = decoder.loop_count();
        Ok((decoder.into_frames(), times))
    } else {
        let mut decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(refused)?;
        decoder.set_limits(limits()).map_err(refused)?;
        let times = decoder.loop_count();
        Ok((decoder.into_frames(), times))
    }
}

/// Writes frames as a GIF. `times` : how many times they are shown, none for an image which does not move.
pub(crate) fn to_gif(
    frames: impl Iterator<Item = Result<Shown, Error>>,
    times: Option<LoopCount>,
) -> Result<Vec<u8>, Error> {
    let refused = |error: image::ImageError| Error::Encode(error.to_string());
    let mut written = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut written, SPEED);
    if let Some(times) = times {
        let times = match times {
            LoopCount::Finite(times) => Repeat::Finite(u16::try_from(times.get()).unwrap_or(u16::MAX)),
            LoopCount::Infinite => Repeat::Infinite,
        };
        encoder.set_repeat(times).map_err(refused)?;
    }
    for frame in frames {
        let (mut image, thousandths) = frame?;
        // A pixel of a GIF is there or is not.
        for pixel in image.pixels_mut() {
            pixel[3] = if pixel[3] < 128 { 0 } else { u8::MAX };
        }
        let delay = Delay::from_numer_denom_ms(thousandths, 1);
        encoder.encode_frame(Frame::from_parts(image, 0, 0, delay)).map_err(refused)?;
    }
    drop(encoder);
    Ok(written)
}

/// Writes frames as a WebP which moves.
fn to_webp(frames: &[Shown], times: LoopCount, options: &Options) -> Result<Vec<u8>, Error> {
    let Some((first, _)) = frames.first() else { return Err(Error::Decode("it has no frame".to_owned())) };
    let mut config = WebPConfig::new().map_err(|()| Error::Encode("libwebp has no settings".to_owned()))?;
    config.method = i32::from(options.effort.min(6));
    config.quality = f32::from(options.quality.clamp(1, 100));
    let mut encoder = AnimEncoder::new(first.width(), first.height(), &config);
    encoder.set_loop_count(match times {
        LoopCount::Finite(times) => i32::try_from(times.get().min(u32::from(u16::MAX))).unwrap_or(0),
        LoopCount::Infinite => 0,
    });
    let mut at: i32 = 0;
    for (image, thousandths) in frames {
        encoder.add_frame(AnimFrame::from_rgba(image.as_raw(), image.width(), image.height(), at));
        at = at.saturating_add(i32::try_from(*thousandths).unwrap_or(i32::MAX));
    }
    let written = encoder.try_encode().map_err(|error| Error::Encode(format!("{error:?}")))?;
    let mut written = written.to_vec();
    last_as_long(&mut written, u32::try_from(at).unwrap_or(0));
    Ok(written)
}

/// Shows the last frame of a WebP until `whole` thousandths of a second are over : the encoder is told when each frame begins, and
/// guesses when the last one ends.
fn last_as_long(bytes: &mut [u8], whole: u32) {
    /// Where a chunk `ANMF` says how long its frame is shown (3 bytes), after its name and its size.
    const LASTS: usize = 8 + 12;
    let mut at = 12;
    let (mut before, mut last) = (0_u32, None);
    while at + LASTS + 3 <= bytes.len() {
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        if &bytes[at..at + 4] == b"ANMF" {
            let place = at + LASTS;
            let shown = u32::from_le_bytes([bytes[place], bytes[place + 1], bytes[place + 2], 0]);
            before += last.map_or(0, |(_, shown)| shown);
            last = Some((place, shown));
        }
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        at = at.saturating_add(8).saturating_add(size).saturating_add(size & 1);
    }
    if let Some((place, _)) = last {
        let shown = whole.saturating_sub(before).min(0x00FF_FFFF).to_le_bytes();
        bytes[place..place + 3].copy_from_slice(&shown[..3]);
    }
}
