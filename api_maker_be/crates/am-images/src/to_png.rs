//! PNG written with the `png` crate, in the smallest form which holds every pixel as it is : a palette (of 1, 2, 4 or
//! 8 bits a pixel) for 256 colours or fewer, greys without colour, no alpha channel when every pixel is opaque. With
//! `reduce_colors`, an image of more colours gets a palette of 256 made with NeuQuant, the error of each pixel spread
//! over its neighbours (Floyd–Steinberg) so gradients do not turn into bands.

use std::collections::HashMap;

use color_quant::NeuQuant;
use image::{DynamicImage, RgbaImage};
use png::{BitDepth, ColorType, Compression, Encoder, Filter};

use crate::{Error, pixels};

/// The most colours of a palette.
const MOST_COLORS: usize = 256;
/// Below this many pixels NeuQuant learns from every pixel ; above it from one in ten (as fast, nearly as good).
const SMALL_IMAGE: usize = 250_000;

/// The pixels as one form of PNG holds them.
struct Form {
    color: ColorType,
    depth: BitDepth,
    /// The rows, each starting on a byte.
    data: Vec<u8>,
    palette: Option<Vec<u8>>,
    /// The alpha of the first entries of the palette (the others are opaque).
    trns: Option<Vec<u8>>,
    /// The filters tried, the smallest result kept : a palette compresses best without one, mostly.
    filters: &'static [Filter],
}

/// The image as a PNG, and whether every pixel is kept as it was.
pub(crate) fn encode(image: &DynamicImage, reduce_colors: bool) -> Result<(Vec<u8>, bool), Error> {
    let rgba = image.to_rgba8();
    let analysis = pixels::analyse(&rgba);
    let (form, lossless) = match analysis.palette {
        // Many greys and nothing transparent : grey samples, without a palette to write.
        Some(palette) if !(analysis.gray && analysis.opaque && palette.len() > 16) => (indexed(&rgba, palette), true),
        Some(_) => (direct(&rgba, analysis.gray, analysis.opaque), true),
        None if reduce_colors => (quantized(&rgba), false),
        None => (direct(&rgba, analysis.gray, analysis.opaque), true),
    };
    let mut best: Option<Vec<u8>> = None;
    for filter in form.filters {
        let written = write(&rgba, &form, *filter)?;
        if best.as_ref().is_none_or(|kept| written.len() < kept.len()) {
            best = Some(written);
        }
    }
    best.map(|bytes| (bytes, lossless)).ok_or_else(|| Error::Encode("no PNG was written".to_owned()))
}

fn write(rgba: &RgbaImage, form: &Form, filter: Filter) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, rgba.width(), rgba.height());
    encoder.set_color(form.color);
    encoder.set_depth(form.depth);
    encoder.set_compression(Compression::High);
    encoder.set_filter(filter);
    if let Some(palette) = &form.palette {
        encoder.set_palette(palette.clone());
    }
    if let Some(trns) = &form.trns {
        encoder.set_trns(trns.clone());
    }
    let failed = |error: png::EncodingError| Error::Encode(error.to_string());
    let mut writer = encoder.write_header().map_err(failed)?;
    writer.write_image_data(&form.data).map_err(failed)?;
    writer.finish().map_err(failed)?;
    Ok(out)
}

/// Greys or colours, with alpha or without.
fn direct(rgba: &RgbaImage, gray: bool, opaque: bool) -> Form {
    let (color, channels): (ColorType, &[usize]) = match (gray, opaque) {
        (true, true) => (ColorType::Grayscale, &[0]),
        (true, false) => (ColorType::GrayscaleAlpha, &[0, 3]),
        (false, true) => (ColorType::Rgb, &[0, 1, 2]),
        (false, false) => (ColorType::Rgba, &[0, 1, 2, 3]),
    };
    let mut data = Vec::with_capacity(rgba.as_raw().len() / 4 * channels.len());
    for pixel in rgba.pixels() {
        data.extend(channels.iter().map(|channel| pixel[*channel]));
    }
    Form { color, depth: BitDepth::Eight, data, palette: None, trns: None, filters: &[Filter::Adaptive] }
}

/// The luminance of a colour, to order a palette : neighbouring entries then hold neighbouring colours, which the
/// filters of PNG predict better.
fn luminance(color: [u8; 4]) -> u32 {
    299 * u32::from(color[0]) + 587 * u32::from(color[1]) + 114 * u32::from(color[2])
}

