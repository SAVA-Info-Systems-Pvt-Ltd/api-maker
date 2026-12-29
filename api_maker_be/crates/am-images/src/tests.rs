//! The images of these tests are drawn here : a photo (gradients and grain, every pixel another colour), a graphic
//! (a few flat colours), a logo (a disc on a transparent ground), greys. They make images smaller : the feature
//! `codec`.
#![cfg(feature = "codec")]

use std::io::Cursor;

use image::codecs::gif::GifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::{Delay, DynamicImage, Frame, GrayImage, ImageFormat, Luma, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;

/// The same grain every run.
struct Grain(u64);

impl Grain {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 56) as u8
    }
}

fn photo(width: u32, height: u32) -> RgbImage {
    let mut grain = Grain(7);
    RgbImage::from_fn(width, height, |x, y| {
        let mut noise = || i32::from(grain.next() % 24) - 12;
        let red = (x * 255 / width.max(1)) as i32 + noise();
        let green = (y * 255 / height.max(1)) as i32 + noise();
        let blue = ((x + y) * 127 / (width + height).max(1)) as i32 + 64 + noise();
        Rgb([red.clamp(0, 255) as u8, green.clamp(0, 255) as u8, blue.clamp(0, 255) as u8])
    })
}

fn graphic(width: u32, height: u32) -> RgbaImage {
    let colors = [[230, 57, 70, 255], [241, 250, 238, 255], [69, 123, 157, 255], [29, 53, 87, 255]];
    RgbaImage::from_fn(width, height, |x, y| Rgba(colors[((x / 20 + y / 15) % 4) as usize]))
}

/// A blue disc on a transparent ground, its edge a ring of partly transparent pixels.
fn logo(side: u32) -> RgbaImage {
    let centre = f64::from(side) / 2.0;
    RgbaImage::from_fn(side, side, |x, y| {
        let distance = ((f64::from(x) + 0.5 - centre).powi(2) + (f64::from(y) + 0.5 - centre).powi(2)).sqrt();
        let alpha = ((centre * 0.8 - distance + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
        // What a drawing program leaves under transparent pixels : black.
        if alpha == 0 { Rgba([0, 0, 0, 0]) } else { Rgba([20, 90, 200, alpha]) }
    })
}

fn jpeg_of(image: &DynamicImage, quality: u8) -> Vec<u8> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality).encode_image(image).expect("a JPEG");
    out
}

fn file_of(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).expect("an image");
    out.into_inner()
}

fn decoded(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).expect("it reads")
}

/// A JPEG with a segment of its own put right after its start (`FF D8`).
fn with_segment(jpeg: &[u8], marker: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, marker]);
    out.extend(u16::try_from(payload.len() + 2).expect("a segment").to_be_bytes());
    out.extend(payload);
    out.extend(&jpeg[2..]);
    out
}

