//! Numbers the way JavaScript reads and prints them.

/// `Number(text)` : the numeric value of a string (ECMA-262 `StringToNumber`).
///
/// White space around the text is ignored, an empty text is `0`, `0x` / `0o` / `0b` prefixes are understood without
/// a sign, and anything else which is not a decimal literal is `NaN`.
#[must_use]
pub fn string_to_number(text: &str) -> f64 {
    let text = text.trim_matches(is_js_white_space);
    if text.is_empty() {
        return 0.0;
    }
    if let Some(value) = parse_radix_literal(text) {
        return value;
    }
    parse_decimal_literal(text).unwrap_or(f64::NAN)
}

/// `String(value)` : the text of a number (ECMA-262 `Number::toString`), such as `1e+21`, `0.1` or `-0` printed as `0`.
#[must_use]
pub fn number_to_string(value: f64) -> String {
    ryu_js::Buffer::new().format(value).to_owned()
}

/// `value.toFixed(digits)` (ECMA-262 `Number.prototype.toFixed`) : the nearest text with `digits` decimals, the
/// larger one when two are as near, `String(value)` from `1e21` on.
#[must_use]
pub fn to_fixed(value: f64, digits: usize) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.abs() >= 1e21 {
        return number_to_string(value);
    }
    let magnitude = value.abs();
    let mut text = format!("{magnitude:.digits$}");
    // A value exactly halfway is written rounded to even by Rust and up by JavaScript. Its exact digits say so.
    let exact = format!("{magnitude:.1100}");
    if let Some(point) = exact.find('.') {
        let rest = &exact[point + 1 + digits..];
        if rest.starts_with('5') && rest[1..].bytes().all(|digit| digit == b'0') {
            let truncated = &exact[..point + 1 + digits];
            text = round_up_last_digit(truncated.trim_end_matches('.'));
        }
    }
    // `-0.001` is written `-0.00`, `-0` is not below 0.
    if value < 0.0 { format!("-{text}") } else { text }
}

/// `"1.24"` → `"1.25"`, `"9.99"` → `"10.00"`.
fn round_up_last_digit(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let mut index = bytes.len();
    loop {
        if index == 0 {
            bytes.insert(0, b'1');
            break;
        }
        index -= 1;
        match bytes[index] {
            b'.' => {}
            b'9' => bytes[index] = b'0',
            digit => {
                bytes[index] = digit + 1;
                break;
            }
        }
    }
    String::from_utf8(bytes).unwrap_or_default()
}

/// White space and line terminators of ECMA-262, which `Number()` and `String.prototype.trim` strip.
#[must_use]
pub fn is_js_white_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
            | '\u{FEFF}'
    )
}

/// `0x1F`, `0o17`, `0b101` : `None` when the text has no such prefix, `NaN` when the digits after it are not valid.
fn parse_radix_literal(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'0' {
        return None;
    }
    let radix = match bytes[1] {
        b'x' | b'X' => 16,
        b'o' | b'O' => 8,
        b'b' | b'B' => 2,
        _ => return None,
    };
    let digits = &text[2..];
    if digits.is_empty() {
        return Some(f64::NAN);
    }
    // Exact while it fits 128 bits, so the one conversion to a float rounds correctly. Longer literals (more than 32
    // hex digits) continue as floats, where the low digits are far below the precision of the result anyway.
    let mut exact: Option<u128> = Some(0);
    let mut approximate = 0.0_f64;
    for c in digits.chars() {
        let Some(digit) = c.to_digit(radix) else {
            return Some(f64::NAN);
        };
        exact = exact.and_then(|value| value.checked_mul(u128::from(radix))?.checked_add(u128::from(digit)));
        approximate = approximate * f64::from(radix) + f64::from(digit);
    }
    #[expect(clippy::cast_precision_loss, reason = "rounding to the nearest float is the specified result")]
    Some(exact.map_or(approximate, |value| value as f64))
}

