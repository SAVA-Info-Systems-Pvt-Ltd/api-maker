//! Cron expressions as the `cron` package (4.4.0) of the Node.js backend reads them (`CronTime`) : the schedulers
//! of the accounts, the scheduler which removes old logs, and the checks of the admin panel.
//!
//! Five fields (minute to day of the week) or six (with the second first), the presets (`@daily`…), names of
//! months and days (`jan`, `sun`…), lists, ranges and steps. A day of the week 7 is Sunday.

use std::collections::BTreeSet;

/// The units of an expression, in their order : second, minute, hour, day of the month, month, day of the week.
const UNITS: [Unit; 6] = [Unit::Second, Unit::Minute, Unit::Hour, Unit::DayOfMonth, Unit::Month, Unit::DayOfWeek];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Second,
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
}

impl Unit {
    /// `CONSTRAINTS`
    fn bounds(self) -> (u64, u64) {
        match self {
            Self::Second | Self::Minute => (0, 59),
            Self::Hour => (0, 23),
            Self::DayOfMonth => (1, 31),
            Self::Month => (1, 12),
            Self::DayOfWeek => (0, 7),
        }
    }

    /// The name in the errors (`TIME_UNITS_MAP`).
    fn name(self) -> &'static str {
        match self {
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::DayOfMonth => "dayOfMonth",
            Self::Month => "month",
            Self::DayOfWeek => "dayOfWeek",
        }
    }

    /// `PARSE_DEFAULTS` : what a unit is when the expression does not name it.
    fn default_field(self) -> &'static str {
        if self == Self::Second { "0" } else { "*" }
    }
}

/// `PRESETS`
const PRESETS: [(&str, &str); 9] = [
    ("@yearly", "0 0 0 1 1 *"),
    ("@monthly", "0 0 0 1 * *"),
    ("@weekly", "0 0 0 * * 0"),
    ("@daily", "0 0 0 * * *"),
    ("@hourly", "0 0 * * * *"),
    ("@minutely", "0 * * * * *"),
    ("@secondly", "* * * * * *"),
    ("@weekdays", "0 0 0 * * 1-5"),
    ("@weekends", "0 0 0 * * 0,6"),
];

/// `ALIASES`
const ALIASES: [(&str, u8); 19] = [
    ("jan", 1),
    ("feb", 2),
    ("mar", 3),
    ("apr", 4),
    ("may", 5),
    ("jun", 6),
    ("jul", 7),
    ("aug", 8),
    ("sep", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
    ("sun", 0),
    ("mon", 1),
    ("tue", 2),
    ("wed", 3),
    ("thu", 4),
    ("fri", 5),
    ("sat", 6),
];

/// A parsed expression : the values of each unit at which it fires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronTime {
    second: BTreeSet<u32>,
    minute: BTreeSet<u32>,
    hour: BTreeSet<u32>,
    day_of_month: BTreeSet<u32>,
    month: BTreeSet<u32>,
    day_of_week: BTreeSet<u32>,
}

