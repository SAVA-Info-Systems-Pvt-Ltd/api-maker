//! Dates the way JavaScript prints them.

/// The largest time a JavaScript `Date` holds, in milliseconds from the epoch, on either side of it.
pub const MAX_TIME: i64 = 8_640_000_000_000_000;

const MILLIS_PER_DAY: i64 = 86_400_000;

/// Appends `Date.prototype.toISOString()` of a time given in milliseconds since the epoch :
/// `2023-11-14T22:13:20.123Z`, with a signed six digit year outside 0000 - 9999.
///
/// Returns `false`, and appends nothing, for a time a `Date` can not hold (an "Invalid Date").
pub fn write_iso_string(out: &mut Vec<u8>, millis: i64) -> bool {
    if !(-MAX_TIME..=MAX_TIME).contains(&millis) {
        return false;
    }
    let days = millis.div_euclid(MILLIS_PER_DAY);
    let millis_of_day = millis.rem_euclid(MILLIS_PER_DAY);
    let (year, month, day) = civil_from_days(days);

    if (0..=9999).contains(&year) {
        write_padded(out, year.unsigned_abs(), 4);
    } else {
        out.push(if year < 0 { b'-' } else { b'+' });
        write_padded(out, year.unsigned_abs(), 6);
    }
    out.push(b'-');
    write_padded(out, month, 2);
    out.push(b'-');
    write_padded(out, day, 2);
    out.push(b'T');
    let millis_of_day = millis_of_day.unsigned_abs();
    write_padded(out, millis_of_day / 3_600_000, 2);
    out.push(b':');
    write_padded(out, millis_of_day / 60_000 % 60, 2);
    out.push(b':');
    write_padded(out, millis_of_day / 1000 % 60, 2);
    out.push(b'.');
    write_padded(out, millis_of_day % 1000, 3);
    out.push(b'Z');
    true
}

/// `Date.prototype.toISOString()`, or `None` for a time a `Date` can not hold.
#[must_use]
pub fn iso_string(millis: i64) -> Option<String> {
    let mut out = Vec::with_capacity(27);
    // Only ASCII digits and punctuation are written.
    write_iso_string(&mut out, millis).then(|| String::from_utf8(out).unwrap_or_default())
}

/// Year, month (1-12) and day (1-31) of a day counted from 1970-01-01, in the proleptic Gregorian calendar.
///
/// Howard Hinnant's `civil_from_days`, exact over the whole range of a `Date`.
pub(crate) fn civil_from_days(days: i64) -> (i64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097).unsigned_abs(); // [0, 146096]
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365], from March 1
    let month_from_march = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1; // [1, 31]
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 }; // [1, 12]
    #[expect(clippy::cast_possible_wrap, reason = "a year of an era is below 400")]
    let year = year_of_era as i64 + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Appends `value` in decimal, left padded with zeros to `width` digits.
fn write_padded(out: &mut Vec<u8>, value: u64, width: u32) {
    let mut divisor = 10_u64.pow(width - 1);
    let mut rest = value % (divisor * 10);
    while divisor > 0 {
        #[expect(clippy::cast_possible_truncation, reason = "a single decimal digit")]
        out.push(b'0' + (rest / divisor) as u8);
        rest %= divisor;
        divisor /= 10;
    }
}

#[cfg(test)]
mod parts_tests {
    use super::*;

    #[test]
    fn a_date_of_parts_is_normalised_like_javascript_does() {
        assert_eq!(iso_string(date_of_parts(2024, 1, 29)).as_deref(), Some("2024-02-29T00:00:00.000Z"));
        assert_eq!(iso_string(date_of_parts(2023, 12, 1)).as_deref(), Some("2024-01-01T00:00:00.000Z"));
        // `new Date(0, -1, 0)` : what a date of zeros becomes.
        assert_eq!(iso_string(date_of_parts(0, -1, 0)).as_deref(), Some("1899-11-30T00:00:00.000Z"));
        // The first and the last day a date can be.
        assert_eq!(date_of_parts(-271_821, 3, 20), -MAX_TIME);
        assert_eq!(date_of_parts(275_760, 8, 13), MAX_TIME);
    }

