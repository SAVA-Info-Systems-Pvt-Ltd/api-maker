//! The formats of ajv-formats which the schemas use.

/// A format of the `format` keyword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    DateTime,
}

impl Format {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name {
            "date-time" => Some(Self::DateTime),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::DateTime => "date-time",
        }
    }

    pub(crate) fn is_valid(self, text: &str) -> bool {
        match self {
            Self::DateTime => date_time(text),
        }
    }
}

/// `date-time` in full mode : a date and a time with a time zone, separated by `t` or one white space.
fn date_time(text: &str) -> bool {
    // text.split(/t|\s/i) must give exactly two parts.
    let mut parts = text.split(|c: char| c == 't' || c == 'T' || crate::value::is_js_space(c));
    let (Some(date_part), Some(time_part), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    date(date_part) && time(time_part)
}

fn two_digits(bytes: &[u8]) -> Option<u32> {
    match bytes {
        [high @ b'0'..=b'9', low @ b'0'..=b'9'] => Some(u32::from(high - b'0') * 10 + u32::from(low - b'0')),
        _ => None,
    }
}

/// `/^(\d\d\d\d)-(\d\d)-(\d\d)$/`, a month which exists and a day which exists in it.
fn date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (Some(century), Some(years), Some(month), Some(day)) =
        (two_digits(&bytes[0..2]), two_digits(&bytes[2..4]), two_digits(&bytes[5..7]), two_digits(&bytes[8..10]))
    else {
        return false;
    };
    let year = century * 100 + years;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return false,
    };
    (1..=days).contains(&day)
}

/// `/^(\d\d):(\d\d):(\d\d)(\.\d+)?(z|[+-]\d\d(?::?\d\d)?)?$/i`, a time which exists, and a time zone.
fn time(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 8 || bytes[2] != b':' || bytes[5] != b':' {
        return false;
    }
    let (Some(hour), Some(minute), Some(second)) =
        (two_digits(&bytes[0..2]), two_digits(&bytes[3..5]), two_digits(&bytes[6..8]))
    else {
        return false;
    };
    let mut rest = &bytes[8..];
    if let [b'.', after @ ..] = rest {
        let digits = after.iter().take_while(|byte| byte.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = &after[digits..];
    }
    let zone = match rest {
        [b'z' | b'Z'] => true,
        [b'+' | b'-', hours @ ..] => match hours {
            [_, _] => two_digits(hours).is_some(),
            [high, low, b':', minutes @ ..] => two_digits(&[*high, *low]).is_some() && two_digits(minutes).is_some(),
            [high, low, minutes @ ..] => two_digits(&[*high, *low]).is_some() && two_digits(minutes).is_some(),
            _ => false,
        },
        _ => false, // no time zone, or something else behind the time.
    };
    zone && ((hour <= 23 && minute <= 59 && second <= 59) || (hour == 23 && minute == 59 && second == 60))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_times_need_a_real_date_a_real_time_and_a_zone() {
        for valid in [
            "2024-02-29T10:20:30Z",
            "2024-02-29t10:20:30z",
            "2024-02-29 10:20:30.123+05:30",
            "2024-12-31T23:59:60Z",
            "2024-01-01T00:00:00-0530",
            "2024-01-01T00:00:00+05",
        ] {
            assert!(Format::DateTime.is_valid(valid), "{valid}");
        }
        for invalid in [
            "",
            "2024-02-29",
            "2023-02-29T10:20:30Z",
            "2024-13-01T10:20:30Z",
            "2024-01-01T24:00:00Z",
            "2024-01-01T10:20:30",
            "2024-01-01T10:20:30.Z",
            "2024-01-01T10:20:60Z",
            "2024-01-01  10:20:30Z",
            "2024-01-01T10:20:30Zx",
            "2024-01-01T10:20:30+5:30",
        ] {
            assert!(!Format::DateTime.is_valid(invalid), "{invalid}");
        }
    }

    #[test]
    fn formats_are_found_by_name() {
        assert_eq!(Format::parse("date-time"), Some(Format::DateTime));
        assert_eq!(Format::parse("email"), None);
        assert_eq!(Format::DateTime.name(), "date-time");
    }
}