/// EXIF which says the image is seen turned a quarter clockwise (orientation 6), with a GPS position nobody wants
/// published.
fn exif_turned() -> Vec<u8> {
    let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08".to_vec();
    exif.extend([0, 2]);
    exif.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
    // GPSInfo, pointing at nothing : enough to be EXIF which goes.
    exif.extend([0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0]);
    exif.extend([0, 0, 0, 0]);
    exif
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

/// The number of components and whether the frame is progressive, from the first SOF of a JPEG.
fn jpeg_frame(bytes: &[u8]) -> (u8, bool) {
    let mut at = 2;
    while at + 4 < bytes.len() {
        let marker = bytes[at + 1];
        let length = usize::from(u16::from_be_bytes([bytes[at + 2], bytes[at + 3]]));
        if matches!(marker, 0xC0..=0xC2) {
            return (bytes[at + 9], marker == 0xC2);
        }
        at += 2 + length;
    }
    panic!("no frame in the JPEG");
}

fn png_form(bytes: &[u8]) -> (png::ColorType, png::BitDepth, bool) {
    let reader = png::Decoder::new(Cursor::new(bytes)).read_info().expect("a PNG");
    let info = reader.info();
    (info.color_type, info.bit_depth, info.trns.is_some())
}

fn rgba_of(bytes: &[u8]) -> RgbaImage {
    decoded(bytes).to_rgba8()
}

#[test]
fn formats_are_read_from_their_first_bytes() {
    let photo = DynamicImage::ImageRgb8(photo(8, 8));
    assert_eq!(Format::of(&jpeg_of(&photo, 90)), Format::Jpeg);
    assert_eq!(Format::of(&file_of(&photo, ImageFormat::Png)), Format::Png);
    assert_eq!(Format::of(&file_of(&photo, ImageFormat::Gif)), Format::Gif);
    assert_eq!(Format::of(&file_of(&photo, ImageFormat::Bmp)), Format::Bmp);
    assert_eq!(Format::of(&file_of(&photo, ImageFormat::WebP)), Format::Webp);
    assert_eq!(Format::of(b"II*\0\x08\0\0\0"), Format::Tiff);
    assert_eq!(Format::of(b"\0\0\0\x1cftypavif\0\0\0\0"), Format::Avif);
    assert_eq!(Format::of(b"\xef\xbb\xbf<?xml version=\"1.0\"?>\n<!-- a logo -->\n<svg xmlns=\"x\"/>"), Format::Svg);
    assert_eq!(Format::of(b"<html><body>no image</body></html>"), Format::Unknown);
    assert_eq!(Format::of(b""), Format::Unknown);
    assert_eq!(Format::of_extension("public/img/Hero.JPG"), Format::Jpeg);
    assert_eq!(Format::of_extension("a.jpeg"), Format::Jpeg);
    assert_eq!(Format::of_extension("public/logo.webp"), Format::Webp);
    assert_eq!(Format::of_extension("README"), Format::Unknown);
    assert_eq!(Format::of_extension(".png"), Format::Png);
    for format in [Format::Jpeg, Format::Png, Format::Webp] {
        assert!(format.is_read() && format.is_written(), "{format:?}");
        assert!(format.mime().starts_with("image/"));
        assert_eq!(Format::of_extension(&format!("x.{}", format.extension())), format);
    }
    assert!(Format::Gif.is_read() && !Format::Gif.is_written());
    assert!(!Format::Svg.is_read() && !Format::Avif.is_read() && !Format::Tiff.is_read());
}

#[test]
fn a_box_is_fit_without_growing_and_without_bending() {
    assert_eq!(fit(4032, 3024, Some(1920), Some(1920)), (1920, 1440));
    assert_eq!(fit(3024, 4032, Some(1920), Some(1920)), (1440, 1920));
    assert_eq!(fit(4000, 1000, Some(1920), None), (1920, 480));
    assert_eq!(fit(1000, 4000, None, Some(800)), (200, 800));
    assert_eq!(fit(800, 600, Some(1920), Some(1920)), (800, 600), "never larger");
    assert_eq!(fit(800, 600, None, None), (800, 600));
    assert_eq!(fit(800, 600, Some(0), Some(0)), (800, 600), "0 is no limit");
    assert_eq!(fit(10_000, 3, Some(100), None), (100, 1), "never 0 high");
    assert_eq!(fit(1921, 1080, Some(1920), Some(1080)), (1920, 1079));
}

#[test]
fn a_photo_is_made_smaller_by_mozjpeg_and_stays_a_photo() {
    let original = jpeg_of(&DynamicImage::ImageRgb8(photo(800, 600)), 97);
    let made = compress(&original, &Options::default()).expect("compressed");
    assert_eq!(made.format, Format::Jpeg);
    assert_eq!((made.width, made.height), (800, 600));
    assert!(made.bytes.len() < original.len() * 3 / 4, "{} of {}", made.bytes.len(), original.len());
    assert!(!made.lossless && !made.resized && !made.turned);
    assert_eq!(made.before, info(&original).expect("info"));
    assert_eq!(jpeg_frame(&made.bytes), (3, true), "colour, progressive");
    let baseline = compress(&original, &Options { progressive: false, ..Options::default() }).expect("baseline");
    assert_eq!(jpeg_frame(&baseline.bytes), (3, false));
    // The pixels are still the photo.
    let (before, after) = (decoded(&original).to_rgb8(), decoded(&made.bytes).to_rgb8());
    let error: u64 = before.as_raw().iter().zip(after.as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    assert!(error / (before.as_raw().len() as u64) < 8, "an average error of {}", error / before.as_raw().len() as u64);
    // The quality is what the size is traded for.
    let low = compress(&original, &Options { quality: 40, ..Options::default() }).expect("low");
    let high = compress(&original, &Options { quality: 92, ..Options::default() }).expect("high");
    assert!(low.bytes.len() < made.bytes.len() && made.bytes.len() < high.bytes.len());
    // So is the colour : 4:4:4 keeps all of it, and is larger.
    let full = compress(&original, &Options { chroma: Chroma::Full, ..Options::default() }).expect("4:4:4");
    assert!(full.bytes.len() > made.bytes.len());
}

#[test]
fn a_large_image_fits_the_box_and_a_small_one_is_left_its_size() {
    let original = file_of(&DynamicImage::ImageRgb8(photo(3000, 2000)), ImageFormat::Png);
    let options = Options { max_width: Some(1920), max_height: Some(1920), target: Target::Jpeg, ..Options::default() };
    let made = compress(&original, &options).expect("compressed");
    assert_eq!((made.width, made.height), (1920, 1280));
    assert!(made.resized);
    assert_eq!(decoded(&made.bytes).width(), 1920);
    let tall = compress(&original, &Options { max_height: Some(500), target: Target::Jpeg, ..Options::default() })
        .expect("by its height");
    assert_eq!((tall.width, tall.height), (750, 500));
    let small = jpeg_of(&DynamicImage::ImageRgb8(photo(300, 200)), 95);
    let kept = compress(&small, &options).expect("small");
    assert_eq!((kept.width, kept.height), (300, 200));
    assert!(!kept.resized);
}

#[test]
fn the_exif_orientation_is_applied_to_the_pixels_and_the_exif_is_gone() {
    let jpeg = jpeg_of(&DynamicImage::ImageRgb8(photo(200, 100)), 95);
    let turned = with_segment(&jpeg, 0xE1, &exif_turned());
    let before = info(&turned).expect("info");
    assert_eq!((before.width, before.height), (200, 100), "as it is stored");
    let made = compress(&turned, &Options::default()).expect("compressed");
    assert_eq!((made.width, made.height), (100, 200), "as it is seen");
    assert!(made.turned && made.metadata_removed);
    assert!(!contains(&made.bytes, b"Exif\0\0"), "no EXIF, no GPS position");
    let plain = compress(&jpeg, &Options::default()).expect("compressed");
    assert!(!plain.turned && !plain.metadata_removed);
    // The orientation goes into the pixels whatever the result is written as.
    let webp = compress(&turned, &Options { target: Target::Webp, ..Options::default() }).expect("webp");
    assert_eq!((webp.width, webp.height), (100, 200));
}

#[test]
fn a_colour_profile_is_kept_unless_it_is_asked_away() {
    let mut profile = vec![0_u8; 132];
    profile[..4].copy_from_slice(&132_u32.to_be_bytes());
    profile[16..20].copy_from_slice(b"RGB ");
    profile[36..40].copy_from_slice(b"acsp");
    let mut segment = b"ICC_PROFILE\0\x01\x01".to_vec();
    segment.extend(&profile);
    let jpeg = with_segment(&jpeg_of(&DynamicImage::ImageRgb8(photo(64, 64)), 95), 0xE2, &segment);
    let kept = compress(&jpeg, &Options::default()).expect("kept");
    assert!(contains(&kept.bytes, b"ICC_PROFILE\0") && contains(&kept.bytes, &profile[16..40]));
    let gone = compress(&jpeg, &Options { keep_icc: false, ..Options::default() }).expect("gone");
    assert!(!contains(&gone.bytes, b"ICC_PROFILE"));
    // A profile of colours does not go into a grey JPEG.
    let grey = with_segment(
        &jpeg_of(&DynamicImage::ImageLuma8(GrayImage::from_pixel(64, 64, Luma([90]))), 95),
        0xE2,
        &segment,
    );
    assert!(!contains(&compress(&grey, &Options::default()).expect("grey").bytes, b"ICC_PROFILE"));
}

#[test]
fn greys_are_written_as_one_component() {
    let grey = GrayImage::from_fn(300, 200, |x, y| Luma([((x * 3 + y) % 256) as u8]));
    let original = jpeg_of(&DynamicImage::ImageLuma8(grey), 95);
    let made = compress(&original, &Options::default()).expect("compressed");
    assert_eq!(jpeg_frame(&made.bytes).0, 1);
    // A colour image whose pixels are all grey is one component too.
    let rgb = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 64, |x, _| Rgb([x as u8 * 3; 3])));
    let made = compress(&file_of(&rgb, ImageFormat::Png), &Options { target: Target::Jpeg, ..Options::default() })
        .expect("grey");
    assert_eq!(jpeg_frame(&made.bytes).0, 1);
}

