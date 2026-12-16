//! The captcha of the sign in page (`CommonApiController.captcha`) : six characters drawn with noise, the text
//! kept in the Redis of the installation for three minutes under a key the page sends back with the answer.
//!
//! The Node.js backend draws it with `svg-captcha`; here the `captcha` crate draws it as a picture. The page puts
//! what it gets into the page as SVG markup and shapes it (`$('#idSvg').html(data)`, then the height of the
//! `svg` element), and turns its colours round for the dark theme : the picture is therefore wrapped in an `svg`
//! element, its paper is see-through and only its ink is drawn.

use captcha::Captcha;
use captcha::filters::{Dots, Noise, Wave};

/// The characters a captcha is made of : no `i`, `l`, `1`, `0` or `O`, which are read as one another (the
/// Node.js backend draws again when the text holds an `i` or an `l`).
const CHARACTERS: &str = "23456789ABCDEFGHJKMNPQRSTUVWXYZabcdefghkmnpqrstuvwxyz";
/// The number of characters (`size: 6`).
const LENGTH: u32 = 6;
/// The size of the picture, in pixels.
const WIDTH: u32 = 240;
const HEIGHT: u32 = 90;
/// The colour of the ink (`#1e293b`) : dark on the light theme, light once the page turns it round.
const INK: [u8; 3] = [0x1e, 0x29, 0x3b];

/// The variable of the environment (`.env` or the process) which asks a debug build for the captcha.
pub(crate) const ASKED_ENV: &str = "AM_CAPTCHA";

/// Whether the sign in of this server asks for a captcha. A release build always does. A debug build (cargo profile
/// `dev`, the server of local development) does not, unless `AM_CAPTCHA` is `true` : the tests of the captcha set it.
pub(crate) fn asked(app: &crate::app::App) -> bool {
    asked_when(app.settings.env.get(ASKED_ENV).map(String::as_str))
}

/// [`asked`], `value` being the value of `AM_CAPTCHA`.
fn asked_when(value: Option<&str>) -> bool {
    !cfg!(debug_assertions)
        || value.is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
}

/// A captcha : its text, and the markup the page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Drawn {
    /// What the person has to type, in any case.
    pub(crate) text: String,
    /// An `svg` element holding the picture.
    pub(crate) svg: String,
}

/// Draws a new captcha. `None` when the picture could not be made.
pub(crate) fn draw() -> Option<Drawn> {
    let characters: Vec<char> = CHARACTERS.chars().collect();
    let mut drawing = Captcha::new();
    drawing
        .set_chars(&characters)
        .add_chars(LENGTH)
        .apply_filter(Noise::new(0.12))
        .apply_filter(Wave::new(2.0, 8.0).horizontal())
        .apply_filter(Wave::new(2.0, 8.0).vertical())
        .view(WIDTH, HEIGHT)
        .apply_filter(Dots::new(8));
    let text = drawing.chars_as_string();
    if text.chars().count() != LENGTH as usize {
        return None;
    }
    let picture = only_ink(&drawing.as_png()?)?;
    let encoded = am_value::base64::encode(&picture);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><image width="{WIDTH}" height="{HEIGHT}" href="data:image/png;base64,{encoded}"/></svg>"#
    );
    Some(Drawn { text, svg })
}

/// The picture with see-through paper : every pixel is the ink, as opaque as the pixel was dark.
fn only_ink(png_bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).ok()?;
    let channels = info.color_type.samples();
    let mut inked = Vec::with_capacity(pixels.len() / channels.max(1) * 4);
    for pixel in pixels.get(..info.buffer_size())?.chunks(channels) {
        let light = match pixel {
            [red, green, blue, ..] => (u32::from(*red) * 299 + u32::from(*green) * 587 + u32::from(*blue) * 114) / 1000,
            [grey, ..] => u32::from(*grey),
            [] => 255,
        };
        let opacity = u8::try_from(255_u32.saturating_sub(light)).unwrap_or(0);
        inked.extend_from_slice(&[INK[0], INK[1], INK[2], opacity]);
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, info.width, info.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Best);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&inked).ok()?;
    }
    Some(out)
}

/// The key the text of a captcha is kept under, from the key the page gets (`getRedisKeyForCaptcha`).
pub(crate) fn key_of(captcha_key: &str) -> String {
    format!("{}:captcha:{captcha_key}", crate::kv::TEMP_INTERNAL)
}

/// Whether a text can be the key of a captcha : what this backend and the Node.js backend make (the digits of
/// `Math.random()`, which writes a very small number with `e-7` at its end), and nothing long. What a sign in names
/// goes into a key of Redis : it is asked for only when it can be one.
pub(crate) fn is_key(captcha_key: &str) -> bool {
    (1..=64).contains(&captcha_key.len())
        && captcha_key.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'))
}

/// A key for a new captcha : digits, as `Math.random().toString().substring(2)` gives them.
pub(crate) fn new_key() -> String {
    let mut chance = [0_u8; 16];
    if getrandom::fill(&mut chance).is_err() {
        chance.copy_from_slice(&uuid::Uuid::new_v4().into_bytes());
    }
    chance.iter().map(|byte| char::from(b'0' + byte % 10)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_captcha_is_six_readable_characters_in_an_svg_element() {
        let drawn = draw().expect("a captcha");
        assert_eq!(drawn.text.chars().count(), 6);
        assert!(drawn.text.chars().all(|character| CHARACTERS.contains(character)), "{}", drawn.text);
        assert!(drawn.svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(drawn.svg.contains("data:image/png;base64,"));
        assert!(drawn.svg.ends_with("</svg>"));
        assert_ne!(draw().expect("another captcha").svg, drawn.svg);
    }

    #[test]
    fn the_paper_of_the_picture_is_see_through() {
        let drawn = draw().expect("a captcha");
        let encoded = drawn.svg.split("base64,").nth(1).and_then(|rest| rest.split('"').next()).expect("the picture");
        let bytes = am_value::base64::decode_like_node(encoded);
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info().expect("a png");
        let mut pixels = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut pixels).expect("a frame");
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!((info.width, info.height), (WIDTH, HEIGHT));
        let clear = pixels.chunks(4).filter(|pixel| pixel[3] == 0).count();
        let inked = pixels.chunks(4).filter(|pixel| pixel[3] > 128).count();
        assert!(clear > inked, "mostly paper : {clear} clear, {inked} inked");
        assert!(inked > 100, "some ink : {inked}");
    }

    #[test]
    fn a_release_build_always_asks_for_the_captcha_and_a_debug_build_only_when_told() {
        for value in [Some("true"), Some(" YES "), Some("1")] {
            assert!(asked_when(value), "{value:?}");
        }
        for value in [None, Some(""), Some("false"), Some("0"), Some("no")] {
            assert_eq!(asked_when(value), !cfg!(debug_assertions), "{value:?}");
        }
    }

    #[test]
    fn keys_are_digits_and_kept_where_the_node_backend_keeps_them() {
        let key = new_key();
        assert_eq!(key.len(), 16);
        assert!(key.bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(key_of("123"), "AM:temp:internal:captcha:123");
        assert!(is_key(&key));
    }

    #[test]
    fn what_can_be_no_key_of_a_captcha_is_never_asked_of_redis() {
        for key in ["8195203155406539", "2e-7", "0", &"7".repeat(64)] {
            assert!(is_key(key), "{key}");
        }
        for key in
            ["", " ", "12 34", "12:34", "*", "captcha:1", "1\n2", "1\u{0}", "é", &"7".repeat(65), &"7".repeat(1 << 20)]
        {
            assert!(!is_key(key), "{}", key.len());
        }
    }
}