    #[test]
    fn parts_no_date_has_give_a_time_no_date_is() {
        // Counted wrong (the multiplication of 64 bits goes round), a year of nineteen digits was some day of our time.
        for (year, month0, day) in [
            (i64::MAX, 0, 1),
            (i64::MAX, i64::MAX, i64::MAX),
            (99_999_999_999_999, 0, 1),
            (2026, i64::MAX, 1),
            (2026, 0, i64::MAX),
        ] {
            assert_eq!(date_of_parts(year, month0, day), i64::MAX, "{year} {month0} {day}");
            assert_eq!(iso_string(date_of_parts(year, month0, day)), None);
        }
        for (year, month0, day) in
            [(i64::MIN, 0, 1), (i64::MIN, i64::MIN, i64::MIN), (2026, i64::MIN, 1), (2026, 0, i64::MIN)]
        {
            assert_eq!(date_of_parts(year, month0, day), i64::MIN, "{year} {month0} {day}");
        }
        // And a time no date is, is in no time zone : it stays what it is.
        for millis in [i64::MIN, -MAX_TIME - 1, MAX_TIME + 1, i64::MAX] {
            assert_eq!(utc_to_local(millis), millis);
            assert_eq!(local_to_utc(millis), millis);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Outputs of `new Date(millis).toISOString()`.
    #[test]
    fn matches_javascript() {
        let cases = [
            (1_700_000_000_123, "2023-11-14T22:13:20.123Z"),
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (-62_167_219_200_000, "0000-01-01T00:00:00.000Z"),
            (-62_167_219_200_001, "-000001-12-31T23:59:59.999Z"),
            (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
            (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
            (-MAX_TIME, "-271821-04-20T00:00:00.000Z"),
            (MAX_TIME, "+275760-09-13T00:00:00.000Z"),
        ];
        for (millis, expected) in cases {
            assert_eq!(iso_string(millis).as_deref(), Some(expected), "{millis}");
        }
    }

    #[test]
    fn leap_days() {
        assert_eq!(iso_string(951_782_400_000).as_deref(), Some("2000-02-29T00:00:00.000Z"));
        assert_eq!(iso_string(951_868_800_000).as_deref(), Some("2000-03-01T00:00:00.000Z"));
        assert_eq!(iso_string(-2_203_891_200_000).as_deref(), Some("1900-03-01T00:00:00.000Z"), "1900 has no leap day");
        assert_eq!(iso_string(1_709_208_000_000).as_deref(), Some("2024-02-29T12:00:00.000Z"));
    }

    #[test]
    fn times_a_date_can_not_hold_are_invalid() {
        assert_eq!(iso_string(MAX_TIME + 1), None);
        assert_eq!(iso_string(-MAX_TIME - 1), None);
        assert_eq!(iso_string(i64::MAX), None);
        assert_eq!(iso_string(i64::MIN), None);

        let mut out = b"x".to_vec();
        assert!(!write_iso_string(&mut out, i64::MAX));
        assert_eq!(out, b"x", "nothing is appended for an invalid date");
    }
}

/// `String(date)` of JavaScript for a time given in milliseconds since the epoch, with the time it is in the
/// time zone of the date (`local`, milliseconds as if it were UTC) and the name of that time zone :
/// `Thu Jan 01 1970 05:30:00 GMT+0530 (India Standard Time)`.
#[must_use]
pub fn to_string_in(millis: i64, local: i64, zone_name: &str) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // The minutes of an offset with seconds (the local mean times of the past) are cut off, not rounded.
    let offset = (local - millis) / 60_000;
    let days = local.div_euclid(MILLIS_PER_DAY);
    let of_day = local.rem_euclid(MILLIS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let weekday = usize::try_from(days.rem_euclid(7)).unwrap_or(0);
    let month_name = usize::try_from(month).ok().and_then(|month| MONTHS.get(month.wrapping_sub(1))).unwrap_or(&"Jan");
    let sign = if offset < 0 { '-' } else { '+' };
    let year = if year < 0 { format!("-{:04}", -year) } else { format!("{year:04}") };
    format!(
        "{} {month_name} {day:02} {year} {:02}:{:02}:{:02} GMT{sign}{:02}{:02} ({zone_name})",
        DAYS[weekday],
        of_day / 3_600_000,
        of_day / 60_000 % 60,
        of_day / 1000 % 60,
        offset.abs() / 60,
        offset.abs() % 60,
    )
}

/// The time zone of the process, with the names JavaScript prints it by.
struct LocalZone {
    zone: chrono_tz::Tz,
    standard: String,
    daylight: Option<String>,
}

impl LocalZone {
    /// A zone by its name (`Asia/Kolkata`), when the names JavaScript prints it by are known
    /// (`assets/time_zone_names.json` : the names Node.js 22.17.0 prints, ICU 77.1).
    fn named(name: &str) -> Option<Self> {
        static NAMES: std::sync::LazyLock<serde_json::Value> = std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("../../assets/time_zone_names.json")).unwrap_or_default()
        });
        let zone: chrono_tz::Tz = name.parse().ok()?;
        let names = NAMES.get(name).or_else(|| NAMES.get(zone.name()))?;
        Some(Self {
            zone,
            standard: names.get(0)?.as_str()?.to_owned(),
            daylight: names.get(1).and_then(serde_json::Value::as_str).map(str::to_owned),
        })
    }

    /// `String(date)` in this zone.
    fn print(&self, millis: i64) -> Option<String> {
        use chrono::Offset as _;
        use chrono::TimeZone as _;
        let moment = chrono::DateTime::from_timestamp_millis(millis)?;
        let ahead = self.zone.offset_from_utc_datetime(&moment.naive_utc()).fix().local_minus_utc();
        Some(to_string_in(millis, millis + i64::from(ahead) * 1000, self.name_at(millis)))
    }
}

/// The time zone of the process : the one `TZ` names, or the one of the system.
static LOCAL_ZONE: std::sync::LazyLock<Option<LocalZone>> = std::sync::LazyLock::new(|| {
    let named = std::env::var("TZ").ok().map(|zone| zone.trim_start_matches(':').to_owned());
    let name = named.filter(|zone| !zone.is_empty()).or_else(|| iana_time_zone::get_timezone().ok())?;
    LocalZone::named(&name)
});

impl LocalZone {
    /// The name of the zone at a time : the one of daylight time while the clocks are ahead of the standard
    /// time of the zone, as ICU counts it for V8.
    fn name_at(&self, millis: i64) -> &str {
        use chrono::TimeZone as _;
        use chrono_tz::OffsetComponents as _;
        let Some(daylight) = self.daylight.as_deref() else { return &self.standard };
        let at = equivalent_time(millis);
        let Some(moment) = chrono::DateTime::from_timestamp_millis(at) else { return &self.standard };
        let ahead = self.zone.offset_from_utc_datetime(&moment.naive_utc()).dst_offset().num_seconds();
        // A zone whose winter is "negative daylight time" in the time zone database is counted the other way
        // round by ICU : the winter is its standard time, the rest of the year its daylight time.
        let winter_is_standard = WINTER_IS_STANDARD
            .iter()
            .any(|(zone, from, until)| *zone == self.zone.name() && (*from..*until).contains(&at));
        let is_daylight = if winter_is_standard { ahead == 0 } else { ahead > 0 };
        if is_daylight { daylight } else { &self.standard }
    }
}

/// The zones the time zone database gives a negative daylight time in winter, and the times it does so for :
/// Ireland since October 31st 1971, Morocco since October 28th 2018, Namibia from March 21st 1994 to October
/// 24th 2017.
const WINTER_IS_STANDARD: [(&str, i64, i64); 5] = [
    ("Europe/Dublin", 57722400000, i64::MAX),
    ("Eire", 57722400000, i64::MAX),
    ("Africa/Casablanca", 1540692000000, i64::MAX),
    ("Africa/El_Aaiun", 1540692000000, i64::MAX),
    ("Africa/Windhoek", 764200800000, 1508796000000),
];

/// The time V8 looks at to decide whether a date is in daylight time (`DateCache::EquivalentTime`) : the date
/// itself from 1970 to January 2038, and for any other date the same day and time in a year from 2008 to 2035
/// which starts on the same day of the week and is a leap year or not like the year of the date. So a date of
/// 1912 is "in summer time" when its day of the year is in summer time by the rules of such a recent year.
fn equivalent_time(millis: i64) -> i64 {
    const LAST_TIME: i64 = 2_147_483_647_000;
    if (0..=LAST_TIME).contains(&millis) {
        return millis;
    }
    let days = millis.div_euclid(MILLIS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    // The day of the week of January the first : 0 is Sunday.
    let week_day = (days_from_civil(year, 1, 1) + 4).rem_euclid(7);
    let recent = (if is_leap { 1956 } else { 1967 }) + (week_day * 12) % 28;
    let equivalent_year = 2008 + (recent + 3 * 28 - 2008) % 28;
    let month = u32::try_from(month).unwrap_or(1);
    let day = i64::try_from(day).unwrap_or(1);
    (days_from_civil(equivalent_year, month, 1) + day - 1) * MILLIS_PER_DAY + millis.rem_euclid(MILLIS_PER_DAY)
}

/// `String(date)` of JavaScript in the time zone of the process : `Thu Jan 01 1970 05:30:00 GMT+0530 (India
/// Standard Time)`. `None` when the name of the time zone of the process is not known.
#[must_use]
pub fn to_string(millis: i64) -> Option<String> {
    if !(-MAX_TIME..=MAX_TIME).contains(&millis) {
        return Some("Invalid Date".to_owned());
    }
    LOCAL_ZONE.as_ref()?.print(millis)
}

/// `String(date)` of JavaScript as a process in the time zone `zone` (`America/New_York`) prints it. `None` for
/// a zone which is not known.
#[must_use]
pub fn to_string_of_zone(millis: i64, zone: &str) -> Option<String> {
    if !(-MAX_TIME..=MAX_TIME).contains(&millis) {
        return Some("Invalid Date".to_owned());
    }
    LocalZone::named(zone)?.print(millis)
}

/// Days from 1970-01-01 to a day of the proleptic Gregorian calendar (Howard Hinnant's `days_from_civil`).
pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_from_march = i64::from(if month > 2 { month - 3 } else { month + 9 });
    let day_of_year = (153 * month_from_march + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The time `new Date(year, month, day)` of JavaScript stands for, as if it were UTC : a month beyond December
/// runs into the next year, the day 0 is the last one of the month before, and a year from 0 to 99 is one of the
/// twentieth century.
#[must_use]
pub fn date_of_parts(year: i64, month0: i64, day: i64) -> i64 {
    let year = if (0..=99).contains(&year) { 1900 + year } else { year };
    // Counted in 128 bits ([`days_from_civil`], with the day added) : parts no date has (a year of nineteen digits)
    // give a time no date is, the first or the last number there is, never a wrong one.
    let months = i128::from(year) * 12 + i128::from(month0);
    let (year, month0) = (months.div_euclid(12), months.rem_euclid(12));
    let year = if month0 < 2 { year - 1 } else { year };
    let (era, year_of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let month_from_march = if month0 >= 2 { month0 - 2 } else { month0 + 10 };
    let day_of_year = (153 * month_from_march + 2) / 5;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468 + i128::from(day) - 1;
    i64::try_from(days * i128::from(MILLIS_PER_DAY)).unwrap_or(if days < 0 { i64::MIN } else { i64::MAX })
}

/// `Date.parse(text)` for the texts APIs get : the ISO form (`2024-02-29`, `2024-02-29T10:20:30.5+05:30`), and
/// the same with a space instead of the `T`, which V8 reads too.
///
/// A date alone is UTC, a date with a time and without a time zone is in the time zone of the process, as
/// JavaScript has it. `to_utc` turns such a local time (milliseconds as if it were UTC) into the real time.
/// `None` is JavaScript's "Invalid Date".
#[must_use]
pub fn parse_with(text: &str, to_utc: impl Fn(i64) -> i64) -> Option<i64> {
    let text = text.trim_matches(super::number::is_js_white_space);
    let bytes = text.as_bytes();
    let digits = |from: usize, count: usize| -> Option<u32> {
        let part = bytes.get(from..from + count)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| part.iter().fold(0, |sum, digit| sum * 10 + u32::from(digit - b'0')))
    };

    let year = i64::from(digits(0, 4)?);
    let mut position = 4;
    let mut month = 1;
    let mut day = 1;
    if bytes.get(position) == Some(&b'-') {
        month = digits(position + 1, 2)?;
        position += 3;
        if bytes.get(position) == Some(&b'-') {
            day = digits(position + 1, 2)?;
            position += 3;
        }
    }
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let date_millis = days_from_civil(year, month, day) * MILLIS_PER_DAY;
    if position == bytes.len() {
        return Some(date_millis).filter(|millis| (-MAX_TIME..=MAX_TIME).contains(millis));
    }

    // A time : after `T`, or after a space.
    if !matches!(bytes[position], b'T' | b't' | b' ') {
        return None;
    }
    position += 1;
    let hour = digits(position, 2)?;
    if bytes.get(position + 2) != Some(&b':') {
        return None;
    }
    let minute = digits(position + 3, 2)?;
    position += 5;
    let mut second = 0;
    let mut millis = 0;
    if bytes.get(position) == Some(&b':') {
        second = digits(position + 1, 2)?;
        position += 3;
        if bytes.get(position) == Some(&b'.') {
            let fraction: Vec<u8> = bytes[position + 1..].iter().copied().take_while(u8::is_ascii_digit).collect();
            if fraction.is_empty() {
                return None;
            }
            // Milliseconds : the first three digits.
            for index in 0..3 {
                millis = millis * 10 + u32::from(fraction.get(index).map_or(0, |digit| digit - b'0'));
            }
            position += 1 + fraction.len();
        }
    }
    if hour > 24 || minute > 59 || second > 59 || (hour == 24 && (minute > 0 || second > 0 || millis > 0)) {
        return None;
    }
    let time_millis =
        i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000 + i64::from(second) * 1000 + i64::from(millis);

    let local = date_millis + time_millis;
    let utc = match bytes.get(position) {
        None => to_utc(local),
        Some(b'Z' | b'z') if position + 1 == bytes.len() => local,
        Some(sign @ (b'+' | b'-')) => {
            let hours = digits(position + 1, 2)?;
            let minutes = match bytes.len() - position {
                6 if bytes[position + 3] == b':' => digits(position + 4, 2)?,
                5 => digits(position + 3, 2)?,
                _ => return None,
            };
            if hours > 23 || minutes > 59 {
                return None;
            }
            let offset = i64::from(hours) * 3_600_000 + i64::from(minutes) * 60_000;
            if *sign == b'+' { local - offset } else { local + offset }
        }
        _ => return None,
    };
    Some(utc).filter(|millis| (-MAX_TIME..=MAX_TIME).contains(millis))
}

/// [`parse_with`], with the time zone of the process for times which name none.
#[must_use]
pub fn parse(text: &str) -> Option<i64> {
    parse_with(text, local_to_utc)
}

const MILLIS_PER_HOUR: i64 = 3_600_000;

/// The offsets of the time zone of the process by the hour, as they were worked out : an hour is noted only when
/// its first and its last millisecond have the same offset, so no change of the clocks is inside it. Rows of a
/// database carry many times of the same hours, and working out an offset reads the rules of the time zone.
struct HourOffsets {
    /// `(hour, offset)` : the hour since 1970, the offset in milliseconds (local - UTC). `i64::MIN` : nothing.
    slots: [(i64, i64); 64],
}

impl HourOffsets {
    const EMPTY: Self = Self { slots: [(i64::MIN, 0); 64] };

    fn slot(hour: i64) -> usize {
        // Six bits of the hour : never negative, never more than 63.
        usize::try_from(hour & 63).unwrap_or_default()
    }

    fn get(&self, hour: i64) -> Option<i64> {
        let (noted, offset) = self.slots[Self::slot(hour)];
        (noted == hour).then_some(offset)
    }

    fn put(&mut self, hour: i64, offset: i64) {
        self.slots[Self::slot(hour)] = (hour, offset);
    }
}

thread_local! {
    /// By hours of local time, for [`local_to_utc`].
    static LOCAL_HOURS: std::cell::RefCell<HourOffsets> = const { std::cell::RefCell::new(HourOffsets::EMPTY) };
    /// By hours of UTC, for [`utc_to_local`].
    static UTC_HOURS: std::cell::RefCell<HourOffsets> = const { std::cell::RefCell::new(HourOffsets::EMPTY) };
}

/// A time as the local time it is in the time zone of the process, given as the milliseconds it would be if it
/// were UTC.
#[must_use]
pub fn utc_to_local(millis: i64) -> i64 {
    // A number of milliseconds no date of JavaScript can be is no time, and is in no time zone : a date of BSON can
    // hold one (any number of 64 bits), and the hours around it can not be counted.
    if !(-MAX_TIME..=MAX_TIME).contains(&millis) {
        return millis;
    }
    let hour = millis.div_euclid(MILLIS_PER_HOUR);
    if let Some(offset) = UTC_HOURS.with(|hours| hours.borrow().get(hour)) {
        return millis + offset;
    }
    let local = utc_to_local_exact(millis);
    let start = hour * MILLIS_PER_HOUR;
    let offset_at = |at: i64| utc_to_local_exact(at) - at;
    let offset = offset_at(start);
    if offset == offset_at(start + MILLIS_PER_HOUR - 1) {
        UTC_HOURS.with(|hours| hours.borrow_mut().put(hour, offset));
    }
    local
}

fn utc_to_local_exact(millis: i64) -> i64 {
    use chrono::{Local, TimeZone as _};
    match Local.timestamp_millis_opt(millis) {
        chrono::LocalResult::Single(time) | chrono::LocalResult::Ambiguous(time, _) => {
            time.naive_local().and_utc().timestamp_millis()
        }
        chrono::LocalResult::None => millis,
    }
}

/// A local time, given as the milliseconds it would be if it were UTC, as the real time.
#[must_use]
pub fn local_to_utc(local_millis: i64) -> i64 {
    if !(-MAX_TIME..=MAX_TIME).contains(&local_millis) {
        return local_millis;
    }
    let hour = local_millis.div_euclid(MILLIS_PER_HOUR);
    if let Some(offset) = LOCAL_HOURS.with(|hours| hours.borrow().get(hour)) {
        return local_millis - offset;
    }
    let utc = local_to_utc_exact(local_millis);
    // Only a time which is there once (no hour the clocks skipped or went through twice) says the offset of its
    // hour.
    let start = hour * MILLIS_PER_HOUR;
    if let (Some(first), Some(last)) = (single_offset(start), single_offset(start + MILLIS_PER_HOUR - 1))
        && first == last
    {
        LOCAL_HOURS.with(|hours| hours.borrow_mut().put(hour, first));
    }
    utc
}

/// The offset of a local time which is there exactly once.
fn single_offset(local_millis: i64) -> Option<i64> {
    use chrono::{Local, TimeZone as _};
    let naive = chrono::DateTime::from_timestamp_millis(local_millis)?.naive_utc();
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(time) => Some(local_millis - time.timestamp_millis()),
        _ => None,
    }
}

fn local_to_utc_exact(local_millis: i64) -> i64 {
    use chrono::{Local, TimeZone as _};
    let Some(naive) = chrono::DateTime::from_timestamp_millis(local_millis).map(|time| time.naive_utc()) else {
        return local_millis;
    };
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(time) | chrono::LocalResult::Ambiguous(time, _) => time.timestamp_millis(),
        // An hour the clocks skipped : the offset of the hour before it counts.
        chrono::LocalResult::None => {
            let before = naive - chrono::Duration::hours(1);
            Local
                .from_local_datetime(&before)
                .earliest()
                .map_or(local_millis, |time| time.timestamp_millis() + 3_600_000)
        }
    }
}

#[cfg(test)]
mod parse_tests {
    use super::*;