impl CronTime {
    /// Reads an expression (`CronTime._parse`).
    ///
    /// # Errors
    ///
    /// What `cron` throws for it, in its words (`Too few fields`, `Field (minute) has a step of zero`…).
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut source = source.to_lowercase();
        if let Some((_, preset)) = PRESETS.iter().find(|(name, _)| *name == source) {
            (*preset).clone_into(&mut source);
        }
        let source = with_aliases(&source)?;
        let units: Vec<&str> = source.split_whitespace().collect();
        if units.len() < UNITS.len() - 1 {
            return Err("Too few fields".to_owned());
        }
        if units.len() > UNITS.len() {
            return Err("Too many fields".to_owned());
        }
        let mut time = Self {
            second: BTreeSet::new(),
            minute: BTreeSet::new(),
            hour: BTreeSet::new(),
            day_of_month: BTreeSet::new(),
            month: BTreeSet::new(),
            day_of_week: BTreeSet::new(),
        };
        let missing = UNITS.len() - units.len();
        for (index, unit) in UNITS.into_iter().enumerate() {
            let field =
                index.checked_sub(missing).and_then(|at| units.get(at)).copied().unwrap_or(unit.default_field());
            let values = parse_field(field, unit)?;
            *time.set_mut(unit) = values;
        }
        Ok(time)
    }

    /// Whether `cron` takes the expression (`new CronJob(expression, …)` does not throw).
    #[must_use]
    pub fn is_valid(source: &str) -> bool {
        Self::parse(source).is_ok()
    }

    fn set(&self, unit: Unit) -> &BTreeSet<u32> {
        match unit {
            Unit::Second => &self.second,
            Unit::Minute => &self.minute,
            Unit::Hour => &self.hour,
            Unit::DayOfMonth => &self.day_of_month,
            Unit::Month => &self.month,
            Unit::DayOfWeek => &self.day_of_week,
        }
    }

    fn set_mut(&mut self, unit: Unit) -> &mut BTreeSet<u32> {
        match unit {
            Unit::Second => &mut self.second,
            Unit::Minute => &mut self.minute,
            Unit::Hour => &mut self.hour,
            Unit::DayOfMonth => &mut self.day_of_month,
            Unit::Month => &mut self.month,
            Unit::DayOfWeek => &mut self.day_of_week,
        }
    }

    /// Each unit as `cron` writes it (`CronTime.toJSON`) : `*` for all of its values, else the list of them.
    #[must_use]
    pub fn to_json(&self) -> Vec<String> {
        UNITS.iter().map(|unit| self.unit_text(*unit)).collect()
    }

    /// `_wcOrAll` : `*` when `_hasAll` says every value is there. `_hasAll` looks at the values from the lowest
    /// one up to before the highest (up to before 6 for the days of the week), as the package does.
    fn unit_text(&self, unit: Unit) -> String {
        let (low, high) = unit.bounds();
        let high = if unit == Unit::DayOfWeek { high - 1 } else { high };
        let values = self.set(unit);
        let all = (low..high).all(|value| u32::try_from(value).is_ok_and(|value| values.contains(&value)));
        if all {
            return "*".to_owned();
        }
        values.iter().map(u32::to_string).collect::<Vec<_>>().join(",")
    }
}

/// A time zone as Luxon reads its name (`Info.normalizeZone`) : the zone of the process (`local`, `system`,
/// `default`), a fixed offset (`utc`, `gmt`, `utc+5`, `utc-03:30`), or a zone of the time zone database, its name
/// in any case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// The zone of the process.
    System,
    /// Minutes ahead of UTC.
    Fixed(i64),
    /// A zone of the time zone database.
    Named(chrono_tz::Tz),
}

impl Zone {
    /// The zone of a name, `None` for one Luxon does not know (`Invalid timezone.`).
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        let lowered = name.to_lowercase();
        match lowered.as_str() {
            "default" | "local" | "system" => return Some(Self::System),
            "utc" | "gmt" => return Some(Self::Fixed(0)),
            _ => {}
        }
        if let Some(rest) = lowered.strip_prefix("utc") {
            // `/^utc(?:([+-]\d{1,2})(?::(\d{2}))?)?$/i`
            let (hours, minutes) = rest.split_once(':').map_or((rest, None), |(hours, minutes)| (hours, Some(minutes)));
            let sign_ok = hours.starts_with('+') || hours.starts_with('-');
            let digits = &hours.get(1..).unwrap_or_default();
            let hours_ok =
                sign_ok && (1..=2).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_digit());
            let minutes_ok =
                minutes.is_none_or(|minutes| minutes.len() == 2 && minutes.bytes().all(|byte| byte.is_ascii_digit()));
            if hours_ok && minutes_ok {
                let hour: i64 = hours.parse().unwrap_or(0);
                let minute: i64 = minutes.and_then(|minutes| minutes.parse().ok()).unwrap_or(0);
                let negative = hour < 0 || hours.starts_with('-');
                return Some(Self::Fixed(hour * 60 + if negative { -minute } else { minute }));
            }
        }
        chrono_tz::TZ_VARIANTS.iter().find(|zone| zone.name().eq_ignore_ascii_case(name)).copied().map(Self::Named)
    }

    /// Minutes the zone is ahead of UTC at a time (`zone.offset(ts)`).
    #[must_use]
    pub fn offset(self, millis: i64) -> i64 {
        match self {
            Self::Fixed(minutes) => minutes,
            Self::System => (am_value::js::date::utc_to_local(millis) - millis).div_euclid(60_000),
            Self::Named(zone) => {
                use chrono::{Offset as _, TimeZone as _};
                let Some(moment) = chrono::DateTime::from_timestamp_millis(millis) else { return 0 };
                i64::from(zone.offset_from_utc_datetime(&moment.naive_utc()).fix().local_minus_utc()).div_euclid(60)
            }
        }
    }

    /// The real time of a local time of the zone (`DateTime.fromObject(…, { zone })` : `objToTS` with the offset
    /// of now as the guess, then `fixOffset`). A local time the clocks skipped is moved on; one which is there
    /// twice is the one of the offset of now.
    fn real_time(self, local: i64, now: i64) -> (i64, i64) {
        // A time at the edge of what a number holds stays there : it is counted to the edge, not round it.
        let behind = |local: i64, minutes: i64| local.saturating_sub(minutes.saturating_mul(60_000));
        let guess = self.offset(now);
        let mut utc = behind(local, guess);
        let second = self.offset(utc);
        if guess == second {
            return (utc, guess);
        }
        utc = behind(utc, second - guess);
        let third = self.offset(utc);
        if second == third {
            return (utc, second);
        }
        (behind(local, second.min(third)), second.max(third))
    }

    /// The local time of a real time, as the milliseconds it would be in UTC.
    fn local(self, millis: i64) -> i64 {
        millis.saturating_add(self.offset(millis).saturating_mul(60_000))
    }
}