/// `StrDecimalLiteral` : an optional sign, then `Infinity` or digits with an optional fraction and exponent.
fn parse_decimal_literal(text: &str) -> Option<f64> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if unsigned == "Infinity" {
        return Some(if text.starts_with('-') { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    if !is_decimal_literal(unsigned) {
        return None;
    }
    // Rust's float grammar is a superset of the JavaScript one checked above, and both round to nearest even.
    text.parse::<f64>().ok()
}

/// `digits [. digits] [e [sign] digits]` or `. digits [e [sign] digits]`, nothing else.
fn is_decimal_literal(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;

    let integer_digits = count_digits(bytes, index);
    index += integer_digits;

    let mut fraction_digits = 0;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        fraction_digits = count_digits(bytes, index);
        index += fraction_digits;
    }
    if integer_digits == 0 && fraction_digits == 0 {
        return false;
    }

    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(bytes.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        let exponent_digits = count_digits(bytes, index);
        if exponent_digits == 0 {
            return false;
        }
        index += exponent_digits;
    }
    index == bytes.len()
}

fn count_digits(bytes: &[u8], from: usize) -> usize {
    bytes[from.min(bytes.len())..].iter().take_while(|byte| byte.is_ascii_digit()).count()
}

#[cfg(test)]
mod tests {
    #[test]
    fn to_fixed_writes_what_javascript_writes() {
        // Values printed by Node.js 22.
        let cases: [(f64, usize, &str); 14] = [
            (0.125, 2, "0.13"),
            (1.005, 2, "1.00"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (12.345_678, 2, "12.35"),
            (99.995, 2, "100.00"),
            (0.0, 2, "0.00"),
            (-0.0, 2, "0.00"),
            (-0.001, 2, "-0.00"),
            (33.333_333_333_333_336, 2, "33.33"),
            (1e21, 2, "1e+21"),
            (9.995, 2, "9.99"),
            (0.375, 2, "0.38"),
            (100.0, 2, "100.00"),
        ];
        for (value, digits, wanted) in cases {
            assert_eq!(to_fixed(value, digits), wanted, "{value}.toFixed({digits})");
        }
        assert_eq!(to_fixed(f64::NAN, 2), "NaN");
    }

    use super::*;

    #[test]
    fn empty_and_blank_text_is_zero() {
        assert_eq!(string_to_number(""), 0.0);
        assert_eq!(string_to_number("   "), 0.0);
        assert_eq!(string_to_number("\t\n\u{00A0}\u{FEFF}"), 0.0);
    }

    #[test]
    fn decimal_literals() {
        assert_eq!(string_to_number("38246"), 38246.0);
        assert_eq!(string_to_number("  42  "), 42.0);
        assert_eq!(string_to_number("-5"), -5.0);
        assert_eq!(string_to_number("+5"), 5.0);
        assert_eq!(string_to_number("007"), 7.0);
        assert_eq!(string_to_number("1.50"), 1.5);
        assert_eq!(string_to_number(".5"), 0.5);
        assert_eq!(string_to_number("5."), 5.0);
        assert_eq!(string_to_number("1e3"), 1000.0);
        assert_eq!(string_to_number("1E-2"), 0.01);
        assert_eq!(string_to_number("-.5e+1"), -5.0);
    }

    #[test]
    fn infinity_is_case_sensitive() {
        assert_eq!(string_to_number("Infinity"), f64::INFINITY);
        assert_eq!(string_to_number("+Infinity"), f64::INFINITY);
        assert_eq!(string_to_number("-Infinity"), f64::NEG_INFINITY);
        assert!(string_to_number("infinity").is_nan());
        assert!(string_to_number("inf").is_nan());
    }

    #[test]
    fn radix_literals_take_no_sign() {
        assert_eq!(string_to_number("0x1F"), 31.0);
        assert_eq!(string_to_number("0X1f"), 31.0);
        assert_eq!(string_to_number("0o17"), 15.0);
        assert_eq!(string_to_number("0b101"), 5.0);
        assert!(string_to_number("-0x1F").is_nan());
        assert!(string_to_number("0x").is_nan());
        assert!(string_to_number("0b102").is_nan());
        assert!(string_to_number("0xG").is_nan());
    }

    #[test]
    fn long_radix_literals_round_once() {
        // 2^53 + 1 is not a float : it rounds to even, exactly like the decimal literal does.
        assert_eq!(string_to_number("0x20000000000001"), 9_007_199_254_740_992.0);
        assert_eq!(string_to_number("0x20000000000003"), 9_007_199_254_740_996.0);
        assert_eq!(
            string_to_number("0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF"),
            340_282_366_920_938_463_463_374_607_431_768_211_455.0
        );
        assert_eq!(
            string_to_number("0x100000000000000000000000000000000"),
            340_282_366_920_938_463_463_374_607_431_768_211_456.0
        );
    }

    #[test]
    fn text_which_is_not_a_number_is_nan() {
        for text in [
            "abc",
            "12px",
            "1 2",
            "1,5",
            "--5",
            "+-5",
            ".",
            "e5",
            "1e",
            "1e+",
            "1.2.3",
            "nan",
            "NaN",
            "6I4CLryggyQiA9BgB5aE",
        ] {
            assert!(string_to_number(text).is_nan(), "{text:?} must be NaN");
        }
    }

    #[test]
    fn numbers_print_like_javascript() {
        assert_eq!(number_to_string(0.0), "0");
        assert_eq!(number_to_string(-0.0), "0");
        assert_eq!(number_to_string(38246.0), "38246");
        assert_eq!(number_to_string(1.5), "1.5");
        assert_eq!(number_to_string(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(1e-7), "1e-7");
        assert_eq!(number_to_string(123_456_789_012_345_680_000.0), "123456789012345680000");
        assert_eq!(number_to_string(f64::NAN), "NaN");
        assert_eq!(number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(number_to_string(f64::NEG_INFINITY), "-Infinity");
    }
}