    /// The offsets kept by the hour give what the rules of the time zone give, in whatever zone the tests run :
    /// `TZ=America/New_York`, `TZ=Australia/Lord_Howe` (its clocks move by half an hour) and `TZ=Europe/London`
    /// were checked too.
    #[test]
    fn the_offsets_kept_by_the_hour_are_the_ones_of_the_time_zone() {
        // 1965 to 2045, every 2 hours 3 minutes and 53 seconds, and every minute of days the clocks change.
        let mut times: Vec<i64> = (-157_766_400_000_i64..2_366_841_600_000).step_by(7_433_000).collect();
        for day in [1_710_028_800_000_i64, 1_730_592_000_000, 1_711_843_200_000, 1_729_987_200_000, 1_712_412_000_000] {
            times.extend((day - MILLIS_PER_DAY..day + MILLIS_PER_DAY).step_by(60_000));
        }
        for pass in 0..2 {
            for &time in &times {
                assert_eq!(local_to_utc(time), local_to_utc_exact(time), "local {time}, pass {pass}");
                assert_eq!(utc_to_local(time), utc_to_local_exact(time), "utc {time}, pass {pass}");
                assert_eq!(local_to_utc(time + 999), local_to_utc_exact(time + 999), "local {time} + 999");
            }
        }
    }

