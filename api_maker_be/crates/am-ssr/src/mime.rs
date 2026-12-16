//! What a file of `public/` is, by the end of its name : the `Content-Type` it is sent with, and whether
//! compressing it is worth it.

/// The kind of content of a file, by its extension : `application/octet-stream` for one which says nothing known.
#[must_use]
pub fn of(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "rss" => "application/rss+xml; charset=utf-8",
        "atom" => "application/atom+xml; charset=utf-8",
        "ics" => "text/calendar; charset=utf-8",
        "yaml" | "yml" => "text/yaml; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "eot" => "application/vnd.ms-fontobject",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ogg" | "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// Whether a kind of content gets smaller when compressed : texts, yes ; images, fonts and archives are compressed
/// already.
#[must_use]
pub fn compresses(kind: &str) -> bool {
    kind.starts_with("text/")
        || kind.starts_with("application/json")
        || kind.starts_with("application/manifest+json")
        || kind.starts_with("application/xml")
        || kind.starts_with("application/rss+xml")
        || kind.starts_with("application/atom+xml")
        || kind.starts_with("image/svg+xml")
        || kind == "application/wasm"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_sent_as_what_their_names_say() {
        assert_eq!(of("public/site.css"), "text/css; charset=utf-8");
        assert_eq!(of("app.JS"), "text/javascript; charset=utf-8");
        assert_eq!(of("img/logo.png"), "image/png");
        assert_eq!(of("fonts/x.woff2"), "font/woff2");
        assert_eq!(of("README"), "application/octet-stream");
        assert!(
            compresses(of("a.svg"))
                && compresses(of("a.json"))
                && !compresses(of("a.png"))
                && !compresses(of("a.woff2"))
        );
    }
}