#[test]
fn a_png_loses_nothing_and_takes_the_smallest_form() {
    // A photo saved with an alpha channel nobody needs : RGB.
    let photo_rgba = DynamicImage::ImageRgba8(DynamicImage::ImageRgb8(photo(240, 160)).to_rgba8());
    let original = file_of(&photo_rgba, ImageFormat::Png);
    let made = compress(&original, &Options::default()).expect("photo");
    assert_eq!(png_form(&made.bytes).0, png::ColorType::Rgb);
    assert!(made.lossless && made.bytes.len() < original.len());
    assert_eq!(rgba_of(&made.bytes), photo_rgba.to_rgba8(), "every pixel as it was");

    // Four flat colours : a palette of two bits a pixel.
    let flat = DynamicImage::ImageRgba8(graphic(320, 240));
    let original = file_of(&flat, ImageFormat::Png);
    let made = compress(&original, &Options::default()).expect("graphic");
    assert_eq!(png_form(&made.bytes), (png::ColorType::Indexed, png::BitDepth::Two, false));
    assert_eq!(rgba_of(&made.bytes), flat.to_rgba8());
    assert!(made.bytes.len() < original.len());

    // Greys : grey samples.
    let grey = DynamicImage::ImageRgb8(RgbImage::from_fn(200, 100, |x, y| Rgb([((x + y) % 256) as u8; 3])));
    let made = compress(&file_of(&grey, ImageFormat::Png), &Options::default()).expect("grey");
    assert_eq!(png_form(&made.bytes).0, png::ColorType::Grayscale);
    assert_eq!(rgba_of(&made.bytes), grey.to_rgba8());

    // A logo with a soft edge : a palette with the alphas of its transparent entries.
    let logo = DynamicImage::ImageRgba8(logo(96));
    let made = compress(&file_of(&logo, ImageFormat::Png), &Options::default()).expect("logo");
    let (color, _, trns) = png_form(&made.bytes);
    assert_eq!((color, trns), (png::ColorType::Indexed, true));
    assert_eq!(rgba_of(&made.bytes), logo.to_rgba8());
}

