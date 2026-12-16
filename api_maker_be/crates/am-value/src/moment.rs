//! Dates the way the `moment` package reads them with the one format API Maker gives it.
//!
//! The Node.js backend turns the value of a date column into a date with
//! `moment(value, 'YYYY-MM-DDTHH:mm:ss.SZ')`. That is not a strict reading : every part of the format looks for
//! its first match in what is left of the text, and what does not match is skipped. `20200102` is a date, so is
//! `hello 2021`, and in `2020-01-02T03:04:05+05:30` the hours of the time zone are read as the fraction of the
//! second, because the format expects a fraction there. Values stored and found by the existing backend depend on
//! all of that, so it is reproduced here as it is (moment 2.29.4).

use bson::Bson;

use crate::js::date::{MAX_TIME, days_from_civil, local_to_utc, utc_to_local};
use crate::js::value::to_text;

/// The format the dates of API Maker are read with.
pub const ISO_FORMAT: &str = "YYYY-MM-DDTHH:mm:ss.SZ";

/// Where a text is read in the time zone of the process, and what today is there.
#[derive(Debug, Clone, Copy)]
pub struct Zone<L: Fn(i64) -> i64> {
    /// A local time, given as the milliseconds it would be if it were UTC, as the real time.
    pub to_utc: L,
    /// A time as the local time it is, given as the milliseconds it would be if it were UTC.
    pub to_local: fn(i64) -> i64,
    /// Year, month (from 0) and day of today, in the time zone of the process.
    pub today_local: (i64, i64, i64),
    /// The same in UTC.
    pub today_utc: (i64, i64, i64),
}

/// `moment(value, 'YYYY-MM-DDTHH:mm:ss.SZ')` : the time of the date in milliseconds since 1970, when moment says
/// the date is valid.
#[must_use]
pub fn parse_iso(value: &Bson) -> Option<i64> {
    use chrono::{Datelike as _, Local, Utc};
    let day = |year: i32, month0: u32, day: u32| (i64::from(year), i64::from(month0), i64::from(day));
    let (local, utc) = (Local::now(), Utc::now());
    let zone = Zone {
        to_utc: local_to_utc,
        to_local: utc_to_local,
        today_local: day(local.year(), local.month0(), local.day()),
        today_utc: day(utc.year(), utc.month0(), utc.day()),
    };
    parse_iso_in(value, &zone)
}

/// [`parse_iso`] with the time zone given.
#[must_use]
pub fn parse_iso_in<L: Fn(i64) -> i64>(value: &Bson, zone: &Zone<L>) -> Option<i64> {
    match value {
        Bson::Null => None,
        Bson::DateTime(date) => Some(date.timestamp_millis()),
        // An empty object and an empty list count as no input at all : the text read is `undefined`.
        Bson::Document(object) if object.is_empty() => None,
        Bson::Array(items) if items.is_empty() => None,
        other => parse_text(&text_of(other, zone), zone),
    }
}

/// `'' + value` : the text moment reads. A date in a list is written the way JavaScript prints a date, which is
/// not a way moment reads back.
fn text_of<L: Fn(i64) -> i64>(value: &Bson, zone: &Zone<L>) -> String {
    match value {
        Bson::Array(items) => {
            let texts: Vec<String> = items
                .iter()
                .map(|item| match item {
                    Bson::Null | Bson::Undefined => String::new(),
                    Bson::DateTime(date) => printed_date(date.timestamp_millis(), zone),
                    other => text_of(other, zone),
                })
                .collect();
            texts.join(",")
        }
        other => to_text(other),
    }
}

/// `String(date)` of JavaScript : `Thu Jan 01 1970 05:30:00 GMT+0530 (India Standard Time)`. The name of the time
/// zone is not known here; what is read from the text does not depend on it.
fn printed_date<L: Fn(i64) -> i64>(millis: i64, zone: &Zone<L>) -> String {
    crate::js::date::to_string_in(millis, (zone.to_local)(millis), "Local Time")
}