/// The colours (256 or fewer) as a palette : the transparent ones first, so the alphas written are only theirs.
fn indexed(rgba: &RgbaImage, mut palette: Vec<[u8; 4]>) -> Form {
    palette.sort_by_key(|color| (color[3] == u8::MAX, color[3], luminance(*color)));
    let index_of: HashMap<[u8; 4], u8> =
        palette.iter().enumerate().map(|(at, color)| (*color, u8::try_from(at).unwrap_or(u8::MAX))).collect();
    let indexes: Vec<u8> = rgba.pixels().map(|pixel| index_of.get(&pixel.0).copied().unwrap_or(0)).collect();
    palette_form(rgba.width(), &palette, &indexes)
}

/// The form of a palette and the index of each pixel : as few bits a pixel as the palette needs.
fn palette_form(width: u32, palette: &[[u8; 4]], indexes: &[u8]) -> Form {
    let (depth, bits) = match palette.len() {
        0..=2 => (BitDepth::One, 1),
        3..=4 => (BitDepth::Two, 2),
        5..=16 => (BitDepth::Four, 4),
        _ => (BitDepth::Eight, 8),
    };
    let width = usize::try_from(width).unwrap_or(usize::MAX).max(1);
    let per_byte = 8 / bits;
    let row_bytes = width.div_ceil(per_byte);
    let mut data = Vec::with_capacity(row_bytes * (indexes.len() / width));
    for row in indexes.chunks(width) {
        for group in row.chunks(per_byte) {
            let mut byte = 0_u8;
            for (at, index) in group.iter().enumerate() {
                let shift = 8 - bits * (at + 1);
                byte |= index << shift;
            }
            data.push(byte);
        }
    }
    let alphas: Vec<u8> = palette.iter().map(|color| color[3]).take_while(|alpha| *alpha < u8::MAX).collect();
    Form {
        color: ColorType::Indexed,
        depth,
        data,
        palette: Some(palette.iter().flat_map(|color| [color[0], color[1], color[2]]).collect()),
        trns: (!alphas.is_empty()).then_some(alphas),
        filters: &[Filter::NoFilter, Filter::Adaptive],
    }
}

/// A palette of 256 colours learned with NeuQuant, each pixel the entry nearest to it once the error of the pixels
/// before it is added (Floyd–Steinberg : 7/16 right, 3/16 below left, 5/16 below, 1/16 below right).
fn quantized(rgba: &RgbaImage) -> Form {
    let samples = rgba.as_raw();
    let count = samples.len() / 4;
    let quant = NeuQuant::new(if count < SMALL_IMAGE { 1 } else { 10 }, MOST_COLORS, samples);
    let map = quant.color_map_rgba();
    let palette: Vec<[u8; 4]> = map.as_chunks::<4>().0.to_vec();
    let width = usize::try_from(rgba.width()).unwrap_or(usize::MAX).max(1);
    let mut indexes = Vec::with_capacity(count);
    // The error carried to this row and to the next, per channel, in sixteenths.
    let mut here = vec![[0_i32; 4]; width + 2];
    let mut below = vec![[0_i32; 4]; width + 2];
    for row in samples.chunks_exact(width * 4) {
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            let mut wanted = [0_u8; 4];
            for channel in 0..4 {
                let value = i32::from(pixel[channel]) + here[x + 1][channel] / 16;
                wanted[channel] = u8::try_from(value.clamp(0, 255)).unwrap_or(u8::MAX);
            }
            let index = quant.index_of(&wanted);
            let chosen = palette.get(index).copied().unwrap_or(wanted);
            for channel in 0..4 {
                let error = i32::from(wanted[channel]) - i32::from(chosen[channel]);
                here[x + 2][channel] += error * 7;
                below[x][channel] += error * 3;
                below[x + 1][channel] += error * 5;
                below[x + 2][channel] += error;
            }
            indexes.push(u8::try_from(index).unwrap_or(u8::MAX));
        }
        std::mem::swap(&mut here, &mut below);
        below.iter_mut().for_each(|carried| *carried = [0; 4]);
    }
    // The transparent entries first, as `indexed` writes them : the indexes follow their entries.
    let mut order: Vec<usize> = (0..palette.len()).collect();
    order.sort_by_key(|at| (palette[*at][3] == u8::MAX, palette[*at][3], luminance(palette[*at])));
    let mut moved_to = vec![0_u8; palette.len()];
    for (new, old) in order.iter().enumerate() {
        moved_to[*old] = u8::try_from(new).unwrap_or(u8::MAX);
    }
    let sorted: Vec<[u8; 4]> = order.iter().map(|at| palette[*at]).collect();
    let indexes: Vec<u8> = indexes.iter().map(|index| moved_to[usize::from(*index)]).collect();
    palette_form(rgba.width(), &sorted, &indexes)
}