#[test]
fn colours_are_reduced_to_a_palette_only_when_asked() {
    let original = file_of(&DynamicImage::ImageRgb8(photo(320, 240)), ImageFormat::Png);
    let lossless = compress(&original, &Options::default()).expect("lossless");
    let reduced = compress(&original, &Options { reduce_colors: true, ..Options::default() }).expect("reduced");
    assert_eq!(png_form(&reduced.bytes).0, png::ColorType::Indexed);
    assert!(!reduced.lossless && lossless.lossless);
    assert!(reduced.bytes.len() < lossless.bytes.len() * 2 / 3, "{} of {}", reduced.bytes.len(), lossless.bytes.len());
    let (before, after) = (decoded(&original).to_rgb8(), decoded(&reduced.bytes).to_rgb8());
    let error: u64 = before.as_raw().iter().zip(after.as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
    assert!(error / (before.as_raw().len() as u64) < 10, "close to the photo");
}

#[test]
fn webp_is_lossy_for_photos_and_lossless_for_graphics() {
    let photo_jpeg = jpeg_of(&DynamicImage::ImageRgb8(photo(400, 300)), 95);
    let options = Options { target: Target::Webp, ..Options::default() };
    let made = compress(&photo_jpeg, &options).expect("photo");
    assert_eq!(made.format, Format::Webp);
    assert!(!made.lossless && made.bytes.len() < photo_jpeg.len());
    assert_eq!(decoded(&made.bytes).width(), 400);
    assert!(!format::is_lossless(&made.bytes, Format::Webp));

    // A graphic which came without loss stays without loss, smaller than its PNG.
    let flat = DynamicImage::ImageRgba8(graphic(320, 240));
    let png_file = file_of(&flat, ImageFormat::Png);
    let made = compress(&png_file, &options).expect("graphic");
    assert!(made.lossless && format::is_lossless(&made.bytes, Format::Webp));
    assert_eq!(rgba_of(&made.bytes), flat.to_rgba8());
    assert!(made.bytes.len() < png_file.len());

    // As asked, whatever it came as.
    let lossless = compress(&photo_jpeg, &Options { webp: WebpMode::Lossless, ..options }).expect("lossless");
    assert!(lossless.lossless && lossless.bytes.len() > made.bytes.len());
    let lossy = compress(&png_file, &Options { webp: WebpMode::Lossy, ..options }).expect("lossy");
    assert!(!lossy.lossless);

    // Transparency stays.
    let logo = DynamicImage::ImageRgba8(logo(96));
    let made = compress(&file_of(&logo, ImageFormat::Png), &options).expect("logo");
    let back = rgba_of(&made.bytes);
    assert_eq!(back.get_pixel(0, 0)[3], 0);
    assert_eq!(back.get_pixel(48, 48)[3], 255);
    // The work libwebp puts in.
    let fast = compress(&photo_jpeg, &Options { effort: 0, ..options }).expect("fast");
    assert_eq!(fast.format, Format::Webp);
}

#[test]
fn transparency_goes_onto_the_background_of_a_jpeg() {
    let logo = DynamicImage::ImageRgba8(logo(64));
    let options = Options { target: Target::Jpeg, background: [255, 0, 0], ..Options::default() };
    let made = compress(&file_of(&logo, ImageFormat::Png), &options).expect("jpeg");
    let back = decoded(&made.bytes).to_rgb8();
    let corner = back.get_pixel(1, 1);
    assert!(corner[0] > 230 && corner[1] < 30 && corner[2] < 30, "{corner:?}");
    let centre = back.get_pixel(32, 32);
    assert!(centre[2] > 170 && centre[0] < 60, "{centre:?}");
}

#[test]
fn a_transparent_image_is_resized_without_a_dark_fringe() {
    // White on a transparent ground left black : made smaller, the edge stays white, only less opaque.
    let image =
        RgbaImage::from_fn(200, 200, |x, _| if x < 100 { Rgba([0, 0, 0, 0]) } else { Rgba([255, 255, 255, 255]) });
    let options = Options { max_width: Some(37), target: Target::Png, ..Options::default() };
    let made = compress(&file_of(&DynamicImage::ImageRgba8(image), ImageFormat::Png), &options).expect("png");
    let back = rgba_of(&made.bytes);
    assert_eq!(back.width(), 37);
    for pixel in back.pixels().filter(|pixel| pixel[3] > 8) {
        assert!(pixel[0] > 240 && pixel[1] > 240 && pixel[2] > 240, "{pixel:?}");
    }
}

#[test]
fn animations_are_refused_rather_than_flattened() {
    let mut gif = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut gif);
        let frames = [graphic(40, 30), logo(40).sub_image_owned(40, 30)]
            .map(|frame| Frame::from_parts(frame, 0, 0, Delay::from_numer_denom_ms(100, 1)));
        encoder.encode_frames(frames).expect("frames");
    }
    assert!(info(&gif).expect("info").animated);
    assert_eq!(compress(&gif, &Options { target: Target::Webp, ..Options::default() }), Err(Error::Animated));

    // One frame : read, and written as another format.
    let still = file_of(&DynamicImage::ImageRgba8(graphic(40, 30)), ImageFormat::Gif);
    assert!(!info(&still).expect("info").animated);
    assert_eq!(compress(&still, &Options::default()), Err(Error::NotWritten(Format::Gif)));
    let png_file = compress(&still, &Options { target: Target::Png, ..Options::default() }).expect("png");
    assert_eq!(png_file.format, Format::Png);

    // An APNG says so before its data.
    let png_file = file_of(&DynamicImage::ImageRgba8(graphic(40, 30)), ImageFormat::Png);
    let mut actl = b"acTL".to_vec();
    actl.extend(2_u32.to_be_bytes());
    actl.extend(0_u32.to_be_bytes());
    let mut apng = png_file[..33].to_vec();
    apng.extend(8_u32.to_be_bytes());
    apng.extend(&actl);
    apng.extend([0, 0, 0, 0]);
    apng.extend(&png_file[33..]);
    assert_eq!(compress(&apng, &Options::default()), Err(Error::Animated));

    // A WebP whose extended header says it moves.
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    webp.extend([0x02, 0, 0, 0, 9, 0, 0, 9, 0, 0]);
    assert_eq!(compress(&webp, &Options::default()), Err(Error::Animated));
}

