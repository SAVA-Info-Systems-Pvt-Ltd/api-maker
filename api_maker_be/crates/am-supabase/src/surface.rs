//! What API Maker does with each thing of Supabase : the lists of `surface/`, which a person reads and changes, and which the report
//! of an import, `doctor` and the admin panel tell. What a project asks for and API Maker does not do is named, never
//! left out in silence.

use std::sync::LazyLock;

use serde::Serialize;
use serde_json::Value as Json;
use toml::{Table, Value};

/// What is done with a thing of Supabase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// It does what it does on Supabase.
    Same,
    /// It is for Supabase's own programs on a developer's machine : no app sees a difference.
    Local,
    /// It is done in another way, on purpose.
    Different,
    /// API Maker has no such thing.
    Absent,
    /// Nobody said what is done with it : a new thing of Supabase, or a name which is written wrong.
    Unknown,
}

impl State {
    /// The state a list names.
    fn of(word: &str) -> Option<Self> {
        Some(match word {
            "same" => Self::Same,
            "local" => Self::Local,
            "different" => Self::Different,
            "absent" => Self::Absent,
            _ => return None,
        })
    }

    /// Whether an app sees that it is not Supabase.
    #[must_use]
    pub const fn is_missed(self) -> bool {
        matches!(self, Self::Different | Self::Absent | Self::Unknown)
    }
}

/// A line of a list : a setting, and what is done with it.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Its name ; `*` stands for any name, at the end for all what is below.
    pub name: &'static str,
    /// The value it has when nobody sets it.
    pub default: Option<Json>,
    /// What is done with it.
    pub state: State,
    /// Why, or what happens instead.
    pub said: &'static str,
}

/// Every setting of Supabase (`surface/settings.txt`).
static SETTINGS: LazyLock<Vec<Entry>> = LazyLock::new(|| entries(include_str!("../surface/settings.txt")));

/// The settings of API Maker itself (`surface/own_settings.txt`).
static OWN: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| lines(include_str!("../surface/own_settings.txt")).collect());

/// The lines of a list which say something.
fn lines(text: &'static str) -> impl Iterator<Item = &'static str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn entries(text: &'static str) -> Vec<Entry> {
    lines(text)
        .filter_map(|line| {
            let mut parts = line.splitn(3, " | ");
            let named = parts.next()?;
            let (name, default) = named.split_once(" = ").unwrap_or((named, ""));
            Some(Entry {
                name: name.trim(),
                default: serde_json::from_str(default).ok(),
                state: State::of(parts.next()?.trim())?,
                said: parts.next().unwrap_or_default().trim(),
            })
        })
        .collect()
}

/// Whether a name is one of a pattern : `*` is one name, at the end one or more.
fn is_of(pattern: &str, name: &str) -> bool {
    let (mut pattern, mut name) = (pattern.split('.').peekable(), name.split('.'));
    loop {
        match (pattern.next(), name.next()) {
            (None, None) => return true,
            (Some("*"), Some(_)) if pattern.peek().is_none() => return true,
            (Some("*"), Some(_)) => {}
            (Some(wanted), Some(found)) if wanted == found => {}
            _ => return false,
        }
    }
}

/// The settings of Supabase which have one name.
pub fn settings() -> impl Iterator<Item = &'static Entry> {
    SETTINGS.iter().filter(|entry| !entry.name.contains(['*', '$']))
}

/// The line which speaks of a setting of Supabase : the one of its name, else the one which says the most of it.
#[must_use]
pub fn setting(name: &str) -> Option<&'static Entry> {
    let stars = |entry: &&Entry| entry.name.matches('*').count();
    let length = |entry: &Entry| entry.name.split('.').count();
    SETTINGS
        .iter()
        .filter(|entry| is_of(entry.name, name))
        .min_by_key(|entry| (stars(entry), usize::MAX - length(entry)))
}

/// Settings of a project which are not followed as on Supabase, with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Missed {
    /// Their names (`auth.sms.twilio.account_sid`).
    pub settings: Vec<String>,
    /// What is done with them.
    pub state: State,
    /// What happens instead.
    pub said: String,
}