/// The fields of a time of UTC.
fn fields(millis: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp_millis(millis).map(|moment| moment.naive_utc()).unwrap_or_default()
}

/// The milliseconds of fields of UTC.
fn millis_of(fields: chrono::NaiveDateTime) -> i64 {
    fields.and_utc().timestamp_millis()
}

impl CronTime {
    /// The next time the expression fires after `start` in a zone (`CronTime.getNextDateFrom`), `now` being the
    /// time of the clock of Luxon. The search is done on the local time of the zone, then moved to the real time
    /// as the package does around the changes of the clocks.
    ///
    /// # Errors
    ///
    /// No time within eight years from now.
    pub fn next_from(&self, start: i64, zone: Zone, now: i64) -> Result<i64, String> {
        use chrono::{Datelike as _, Timelike as _};
        let wall = fields(zone.local(start)).with_nanosecond(0).unwrap_or_default();
        let first = millis_of(wall);
        let mut date = wall;
        // `DateTime.now().plus({ years: 8 })`, in the zone of the process.
        let latest = {
            let local_now = fields(Zone::System.local(now));
            let later = local_now.checked_add_months(chrono::Months::new(96)).unwrap_or(local_now);
            Zone::System.real_time(millis_of(later), now).0
        };
        let midnight = |day: chrono::NaiveDate| day.and_hms_opt(0, 0, 0).unwrap_or_default();
        let all = |set: &BTreeSet<u32>, count: usize| set.len() == count;
        loop {
            if millis_of(date) > latest {
                return Err("Something went wrong. No execution date was found in the next 8 years.".to_owned());
            }
            if !self.month.contains(&date.month()) && !all(&self.month, 12) {
                let next = date.date().checked_add_months(chrono::Months::new(1)).unwrap_or(date.date());
                date = midnight(next.with_day(1).unwrap_or(next));
                continue;
            }
            let day_in = self.day_of_month.contains(&date.day());
            let week_day_in = self.day_of_week.contains(&date.weekday().num_days_from_sunday());
            let (every_day, every_week_day) = (all(&self.day_of_month, 31), all(&self.day_of_week, 7));
            if (!day_in && !every_day && !(week_day_in && !every_week_day))
                || (!week_day_in && !every_week_day && !(day_in && !every_day))
            {
                date = midnight(date.date() + chrono::Days::new(1));
                continue;
            }
            if !self.hour.contains(&date.hour()) && !all(&self.hour, 24) {
                date = (date + chrono::TimeDelta::hours(1))
                    .with_minute(0)
                    .and_then(|date| date.with_second(0))
                    .unwrap_or(date);
                continue;
            }
            if !self.minute.contains(&date.minute()) && !all(&self.minute, 60) {
                date = (date + chrono::TimeDelta::minutes(1)).with_second(0).unwrap_or(date);
                continue;
            }
            if millis_of(date) == first || (!self.second.contains(&date.second()) && !all(&self.second, 60)) {
                date += chrono::TimeDelta::seconds(1);
                continue;
            }
            break;
        }
        let (expected_hour, expected_minute) = (date.hour(), date.minute());
        let (mut found, offset) = zone.real_time(millis_of(date), now);
        let local = fields(zone.local(found));
        let january = chrono::NaiveDate::from_ymd_opt(local.year(), 1, 1).map_or(0, |day| millis_of(midnight(day)));
        let standard = zone.real_time(january, now).1;
        if (expected_hour != local.hour() || expected_minute != local.minute()) && standard != offset {
            while zone.offset(found - 60_000) != standard {
                found -= 60_000;
            }
            return Ok(found);
        }
        let hour_of = |millis: i64| fields(zone.local(millis)).hour();
        let minute_of = |millis: i64| fields(zone.local(millis)).minute();
        let hour_before = found - 3_600_000;
        let two_hours_before = found - 7_200_000;
        if (hour_of(hour_before) == hour_of(found) || hour_of(two_hours_before) == hour_of(hour_before))
            && hour_before > start
        {
            found = hour_before;
        }
        let half_hour_before = found - 1_800_000;
        if (minute_of(half_hour_before) == minute_of(found) || minute_of(hour_before) == minute_of(half_hour_before))
            && half_hour_before > start
        {
            found = half_hour_before;
        }
        Ok(found)
    }
}