#[test]
fn what_is_not_read_here_is_refused() {
    assert_eq!(
        compress(b"<svg xmlns='http://www.w3.org/2000/svg'/>", &Options::default()),
        Err(Error::Unsupported(Format::Svg))
    );
    assert_eq!(compress(b"just text", &Options::default()), Err(Error::Unsupported(Format::Unknown)));
    let bmp = file_of(&DynamicImage::ImageRgb8(photo(30, 20)), ImageFormat::Bmp);
    assert_eq!(compress(&bmp, &Options::default()), Err(Error::NotWritten(Format::Bmp)));
    let made = compress(&bmp, &Options { target: Target::Webp, ..Options::default() }).expect("BMP as WebP");
    assert!(made.bytes.len() < bmp.len());
    assert!(Error::Unsupported(Format::Svg).to_string().contains("SVG"));
    assert!(Error::NotWritten(Format::Gif).to_string().contains("WebP"));
}

#[test]
fn broken_files_and_huge_headers_are_errors_not_panics() {
    let jpeg = jpeg_of(&DynamicImage::ImageRgb8(photo(64, 64)), 90);
    // A JPEG cut short is read as browsers read it (the rest grey) : what matters is that nothing panics.
    if let Ok(made) = compress(&jpeg[..jpeg.len() / 3], &Options::default()) {
        assert_eq!((made.width, made.height), (64, 64));
    }
    let mut junk = jpeg[..20].to_vec();
    junk.extend([0x5A; 64]);
    assert!(matches!(compress(&junk, &Options::default()), Err(Error::Decode(_))));
    let png_file = file_of(&DynamicImage::ImageRgb8(photo(64, 64)), ImageFormat::Png);
    assert!(matches!(compress(&png_file[..60], &Options::default()), Err(Error::Decode(_))));
    // A header of 20 000 × 20 000 pixels : refused before a pixel is made.
    let mut huge = png_file[..33].to_vec();
    huge[16..20].copy_from_slice(&20_000_u32.to_be_bytes());
    huge[20..24].copy_from_slice(&20_000_u32.to_be_bytes());
    let crc = crc32(&huge[12..29]);
    huge[29..33].copy_from_slice(&crc.to_be_bytes());
    match compress(&huge, &Options::default()) {
        Err(Error::Decode(said)) => assert!(said.contains("16383"), "{said}"),
        other => panic!("{other:?}"),
    }
    assert!(info(&huge).is_err());
}