/// The parts of a date, as far as the text gave them.
#[derive(Debug, Default)]
struct Parts {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    hour: Option<i64>,
    minute: Option<i64>,
    second: Option<i64>,
    millisecond: Option<i64>,
    /// Minutes east of UTC, when the text named a time zone.
    offset: Option<i64>,
}

fn parse_text<L: Fn(i64) -> i64>(text: &str, zone: &Zone<L>) -> Option<i64> {
    let mut parts = Parts::default();
    let mut rest = text;

    // Every part of the format takes its first match in what is left, and the text goes on after it.
    let digits = |rest: &mut &str, most: usize| -> Option<(i64, usize)> {
        let found = first_digits(rest, most)?;
        let read = (to_int(found), found.len());
        *rest = &rest[offset_of(rest, found) + found.len()..];
        Some(read)
    };
    let literal = |rest: &mut &str, wanted: char| {
        if let Some(at) = rest.find(wanted) {
            *rest = &rest[at + wanted.len_utf8()..];
        }
    };

    // Two digits are a year of this century or of the last.
    parts.year = digits(&mut rest, 4).map(|(year, length)| match length {
        2 if year > 68 => year + 1900,
        2 => year + 2000,
        _ => year,
    });
    literal(&mut rest, '-');
    parts.month = digits(&mut rest, 2).map(|(month, _)| month - 1);
    literal(&mut rest, '-');
    parts.day = digits(&mut rest, 2).map(|(day, _)| day);
    literal(&mut rest, 'T');
    parts.hour = digits(&mut rest, 2).map(|(hour, _)| hour);
    literal(&mut rest, ':');
    parts.minute = digits(&mut rest, 2).map(|(minute, _)| minute);
    literal(&mut rest, ':');
    parts.second = digits(&mut rest, 2).map(|(second, _)| second);
    literal(&mut rest, '.');
    if let Some(found) = first_digits(rest, 3) {
        // `('0.' + digits) * 1000`, cut to a whole number.
        let fraction: f64 = format!("0.{found}").parse().unwrap_or(0.0);
        #[expect(clippy::cast_possible_truncation, reason = "below 1000")]
        let millis = (fraction * 1000.0).floor() as i64;
        parts.millisecond = Some(millis);
        rest = &rest[offset_of(rest, found) + found.len()..];
    }
    parts.offset = first_offset(rest).map(offset_minutes);

    // A text none of the parts was found in is no date.
    let found_any = parts.year.is_some()
        || parts.month.is_some()
        || parts.day.is_some()
        || parts.hour.is_some()
        || parts.minute.is_some()
        || parts.second.is_some()
        || parts.millisecond.is_some()
        || parts.offset.is_some();
    if !found_any {
        return None;
    }

    // What the text did not give : today as long as nothing larger was given, the start of everything smaller.
    let utc = parts.offset.is_some();
    let today = if utc { zone.today_utc } else { zone.today_local };
    let (year, month, day) = match (parts.year, parts.month, parts.day) {
        (Some(year), month, day) => (year, month.unwrap_or(0), day.unwrap_or(1)),
        (None, Some(month), day) => (today.0, month, day.unwrap_or(1)),
        (None, None, Some(day)) => (today.0, today.1, day),
        (None, None, None) => today,
    };
    let mut hour = parts.hour.unwrap_or(0);
    let minute = parts.minute.unwrap_or(0);
    let second = parts.second.unwrap_or(0);
    let millisecond = parts.millisecond.unwrap_or(0);

    // What is out of range makes the date invalid. Midnight can be written as the hour 24 of the day before.
    if !(0..=11).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let end_of_day = hour == 24 && minute == 0 && second == 0 && millisecond == 0;
    if !(0..=24).contains(&hour) || (hour == 24 && !end_of_day) || minute > 59 || second > 59 {
        return None;
    }
    // The hour 24 is the start of the next day. For the years 0 to 99 moment makes the date 400 years later and
    // sets the year afterwards : the last day of such a year ends in the first day of the same year.
    let (month_number, day_of_month) = match (end_of_day, month, day) {
        (true, 11, 31) if (0..100).contains(&year) => (1, 1),
        (true, _, _) => (month + 1, day + 1),
        (false, _, _) => (month + 1, day),
    };
    if end_of_day {
        hour = 0;
    }

    let month_number = u32::try_from(month_number).ok()?;
    // The day after the last one of a month is the first one of the next : counting days does that by itself.
    let days = days_from_civil(year, month_number, 1) + day_of_month - 1;
    let as_utc = days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1000 + millisecond;
    let millis = match parts.offset {
        Some(offset) => as_utc - offset * 60_000,
        None => (zone.to_utc)(as_utc),
    };
    Some(millis).filter(|millis| (-MAX_TIME..=MAX_TIME).contains(millis))
}

