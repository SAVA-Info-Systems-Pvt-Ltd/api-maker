//! QR codes as SVG (`QrCodeUtils.toSvg`) : the address an authenticator app scans when a second factor is set up.
//!
//! The symbol is the smallest one at error correction level M (L when nothing at M holds the text), drawn as one
//! path of squares on a white square, in the markup of the Node.js backend.

use qrcode::{Color, EcLevel, QrCode};

/// The colour of the dark squares.
const DARK: &str = "#0b1220";
/// The colour of the paper.
const LIGHT: &str = "#ffffff";

/// The SVG of a text : `module` pixels per square, `quiet` squares of paper around the symbol. `None` when the
/// text is too long for a QR code.
pub(crate) fn to_svg(text: &str, module: usize, quiet: usize) -> Option<String> {
    let code = QrCode::with_error_correction_level(text.as_bytes(), EcLevel::M)
        .or_else(|_| QrCode::with_error_correction_level(text.as_bytes(), EcLevel::L))
        .ok()?;
    let size = code.width();
    let colors = code.to_colors();
    let pixels = (size + quiet * 2) * module;
    let mut path = String::with_capacity(colors.len() * 12);
    for (index, color) in colors.iter().enumerate() {
        if *color != Color::Dark {
            continue;
        }
        let (row, column) = (index / size, index % size);
        let x = (column + quiet) * module;
        let y = (row + quiet) * module;
        path.push_str(&format!("M{x} {y}h{module}v{module}h-{module}z"));
    }
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{pixels}" height="{pixels}" viewBox="0 0 {pixels} {pixels}" shape-rendering="crispEdges" role="img" aria-label="QR code"><rect width="{pixels}" height="{pixels}" fill="{LIGHT}"/><path fill="{DARK}" d="{path}"/></svg>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_qr_code_is_one_path_of_squares_on_white() {
        let svg = to_svg("otpauth://totp/API%20Maker:a%40b.c?secret=ABC&issuer=API%20Maker", 5, 3).expect("a code");
        assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" width=""#));
        assert!(svg.contains(r##"<rect width=""##));
        assert!(
            svg.contains(r##"<path fill="#0b1220" d="M15 15h5v5h-5z"##),
            "the finder pattern starts in the quiet zone"
        );
        assert!(svg.ends_with("\"/></svg>"));
    }
}