#[test]
fn info_reads_the_header() {
    let logo_png = file_of(&DynamicImage::ImageRgba8(logo(50)), ImageFormat::Png);
    let read = info(&logo_png).expect("info");
    assert_eq!(
        read,
        Info { format: Format::Png, width: 50, height: 50, has_alpha: true, animated: false, lossless: true }
    );
    let photo_jpeg = jpeg_of(&DynamicImage::ImageRgb8(photo(30, 20)), 80);
    let read = info(&photo_jpeg).expect("info");
    assert_eq!(
        (read.format, read.width, read.height, read.has_alpha, read.lossless),
        (Format::Jpeg, 30, 20, false, false)
    );
    assert_eq!(info(b"nothing"), Err(Error::Unsupported(Format::Unknown)));
}

/// The CRC of a chunk of PNG (its type and its data).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

trait SubImage {
    fn sub_image_owned(&self, width: u32, height: u32) -> RgbaImage;
}

impl SubImage for RgbaImage {
    fn sub_image_owned(&self, width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, y| *self.get_pixel(x.min(self.width() - 1), y.min(self.height() - 1)))
    }
}

#[test]
fn the_resize_modes_of_supabase_cut_as_they_say() {
    let cut = |width, height, max_width, max_height, resize| {
        super::cut(width, height, &Options { max_width, max_height, resize, ..Options::default() })
    };
    // contain : inside the box, the proportions kept.
    let contain = cut(1000, 500, Some(200), Some(200), Resize::Fit);
    assert_eq!((contain.scaled, contain.kept, contain.at), ((200, 100), (200, 100), (0, 0)));
    // cover : fills the box, the middle kept.
    let cover = cut(1000, 500, Some(200), Some(200), Resize::Cover);
    assert_eq!((cover.scaled, cover.kept, cover.at), ((400, 200), (200, 200), (100, 0)));
    let tall = cut(300, 900, Some(100), Some(200), Resize::Cover);
    assert_eq!((tall.scaled, tall.kept, tall.at), ((100, 300), (100, 200), (0, 50)));
    // fill : the size asked for, the proportions not kept.
    let fill = cut(1000, 500, Some(200), Some(200), Resize::Fill);
    assert_eq!((fill.scaled, fill.kept), ((200, 200), (200, 200)));
    // Never larger than the image : a small one fills what it can.
    let small = cut(100, 50, Some(400), Some(400), Resize::Cover);
    assert_eq!((small.scaled, small.kept), ((100, 50), (100, 50)));
    // One side : the other follows the proportions, whatever the mode.
    for resize in [Resize::Fit, Resize::Cover, Resize::Fill] {
        assert_eq!(cut(1000, 500, Some(100), None, resize).kept, (100, 50), "{resize:?}");
        assert_eq!(cut(1000, 500, None, Some(100), resize).kept, (200, 100), "{resize:?}");
        assert_eq!(cut(1000, 500, None, None, resize).kept, (1000, 500), "{resize:?}");
    }
}