/// Where `found`, a part of `text`, starts in it.
fn offset_of(text: &str, found: &str) -> usize {
    found.as_ptr() as usize - text.as_ptr() as usize
}

/// The first run of digits of a text, `most` digits of it at most (`/\d{1,most}/`).
fn first_digits(text: &str, most: usize) -> Option<&str> {
    let start = text.bytes().position(|byte| byte.is_ascii_digit())?;
    let length = text.as_bytes()[start..].iter().take(most).take_while(|byte| byte.is_ascii_digit()).count();
    Some(&text[start..start + length])
}

/// The first time zone of a text (`/Z|[+-]\d\d(?::?\d\d)?/i`).
fn first_offset(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    for (at, byte) in bytes.iter().enumerate() {
        match byte {
            b'Z' | b'z' => return Some(&text[at..=at]),
            b'+' | b'-' if digit(at + 1) && digit(at + 2) => {
                let mut end = at + 3;
                let after_colon = if bytes.get(end) == Some(&b':') { end + 1 } else { end };
                if digit(after_colon) && digit(after_colon + 1) {
                    end = after_colon + 2;
                }
                return Some(&text[at..end]);
            }
            _ => {}
        }
    }
    None
}

/// The minutes east of UTC a time zone like `+05:30` writes. `Z` is 0.
fn offset_minutes(zone: &str) -> i64 {
    let bytes = zone.as_bytes();
    if bytes.len() < 3 || !(bytes[0] == b'+' || bytes[0] == b'-') {
        return 0;
    }
    let pair = |at: usize| -> i64 { zone.get(at..at + 2).map_or(0, to_int) };
    let hours = pair(1);
    let minutes = if bytes.get(3) == Some(&b':') { pair(4) } else { pair(3) };
    let total = hours * 60 + minutes;
    if bytes[0] == b'+' { total } else { -total }
}

/// The digits of a text as a number.
fn to_int(digits: &str) -> i64 {
    digits.parse().unwrap_or(0)
}