/// `source.replace(/[a-z]{1,3}/gi, …)` : every run of up to three letters is the number of a name, or an error.
fn with_aliases(source: &str) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let mut letters = String::new();
    let flush = |letters: &mut String, out: &mut String| -> Result<(), String> {
        while !letters.is_empty() {
            let take: String = letters.chars().take(3).collect();
            match ALIASES.iter().find(|(name, _)| *name == take) {
                Some((_, number)) => out.push_str(&number.to_string()),
                None => return Err(format!("Unknown alias: {take}")),
            }
            letters.drain(..take.len());
        }
        Ok(())
    };
    for letter in source.chars() {
        if letter.is_ascii_alphabetic() {
            letters.push(letter);
        } else {
            flush(&mut letters, &mut out)?;
            out.push(letter);
        }
    }
    flush(&mut letters, &mut out)?;
    Ok(out)
}

/// `_parseField` : the values of one unit.
fn parse_field(value: &str, unit: Unit) -> Result<BTreeSet<u32>, String> {
    let (low, high) = unit.bounds();
    for field in value.split(',') {
        if field.find('*').is_some_and(|at| at != 0) {
            return Err(format!("Field ({field}) has an invalid wildcard expression"));
        }
    }
    let value = value.replace('*', &format!("{low}-{high}"));
    let mut values: BTreeSet<u64> = BTreeSet::new();
    for range in value.split(',') {
        let Some((lower, upper, step)) = range_of(range) else {
            return Err(format!("Field ({}) cannot be parsed", unit.name()));
        };
        let was_step_defined = step.is_some();
        let step = step.unwrap_or(1);
        if step == 0 {
            return Err(format!("Field ({}) has a step of zero", unit.name()));
        }
        if upper.is_some_and(|upper| lower > upper) {
            return Err(format!("Field ({}) has an invalid range", unit.name()));
        }
        let out_of_range = lower < low || upper.is_some_and(|upper| upper > high) || (upper.is_none() && lower > high);
        if out_of_range {
            return Err(format!("Field value ({value}) is out of range"));
        }
        let lower = lower.clamp(low, high);
        let upper = match upper {
            Some(upper) => upper.min(high),
            None if was_step_defined => high,
            None => lower,
        };
        let mut pointer = lower;
        loop {
            values.insert(pointer);
            pointer = pointer.saturating_add(step);
            if pointer > upper {
                break;
            }
        }
        if unit == Unit::DayOfWeek {
            if !values.contains(&0) && values.contains(&7) {
                values.insert(0);
            }
            values.remove(&7);
        }
    }
    Ok(values.into_iter().filter_map(|value| u32::try_from(value).ok()).collect())
}