/// The sizes imgproxy makes of an image of 64 × 48 pixels, asked of Supabase's Storage.
#[test]
fn an_image_for_a_browser_has_the_size_imgproxy_gives_it() {
    use Resize::{Cover, Fill, Fit};
    for (box_of, resize, made) in [
        ((32, 0), Cover, (32, 24)),
        ((0, 24), Fill, (32, 24)),
        ((32, 32), Cover, (32, 32)),
        ((32, 32), Fit, (32, 24)),
        ((32, 32), Fill, (32, 32)),
        ((200, 0), Fit, (64, 48)),
        ((200, 100), Cover, (64, 48)),
        // The proportions which were asked for, as large as the image allows.
        ((200, 100), Fill, (64, 32)),
        ((1, 0), Fit, (1, 1)),
        ((20, 48), Cover, (20, 48)),
        ((20, 48), Fit, (20, 15)),
        ((2000, 4), Cover, (64, 4)),
        ((2000, 4), Fill, (64, 1)),
        ((2000, 10), Fit, (13, 10)),
        ((33, 17), Cover, (33, 17)),
        ((33, 17), Fit, (23, 17)),
        ((0, 0), Cover, (64, 48)),
    ] {
        let options = Options {
            max_width: Some(box_of.0),
            max_height: Some(box_of.1),
            resize,
            for_browsers: true,
            ..Options::default()
        };
        assert_eq!(cut(64, 48, &options).kept, made, "{box_of:?} {resize:?}");
    }
}

#[test]
fn an_image_is_cut_where_it_is_said() {
    let at = |gravity, offset| {
        let (wide, high) = (Some(50), Some(100));
        let options =
            Options { max_width: wide, max_height: high, resize: Resize::Cover, gravity, offset, ..Options::default() };
        let across = cut(200, 100, &options);
        let down = cut(100, 200, &Options { max_width: high, max_height: wide, ..options });
        assert_eq!((across.kept, down.kept), ((50, 100), (100, 50)));
        assert_eq!((across.at.1, down.at.0), (0, 0));
        (across.at.0, down.at.1)
    };
    for (gravity, offset, place) in [
        (Gravity::Center, (0.0, 0.0), (76, 76)),
        (Gravity::Center, (-10.0, 10.0), (66, 86)),
        (Gravity::North, (0.0, 0.0), (76, 0)),
        (Gravity::South, (0.0, 0.0), (76, 150)),
        (Gravity::East, (0.0, 0.0), (150, 76)),
        (Gravity::West, (0.0, 0.0), (0, 76)),
        (Gravity::NorthEast, (0.0, 0.0), (150, 0)),
        (Gravity::SouthWest, (5.0, 7.0), (5, 143)),
        // From the right and from the bottom, to the left and up.
        (Gravity::SouthEast, (8.0, 4.0), (142, 146)),
        // Below 1 : a part of the side.
        (Gravity::NorthWest, (0.5, 0.25), (100, 50)),
        // Never past the image.
        (Gravity::NorthWest, (900.0, -900.0), (150, 0)),
        (Gravity::Point, (0.0, 1.0), (0, 150)),
        (Gravity::Point, (0.5, 0.25), (75, 25)),
    ] {
        assert_eq!(at(gravity, offset), place, "{gravity:?} {offset:?}");
    }
}

/// An animation of three frames of one colour each, red, green and blue, shown for 100, 200 and 700 thousandths of a second.
fn moving() -> Vec<u8> {
    let frames = [([255, 0, 0, 255], 100), ([0, 255, 0, 255], 200), ([0, 0, 255, 255], 700)];
    let frames =
        frames.map(|(color, thousandths)| Ok((RgbaImage::from_pixel(64, 48, image::Rgba(color)), thousandths)));
    animated::to_gif(frames.into_iter(), Some(image::metadata::LoopCount::Infinite)).unwrap()
}

/// The frames of an animation : the colour of each one in its middle, and how long it is shown.
fn seen(bytes: &[u8]) -> Vec<([u8; 3], u32)> {
    use image::AnimationDecoder as _;
    let read = std::io::Cursor::new(bytes);
    let frames = match Format::of(bytes) {
        Format::Gif => image::codecs::gif::GifDecoder::new(read).unwrap().into_frames(),
        _ => image::codecs::webp::WebPDecoder::new(read).unwrap().into_frames(),
    };
    frames
        .map(|frame| {
            let frame = frame.unwrap();
            let (thousandths, of) = frame.delay().numer_denom_ms();
            let image = frame.into_buffer();
            // (A lossy WebP is near the colour, not on it.)
            let [red, green, blue, _] = image.get_pixel(image.width() / 2, image.height() / 2).0;
            ([red, green, blue].map(|part| if part > 127 { 255 } else { 0 }), thousandths / of)
        })
        .collect()
}