/// What the settings of a project ask for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    /// How many settings which say something else than Supabase's defaults are followed.
    pub followed: usize,
    /// The ones which are not.
    pub missed: Vec<Missed>,
}

/// What is said of a setting nobody knows.
const UNKNOWN: &str = "API Maker does not know this setting : it does nothing. Is its name written right ?";

/// What the settings of a file ask for. A setting which has the value it has anyway asks for nothing, nor does one of a section
/// which is off (`enabled = false`), nor one of API Maker itself, in whichever of the two files it is written.
#[must_use]
pub fn asked_by(settings: &Table) -> Asked {
    let mut asked = Asked::default();
    let mut found = Vec::new();
    flatten("", settings, &mut found);
    for (name, value) in &found {
        if is_off(settings, name) || OWN.iter().any(|known| is_of(known, name)) {
            continue;
        }
        let (state, said) = match setting(name) {
            Some(entry) => {
                let is_default = entry.default.as_ref().map_or_else(|| is_empty(value), |default| says(value, default));
                if entry.state == State::Local || is_default {
                    continue;
                }
                (entry.state, entry.said)
            }
            None => (State::Unknown, UNKNOWN),
        };
        if state == State::Same {
            asked.followed += 1;
            continue;
        }
        match asked.missed.iter_mut().find(|missed| missed.state == state && missed.said == said) {
            Some(missed) => missed.settings.push(name.clone()),
            None => {
                asked.missed.push(Missed { settings: vec![name.clone()], state, said: said.to_owned() });
            }
        }
    }
    asked
}

/// The settings of a table, each with its whole name.
fn flatten<'a>(above: &str, table: &'a Table, found: &mut Vec<(String, &'a Value)>) {
    for (name, value) in table {
        let name = if above.is_empty() { name.clone() } else { format!("{above}.{name}") };
        match value {
            Value::Table(below) => flatten(&name, below, found),
            value => found.push((name, value)),
        }
    }
}

/// Whether a setting is of a section which is off : one which has to be turned on (`enabled`, false by default), and was not.
fn is_off(settings: &Table, name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    let is_on = |name: &str| crate::config::get(settings, name).and_then(crate::config::yes_or_no) == Some(true);
    // (Where a hook sends the SMS, no provider of the settings is asked, on Supabase either.)
    let is_provider = matches!(parts[..], ["auth", "sms", _, _, ..]) && parts[2] != "test_otp";
    if is_provider && is_on("auth.hook.send_sms.enabled") {
        return true;
    }
    (1..parts.len()).any(|length| {
        let switch = format!("{}.enabled", parts[..length].join("."));
        let has_to_be_turned_on = setting(&switch).is_some_and(|entry| entry.default == Some(Json::Bool(false)));
        // (Older files turn the phones on with `enable_signup` alone.)
        let by_sign_up = || switch == "auth.sms.enabled" && is_on("auth.sms.enable_signup");
        switch != name && has_to_be_turned_on && !is_on(&switch) && !by_sign_up()
    })
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::String(text) => text.is_empty(),
        Value::Array(listed) => listed.is_empty(),
        _ => false,
    }
}

