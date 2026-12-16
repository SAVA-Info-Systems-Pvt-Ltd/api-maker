//! What a file is, from its first bytes, and what its chunks say before any pixel is decoded : whether it moves,
//! whether it was stored without loss.

/// The format of an image file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Format {
    /// JPEG (`FF D8 FF`).
    Jpeg,
    /// PNG, and APNG.
    Png,
    /// WebP, lossy, lossless or animated.
    Webp,
    /// GIF.
    Gif,
    /// BMP.
    Bmp,
    /// TIFF : not read here.
    Tiff,
    /// AVIF : not read here.
    Avif,
    /// ICO : not read here.
    Ico,
    /// SVG : no pixels to make smaller.
    Svg,
    /// Anything else.
    Unknown,
}

impl Format {
    /// The format of a file, from its first bytes (never from its name).
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            return Self::Jpeg;
        }
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Self::Png;
        }
        if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
            return Self::Webp;
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Self::Gif;
        }
        if bytes.starts_with(b"BM") && bytes.len() >= 26 {
            return Self::Bmp;
        }
        if bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*") {
            return Self::Tiff;
        }
        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis") {
            return Self::Avif;
        }
        if bytes.starts_with(&[0, 0, 1, 0]) && bytes.len() >= 6 {
            return Self::Ico;
        }
        if is_svg(bytes) {
            return Self::Svg;
        }
        Self::Unknown
    }

    /// The format a name of a file says, by its extension (`hero.JPG` is JPEG) : what a list shows before the file
    /// is read.
    #[must_use]
    pub fn of_extension(path: &str) -> Self {
        let name = path.rsplit('/').next().unwrap_or(path);
        let Some((_, extension)) = name.rsplit_once('.') else { return Self::Unknown };
        match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" => Self::Jpeg,
            "png" | "apng" => Self::Png,
            "webp" => Self::Webp,
            "gif" => Self::Gif,
            "bmp" => Self::Bmp,
            "tif" | "tiff" => Self::Tiff,
            "avif" => Self::Avif,
            "ico" => Self::Ico,
            "svg" => Self::Svg,
            _ => Self::Unknown,
        }
    }

    /// Its name, as people write it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Avif => "AVIF",
            Self::Ico => "ICO",
            Self::Svg => "SVG",
            Self::Unknown => "Unknown",
        }
    }

    /// The extension a file of the format gets (without the dot), empty for [`Format::Unknown`].
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Avif => "avif",
            Self::Ico => "ico",
            Self::Svg => "svg",
            Self::Unknown => "",
        }
    }

    /// Its media type.
    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
            Self::Bmp => "image/bmp",
            Self::Tiff => "image/tiff",
            Self::Avif => "image/avif",
            Self::Ico => "image/x-icon",
            Self::Svg => "image/svg+xml",
            Self::Unknown => "application/octet-stream",
        }
    }

    /// Whether its pixels are read here.
    #[must_use]
    pub const fn is_read(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::Webp | Self::Gif | Self::Bmp)
    }

    /// Whether it is written here.
    #[must_use]
    pub const fn is_written(self) -> bool {
        matches!(self, Self::Jpeg | Self::Png | Self::Webp)
    }

    /// The format of `image` for it.
    pub(crate) const fn image_format(self) -> Option<image::ImageFormat> {
        Some(match self {
            Self::Jpeg => image::ImageFormat::Jpeg,
            Self::Png => image::ImageFormat::Png,
            Self::Webp => image::ImageFormat::WebP,
            Self::Gif => image::ImageFormat::Gif,
            Self::Bmp => image::ImageFormat::Bmp,
            _ => return None,
        })
    }
}

/// Whether a text is an SVG : `<svg` near its start, after a declaration, comments or a doctype.
fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let Ok(text) = std::str::from_utf8(head).or_else(|error| std::str::from_utf8(&head[..error.valid_up_to()])) else {
        return false;
    };
    let text = text.trim_start_matches('\u{feff}').trim_start();
    text.starts_with('<') && text.contains("<svg")
}