    const INDIA: i64 = 19_800_000; // +05:30

    fn parse_in_india(text: &str) -> Option<i64> {
        parse_with(text, |local| local - INDIA)
    }

    #[test]
    fn a_date_alone_is_utc() {
        assert_eq!(parse_in_india("2024-02-29"), Some(1_709_164_800_000));
        assert_eq!(parse_in_india("2024-02"), Some(1_706_745_600_000));
        assert_eq!(parse_in_india("2024"), Some(1_704_067_200_000));
        assert_eq!(parse_in_india("1969-12-31"), Some(-86_400_000));
    }

    #[test]
    fn a_time_without_a_zone_is_local() {
        assert_eq!(parse_in_india("2024-02-29T10:20:30"), Some(1_709_164_800_000 + 37_230_000 - INDIA));
        assert_eq!(parse_in_india("2024-02-29 10:20"), Some(1_709_164_800_000 + 37_200_000 - INDIA));
        assert_eq!(parse_in_india("2024-02-29T10:20:30.1239"), Some(1_709_164_800_000 + 37_230_123 - INDIA));
    }

    #[test]
    fn a_zone_is_taken_as_written() {
        assert_eq!(parse_in_india("2024-02-29T10:20:30Z"), Some(1_709_164_800_000 + 37_230_000));
        assert_eq!(parse_in_india("2024-02-29T10:20:30+05:30"), Some(1_709_164_800_000 + 37_230_000 - INDIA));
        assert_eq!(parse_in_india("2024-02-29T10:20:30-0100"), Some(1_709_164_800_000 + 37_230_000 + 3_600_000));
        assert_eq!(parse_in_india("2024-02-29T24:00:00Z"), Some(1_709_164_800_000 + 86_400_000));
    }

    #[test]
    fn what_is_not_a_date_is_invalid() {
        for text in [
            "",
            "abc",
            "2024-13-01",
            "2024-02-29T",
            "2024-02-29T10",
            "2024-02-29T10:61",
            "2024-02-29T10:20:30+5",
            "2024-02-29x",
            "24-02-29",
            "2024-02-29T10:20:30.Z",
            "2024-02-29T25:00",
        ] {
            assert_eq!(parse_in_india(text), None, "{text}");
        }
    }

    #[test]
    fn what_is_printed_is_read_back() {
        for millis in [0, 1_709_164_837_230, -86_400_001, 253_402_300_799_999] {
            assert_eq!(parse_in_india(&iso_string(millis).expect("a date")), Some(millis));
        }
    }
}