/// `/^(\d+)(?:-(\d+))?(?:\/(\d+))?$/` : the first number, the second, the step. A number too large for a double is
/// as large as it gets.
fn range_of(range: &str) -> Option<(u64, Option<u64>, Option<u64>)> {
    let digits = |text: &str| -> Option<u64> {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse::<u64>().unwrap_or(u64::MAX))
    };
    let (body, step) = match range.split_once('/') {
        Some((body, step)) => (body, Some(digits(step)?)),
        None => (range, None),
    };
    let (lower, upper) = match body.split_once('-') {
        Some((lower, upper)) => (digits(lower)?, Some(digits(upper)?)),
        None => (digits(body)?, None),
    };
    Some((lower, upper, step))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The next runs the package gives (`tests/data/cron/next.json`, recorded with `cron` 4.4.0 and Luxon 3.7.2).
    #[test]
    fn next_runs_are_the_ones_of_the_cron_package() {
        let text = std::fs::read_to_string(format!("{}/tests/data/cron/next.json", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_default();
        let cases: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let cases = cases.as_array().cloned().unwrap_or_default();
        assert!(cases.len() > 1000);
        let millis = |text: &str| am_value::js::date::parse(text).unwrap_or(0);
        let mut failed = Vec::new();
        for case in &cases {
            let expression = case["expression"].as_str().unwrap_or_default();
            let zone_name = case["zone"].as_str().unwrap_or_default();
            let made: Result<Vec<i64>, String> = (|| {
                let time = CronTime::parse(expression)?;
                let zone = Zone::of(zone_name).ok_or_else(|| "Invalid timezone.".to_owned())?;
                let now = millis(case["now"].as_str().unwrap_or_default());
                let mut cursor = millis(case["start"].as_str().unwrap_or_default());
                let mut runs = Vec::new();
                for _ in 0..5 {
                    cursor = time.next_from(cursor, zone, now)?;
                    runs.push(cursor);
                }
                Ok(runs)
            })();
            let wanted: Result<Vec<i64>, String> = match case.get("runs") {
                Some(runs) => Ok(runs
                    .as_array()
                    .map(|runs| runs.iter().filter_map(serde_json::Value::as_i64).collect())
                    .unwrap_or_default()),
                None => Err(case["error"].as_str().unwrap_or_default().to_owned()),
            };
            if made != wanted {
                failed.push(format!(
                    "{expression} | {zone_name} | {} | now {} : wanted {wanted:?}, made {made:?}",
                    case["start"], case["now"]
                ));
            }
        }
        assert!(
            failed.is_empty(),
            "{} of {} differ :\n{}",
            failed.len(),
            cases.len(),
            failed.iter().take(10).cloned().collect::<Vec<_>>().join("\n")
        );
    }

    /// What the package says of each expression (`tests/data/cron/parse.json`, from `new CronTime(expression)`).
    #[test]
    fn expressions_are_read_as_the_cron_package_reads_them() {
        let text = std::fs::read_to_string(format!("{}/tests/data/cron/parse.json", env!("CARGO_MANIFEST_DIR")))
            .unwrap_or_default();
        let cases: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let cases = cases.as_array().cloned().unwrap_or_default();
        assert!(cases.len() > 60);
        for case in cases {
            let expression = case["expr"].as_str().unwrap_or_default();
            match CronTime::parse(expression) {
                Ok(time) => {
                    assert_eq!(case["valid"], true, "{expression:?} is refused by the package : {}", case["error"]);
                    let parsed: Vec<String> = case["parsed"]
                        .as_array()
                        .map(|items| items.iter().map(|item| item.as_str().unwrap_or_default().to_owned()).collect())
                        .unwrap_or_default();
                    assert_eq!(time.to_json(), parsed, "{expression:?}");
                }
                Err(error) => {
                    assert_eq!(case["valid"], false, "{expression:?} is taken by the package");
                    assert_eq!(error, case["error"].as_str().unwrap_or_default(), "{expression:?}");
                }
            }
        }
    }
}