fn days_in_month(year: i64, month0: i64) -> i64 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month0 {
        1 if leap => 29,
        1 => 28,
        3 | 5 | 8 | 10 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;
    use crate::js::date::iso_string;

    /// India : five and a half hours east of UTC, which the Node.js backend of the vectors below ran in.
    fn india() -> Zone<impl Fn(i64) -> i64> {
        Zone {
            to_utc: |local| local - 19_800_000,
            to_local: |utc| utc + 19_800_000,
            today_local: (2026, 9, 4),
            today_utc: (2026, 9, 4),
        }
    }

    fn read(value: &Bson) -> String {
        parse_iso_in(value, &india()).and_then(iso_string).unwrap_or_else(|| "invalid".to_owned())
    }

    #[test]
    fn texts_are_read_as_moment_reads_them() {
        for (text, date) in [
            ("2020-01-02", "2020-01-01T18:30:00.000Z"),
            ("2020-01-02T03:04:05.678Z", "2020-01-02T03:04:05.678Z"),
            ("abc", "invalid"),
            ("z", "2026-10-04T00:00:00.000Z"),
            ("12:30", "invalid"),
            ("2020-13-01", "invalid"),
            ("2020-02-30", "invalid"),
            ("hello 2021 x", "2020-12-31T18:30:00.000Z"),
            // The fraction of the second is looked for where the time zone starts, and finds its hours.
            ("2020-01-02T03:04:05+05:30", "2020-01-01T21:34:05.050Z"),
            ("2020-1-2 3:4", "2020-01-01T21:34:00.000Z"),
            ("20200102", "2020-01-01T18:30:00.000Z"),
            ("2020-01-02T24:00:00.000Z", "2020-01-03T00:00:00.000Z"),
            ("2020-12-31T24:00:00.000Z", "2021-01-01T00:00:00.000Z"),
            ("0002-12-31T24:00:00.000Z", "0002-01-01T00:00:00.000Z"),
            ("2020-01-02T03:04:05.6789Z", "2020-01-02T03:04:05.678Z"),
            ("  2020-05-06  ", "2020-05-05T18:30:00.000Z"),
            ("2020-01-02T03:04", "2020-01-01T21:34:00.000Z"),
            ("2020/01/02", "2020-01-01T18:30:00.000Z"),
            ("2020-01-02T03:04:05.5-02:00", "2020-01-02T05:04:05.500Z"),
            ("2020-01-02T25:00:00Z", "invalid"),
            ("2020-01-02T24:00:01Z", "invalid"),
            ("2020-01-02T10:61:00Z", "invalid"),
            ("", "invalid"),
        ] {
            assert_eq!(read(&bson!(text)), date, "{text}");
        }
    }

    #[test]
    fn a_year_of_two_digits_is_of_this_century_or_the_last() {
        assert_eq!(read(&bson!("20-01-02T00:00:00.0Z")), "2020-01-02T00:00:00.000Z");
        assert_eq!(read(&bson!("69-01-02T00:00:00.0Z")), "1969-01-02T00:00:00.000Z");
        assert_eq!(read(&bson!("0099-01-02T00:00:00.0Z")), "0099-01-02T00:00:00.000Z");
    }

    #[test]
    fn other_values_are_read_as_their_text() {
        assert_eq!(read(&bson!(2020)), "2019-12-31T18:30:00.000Z");
        assert_eq!(read(&bson!([2020])), "2019-12-31T18:30:00.000Z");
        assert_eq!(read(&bson!(true)), "invalid");
        assert_eq!(read(&bson!({ "a": 1 })), "invalid");
        assert_eq!(read(&bson!({})), "invalid");
        assert_eq!(read(&bson!([])), "invalid");
        assert_eq!(read(&bson!(null)), "invalid");
        assert_eq!(read(&Bson::Undefined), "invalid");
        let date = bson::DateTime::from_millis(1_577_934_245_678);
        assert_eq!(read(&Bson::DateTime(date)), "2020-01-02T03:04:05.678Z");
        // A date in a list is read from the text JavaScript prints for it, which is no date for moment.
        assert_eq!(printed_date(1_577_934_245_678, &india()), "Thu Jan 02 2020 08:34:05 GMT+0530 (Local Time)");
        assert_eq!(printed_date(0, &india()), "Thu Jan 01 1970 05:30:00 GMT+0530 (Local Time)");
        assert_eq!(read(&bson!([date])), "invalid");
        // Unless a text after it gives what is missing : the day of the printed date is then taken for the year.
        assert_eq!(read(&bson!([date, "2020-01-02T03:04:05.678Z"])), "2002-01-02T03:04:05.678Z");
    }

    #[test]
    fn time_zones_are_found_and_counted() {
        assert_eq!(first_offset("x+05:30"), Some("+05:30"));
        assert_eq!(first_offset("+0530"), Some("+0530"));
        assert_eq!(first_offset("-08"), Some("-08"));
        assert_eq!(first_offset("-08:3"), Some("-08"));
        assert_eq!(first_offset("abcz"), Some("z"));
        assert_eq!(first_offset("+5"), None);
        assert_eq!(offset_minutes("+05:30"), 330);
        assert_eq!(offset_minutes("-0800"), -480);
        assert_eq!(offset_minutes("+05"), 300);
        assert_eq!(offset_minutes("Z"), 0);
    }
}