/// Whether an image has more than one frame.
pub(crate) fn is_animated(bytes: &[u8], format: Format) -> bool {
    match format {
        Format::Gif => gif_frames(bytes) > 1,
        Format::Png => apng_frames(bytes) > 1,
        Format::Webp => webp_chunks(bytes).animated,
        _ => false,
    }
}

/// Whether an image was stored without loss.
pub(crate) fn is_lossless(bytes: &[u8], format: Format) -> bool {
    match format {
        Format::Png | Format::Gif | Format::Bmp | Format::Tiff => true,
        Format::Webp => webp_chunks(bytes).lossless,
        _ => false,
    }
}

/// The frames of a GIF, counted up to 2 : its image descriptors, walked past its extensions and data blocks.
fn gif_frames(bytes: &[u8]) -> usize {
    if bytes.len() < 13 {
        return 0;
    }
    // The table of colours of the screen follows its descriptor when there is one.
    let mut at = 13 + table_size(bytes[10]);
    let mut frames = 0;
    while let Some(&block) = bytes.get(at) {
        match block {
            // An image : its descriptor (10 bytes), its own table, the minimum size of its codes, its data.
            0x2C => {
                frames += 1;
                if frames > 1 {
                    break;
                }
                let Some(&flags) = bytes.get(at + 9) else { break };
                at = skip_sub_blocks(bytes, at + 10 + table_size(flags) + 1);
            }
            // An extension : its label, then its blocks.
            0x21 => at = skip_sub_blocks(bytes, at + 2),
            // The end, or bytes which are no GIF.
            _ => break,
        }
    }
    frames
}

/// The size of the table of colours a descriptor of a GIF announces (none without its flag).
fn table_size(flags: u8) -> usize {
    if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 0x07) + 1) }
}

/// Where the blocks of data of a GIF which start at `at` end : each says its size, the last is empty.
fn skip_sub_blocks(bytes: &[u8], mut at: usize) -> usize {
    while let Some(&size) = bytes.get(at) {
        at += 1;
        if size == 0 {
            break;
        }
        at += usize::from(size);
    }
    at
}

/// The frames an APNG says it has (its `acTL` chunk, before its data) ; 1 for a PNG.
fn apng_frames(bytes: &[u8]) -> u32 {
    let mut at = 8;
    while at + 8 <= bytes.len() {
        let length = u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let kind = &bytes[at + 4..at + 8];
        if kind == b"acTL" {
            return bytes
                .get(at + 8..at + 12)
                .map_or(1, |frames| u32::from_be_bytes([frames[0], frames[1], frames[2], frames[3]]));
        }
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        at = at.saturating_add(12).saturating_add(usize::try_from(length).unwrap_or(usize::MAX));
    }
    1
}

/// What the chunks of a WebP say.
#[derive(Debug, Default, Clone, Copy)]
struct WebpChunks {
    animated: bool,
    lossless: bool,
}

/// Walks the chunks of a WebP : `VP8X` says it moves, `ANIM` too ; `VP8L` is its image without loss, `VP8 ` with.
fn webp_chunks(bytes: &[u8]) -> WebpChunks {
    let mut chunks = WebpChunks::default();
    let mut lossy = false;
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let kind = &bytes[at..at + 4];
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        match kind {
            b"VP8X" => chunks.animated |= bytes.get(at + 8).is_some_and(|flags| flags & 0x02 != 0),
            b"ANIM" | b"ANMF" => chunks.animated = true,
            b"VP8L" => chunks.lossless = true,
            b"VP8 " => lossy = true,
            _ => {}
        }
        // A chunk of an odd size is followed by a byte of padding.
        at = at.saturating_add(8).saturating_add(size).saturating_add(size & 1);
    }
    chunks.lossless &= !lossy;
    chunks
}