#[test]
fn an_animation_stays_one_for_a_browser() {
    let gif = moving();
    assert_eq!(compress(&gif, &Options { target: Target::Webp, ..Options::default() }), Err(Error::Animated));
    assert_eq!(compress(&gif, &Options::default()), Err(Error::NotWritten(Format::Gif)));
    let shown = [([255, 0, 0], 100), ([0, 255, 0], 200), ([0, 0, 255], 700)];
    assert_eq!(seen(&gif), shown);
    let options = Options {
        max_width: Some(20),
        max_height: Some(20),
        resize: Resize::Cover,
        for_browsers: true,
        ..Options::default()
    };
    let made = compress(&gif, &options).unwrap();
    assert_eq!((made.format, made.width, made.height, made.before.animated), (Format::Gif, 20, 20, true));
    let facts = info(&made.bytes).unwrap();
    assert_eq!((facts.width, facts.height, facts.animated), (20, 20, true));
    assert_eq!(seen(&made.bytes), shown);
    let webp = compress(&gif, &Options { target: Target::Webp, ..options }).unwrap();
    let facts = info(&webp.bytes).unwrap();
    assert_eq!((facts.format, facts.width, facts.height, facts.animated), (Format::Webp, 20, 20, true));
    assert_eq!(seen(&webp.bytes), shown);
    // A WebP which moves, for a browser which does not take one.
    let back = compress(&webp.bytes, &options).unwrap();
    assert_eq!(back.format, Format::Gif);
    assert_eq!(seen(&back.bytes), shown);
    // The first frame of it where the format asked for does not move.
    let still = compress(&gif, &Options { target: Target::Png, ..options }).unwrap();
    assert_eq!((still.format, info(&still.bytes).unwrap().animated), (Format::Png, false));
}

#[test]
fn an_image_for_a_browser_is_written_in_a_format_browsers_know() {
    let options = Options { for_browsers: true, ..Options::default() };
    let photo = DynamicImage::ImageRgb8(photo(40, 30));
    let write = |image: &DynamicImage, format| {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    };
    let clear = DynamicImage::ImageRgba8(photo.to_rgba8());
    for (image, format, made) in [
        (&photo, image::ImageFormat::Jpeg, Format::Jpeg),
        (&photo, image::ImageFormat::Png, Format::Png),
        (&photo, image::ImageFormat::Gif, Format::Gif),
        (&photo, image::ImageFormat::Bmp, Format::Jpeg),
        (&photo, image::ImageFormat::WebP, Format::Jpeg),
        (&clear, image::ImageFormat::WebP, Format::Png),
    ] {
        let compressed = compress(&write(image, format), &options).unwrap();
        assert_eq!((compressed.format, compressed.width, compressed.height), (made, 40, 30), "{format:?}");
        assert_eq!(Format::of(&compressed.bytes), made, "{format:?}");
    }
}

#[test]
fn an_image_is_cut_to_the_box_of_cover() {
    let image = DynamicImage::ImageRgb8(photo(400, 200));
    let jpeg = jpeg_of(&image, 90);
    let options = Options {
        max_width: Some(100),
        max_height: Some(100),
        resize: Resize::Cover,
        target: Target::Png,
        ..Options::default()
    };
    let made = compress(&jpeg, &options).expect("made");
    assert_eq!((made.width, made.height), (100, 100));
    assert!(made.resized);
    let fill = Options { resize: Resize::Fill, ..options };
    let made = compress(&jpeg, &fill).expect("made");
    assert_eq!((made.width, made.height), (100, 100));
    let contain = Options { resize: Resize::Fit, ..options };
    let made = compress(&jpeg, &contain).expect("made");
    assert_eq!((made.width, made.height), (100, 50));
    // The options travel as JSON : without `resize`, the box is the one it always was.
    let old: Options =
        serde_json::from_str(&serde_json::to_string(&Options::default()).unwrap().replace(",\"resize\":\"Fit\"", ""))
            .unwrap();
    assert_eq!(old.resize, Resize::Fit);
    let older = r#"{"max_width":5,"max_height":null,"quality":80,"target":"Keep","webp":"Auto","effort":4,"progressive":true,"chroma":"Quarter","keep_icc":true,"reduce_colors":false,"background":[255,255,255]}"#;
    assert_eq!(serde_json::from_str::<Options>(older).unwrap(), Options { max_width: Some(5), ..Options::default() });
}