/// Whether a value says what the default says.
fn says(value: &Value, default: &Json) -> bool {
    match (value, default) {
        (Value::Boolean(value), Json::Bool(default)) => value == default,
        (Value::Integer(value), Json::Number(default)) => default.as_i64() == Some(*value),
        (Value::Float(value), Json::Number(default)) => default.as_f64() == Some(*value),
        (Value::String(value), Json::String(default)) => value == default,
        (Value::Array(value), Json::Array(default)) => {
            value.len() == default.len() && value.iter().zip(default).all(|(value, default)| says(value, default))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_of_the_lists_is_read() {
        assert_eq!(SETTINGS.len(), lines(include_str!("../surface/settings.txt")).count());
        for entry in SETTINGS.iter() {
            assert_ne!(entry.state, State::Unknown);
            // Who finds that something is not followed is told why.
            assert!(entry.state == State::Same || !entry.said.is_empty(), "{}", entry.name);
            assert_eq!(SETTINGS.iter().filter(|other| other.name == entry.name).count(), 1, "{} twice", entry.name);
            assert!(!OWN.contains(&entry.name), "{} is Supabase's, and API Maker's own", entry.name);
        }
    }

    #[test]
    fn a_name_is_found_by_the_line_which_says_the_most_of_it() {
        assert_eq!(setting("auth.site_url").map(|entry| entry.state), Some(State::Same));
        assert_eq!(setting("auth.sms.twilio.enabled").map(|entry| entry.state), Some(State::Different));
        assert_eq!(setting("auth.web3.solana.enabled").map(|entry| entry.state), Some(State::Absent));
        assert_eq!(setting("local.services.auth.version").map(|entry| entry.state), Some(State::Local));
        assert_eq!(setting("functions.hello.verify_jwt").map(|entry| entry.name), Some("functions.*.verify_jwt"));
        assert_eq!(setting("db.vault.key").map(|entry| entry.state), Some(State::Same));
        assert_eq!(setting("auth.site_urll"), None);
        assert_eq!(setting("functions.hello.verify"), None);
        assert_eq!(setting("auth"), None);
    }

    fn asked(text: &str) -> (usize, Vec<(String, State)>) {
        let asked = asked_by(&text.parse::<Table>().expect("settings"));
        (asked.followed, asked.missed.into_iter().map(|missed| (missed.settings.join(" "), missed.state)).collect())
    }

    #[test]
    fn what_is_not_followed_is_named_once_and_what_asks_for_nothing_is_not() {
        // What `supabase init` writes says what is so anyway.
        assert_eq!(
            asked("[api]\nenabled = true\nport = 54321\nmax_rows = 1000\n[db]\nmajor_version = 17\n"),
            (0, vec![])
        );
        let text = "[auth]\nsite_url = \"https://a.example\"\nnew_thing = 1\n[auth.rate_limit]\nemail_sent = 100\n\
                    [auth.web3.solana]\nenabled = true\n[auth.sms]\nenable_signup = true\n[auth.sms.twilio]\nenabled = true\naccount_sid = \"AC1\"\n";
        let (followed, missed) = asked(text);
        assert_eq!(followed, 2);
        let named = |name: &str, state: State| missed.contains(&(name.to_owned(), state));
        assert!(named("auth.new_thing", State::Unknown), "{missed:?}");
        assert!(named("auth.rate_limit.email_sent", State::Different), "{missed:?}");
        assert!(named("auth.web3.solana.enabled", State::Absent), "{missed:?}");
        assert!(named("auth.sms.twilio.account_sid auth.sms.twilio.enabled", State::Different), "{missed:?}");
        assert_eq!(missed.len(), 4);
    }

    #[test]
    fn a_section_which_is_off_asks_for_nothing() {
        let off = "[auth.sms.twilio]\nenabled = false\naccount_sid = \"AC1\"\n[db.pooler]\nport = 1234\n[storage.analytics]\nmax_tables = 3\n";
        assert_eq!(asked(off), (0, vec![]));
        let hooked = "[auth.hook.send_sms]\nenabled = true\n[auth.sms]\nenabled = true\n[auth.sms.twilio]\nenabled = true\naccount_sid = \"AC1\"\n";
        assert_eq!(asked(hooked), (2, vec![]), "a hook sends the SMS");
        // `auth.enabled = false` turns nothing off : what is set below it counts.
        let (followed, missed) = asked("[auth]\nenabled = false\nsite_url = \"https://a.example\"\n");
        assert_eq!((followed, missed), (1, vec![("auth.enabled".to_owned(), State::Different)]));
    }

    #[test]
    fn the_settings_of_api_maker_are_known_too() {
        assert_eq!(asked("[project]\nname = \"a\"\n[mail]\nport = 1025\n[db.docker]\nport = 5\n"), (0, vec![]));
        assert_eq!(asked("[policies]\nmodus = \"native\"\n").1, [("policies.modus".to_owned(), State::Unknown)]);
    }
}
