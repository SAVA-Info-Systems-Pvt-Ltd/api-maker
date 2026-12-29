//! What a call asks for besides its request : how its answer is read, where a file it downloads goes, how often it
//! is tried, what happens when it fails.
//!
//! The validation of a call (`CallApiFromBackend`) is the one of the Node.js backend, and knows the keys that
//! backend knows. The keys which came since are checked here, with messages of the same kind.

use am_value::js::value::{as_number, is_nullish, is_truthy, to_text};
use bson::{Bson, Document};

use crate::error::{Outcome, Thrown};

/// The most bytes of an answer which is kept in memory, when the call names no other limit (`maxResponseSize`).
pub(super) const MOST_ANSWER: u64 = 64 * 1024 * 1024;
/// The most bytes of an answer which is written to a file, when the call names no other limit.
pub(super) const MOST_SAVED: u64 = 2 * 1024 * 1024 * 1024;
/// The redirects which are followed when a call says that they are, and not how many.
const REDIRECTS: u32 = 10;
/// The most redirects a call can ask for.
const MOST_REDIRECTS: u32 = 50;
/// The most tries after the first one a call can ask for.
const MOST_RETRIES: u32 = 10;
/// The statuses which are tried again when a call asks for tries, and not for which statuses : the server did not
/// get to the request (408, 429), or something on the way to it failed (500, 502, 503, 504).
const RETRIED: [i32; 6] = [408, 429, 500, 502, 503, 504];

/// How the body of an answer is given (`responseType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reads {
    /// JSON when it is JSON, else the text it is, and bytes when it is no text.
    Auto,
    /// JSON : anything else is an error.
    Json,
    /// The text it is, whatever it holds.
    Text,
    /// Its bytes, as Base64 text.
    Base64,
    /// Its bytes : a `Buffer` for JavaScript, Base64 text where JSON carries them.
    Buffer,
}

/// A file a call downloads (`download`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct Download {
    /// Where the file goes, in the folder of the uploads : a place of its own when the call names none.
    pub(super) path: Option<String>,
    /// The name of the file, for the one it is sent on to : the name the server gives it when the call names none.
    pub(super) name: Option<String>,
}

/// When a call which failed is tried again (`retry`).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Retry {
    /// How many times, after the first one.
    pub(super) count: u32,
    /// The milliseconds before the second try.
    pub(super) delay: u64,
    /// What the wait is multiplied by, from one try to the next.
    pub(super) factor: f64,
    /// The longest wait, in milliseconds.
    pub(super) max_delay: u64,
    /// The statuses which are tried again.
    pub(super) statuses: Vec<i32>,
    /// A request which got no answer at all is tried again.
    pub(super) unanswered: bool,
}

impl Retry {
    /// How long the try after try number `tried` (counted from 1) waits, in milliseconds : what the server asks
    /// for (`Retry-After`, in seconds) when it says so, else the wait of the call, longer each time. `None` when
    /// no try is left.
    pub(super) fn wait(&self, tried: u32, asked_by_server: Option<u64>) -> Option<u64> {
        if tried > self.count {
            return None;
        }
        let times = self.factor.powi(i32::try_from(tried.saturating_sub(1)).unwrap_or(i32::MAX));
        #[expect(clippy::cast_precision_loss, reason = "waits of milliseconds, far below 2^53")]
        let (wait, longest) = (self.delay as f64 * times, self.max_delay as f64);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a wait which is not negative, and not longer than the longest one"
        )]
        let own = if wait.is_finite() && wait >= 0.0 { wait.min(longest) as u64 } else { self.max_delay };
        Some(asked_by_server.map_or(own, |seconds| seconds.saturating_mul(1000)).min(self.max_delay))
    }
}

/// What a call asks for besides its request.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Wishes {
    pub(super) reads: Reads,
    pub(super) download: Option<Download>,
    /// How many redirects are followed : none when it is 0.
    pub(super) redirects: u32,
    pub(super) retry: Option<Retry>,
    /// An answer whose status says an error (400 and above) is thrown (`throwOnError`).
    pub(super) throws: bool,
    /// The call may fail : what it fails with is its answer, and the calls after it run (`allowFailure`).
    pub(super) may_fail: bool,
    /// The most bytes of the answer.
    pub(super) most: u64,
    /// The address, and each one a redirect leads to, has to be on the internet (`onlyPublicAddresses`) : somebody typed it.
    pub(super) only_public: bool,
}

impl Wishes {
    /// What the call asks for.
    ///
    /// # Errors
    ///
    /// The keys which hold what they can not hold, each with its message, as a bad request.
    pub(super) fn of(call: &Document) -> Outcome<Self> {
        let mut wrong: Vec<String> = Vec::new();
        let given = |name: &str| call.get(name).filter(|value| !is_nullish(value));

        let reads = match given("responseType") {
            None => Reads::Auto,
            Some(Bson::String(kind)) => match kind.as_str() {
                "auto" => Reads::Auto,
                "json" => Reads::Json,
                "text" => Reads::Text,
                "base64" => Reads::Base64,
                "buffer" => Reads::Buffer,
                _ => {
                    wrong.push(one_of("responseType", &["auto", "json", "text", "base64", "buffer"]));
                    Reads::Auto
                }
            },
            Some(_) => {
                wrong.push(one_of("responseType", &["auto", "json", "text", "base64", "buffer"]));
                Reads::Auto
            }
        };

        let download = match given("download") {
            None | Some(Bson::Boolean(false)) => None,
            Some(Bson::Boolean(true)) => Some(Download::default()),
            Some(Bson::String(path)) if !path.is_empty() => Some(Download { path: Some(path.clone()), name: None }),
            Some(Bson::Document(asked)) => {
                let text =
                    |name: &str, wrong: &mut Vec<String>| match asked.get(name).filter(|value| !is_nullish(value)) {
                        None => None,
                        Some(Bson::String(text)) if !text.is_empty() => Some(text.clone()),
                        Some(_) => {
                            wrong.push(format!("Please provide download.{name} as string."));
                            None
                        }
                    };
                Some(Download { path: text("path", &mut wrong), name: text("fileName", &mut wrong) })
            }
            Some(_) => {
                wrong.push("Please provide download as boolean, string or object.".to_owned());
                None
            }
        };
        if let Some(name) = download.as_ref().and_then(|download| download.name.as_deref())
            && name.contains(['/', '\\'])
        {
            wrong.push("Please provide download.fileName as the name of a file, without a folder.".to_owned());
        }

        // A file which is downloaded is found where its address leads : its redirects are followed, unless the
        // call says that they are not.
        let redirects = match given("followRedirects") {
            None => {
                if download.is_some() {
                    REDIRECTS
                } else {
                    0
                }
            }
            Some(Bson::Boolean(follows)) => {
                if *follows {
                    REDIRECTS
                } else {
                    0
                }
            }
            Some(other) => match whole(other).and_then(|count| u32::try_from(count).ok()) {
                Some(count) if count <= MOST_REDIRECTS => count,
                _ => {
                    wrong.push(format!(
                        "Please provide followRedirects as boolean, or as the number of redirects to follow : 0 to {MOST_REDIRECTS}."
                    ));
                    0
                }
            },
        };

        let retry = match given("retry") {
            None | Some(Bson::Boolean(false)) => None,
            Some(Bson::Document(asked)) => retry_of(asked, &mut wrong),
            Some(other) => match whole(other).and_then(|count| u32::try_from(count).ok()) {
                Some(0) => None,
                Some(count) if count <= MOST_RETRIES => retry_of(&bson::doc! { "count": count }, &mut wrong),
                _ => {
                    wrong.push(format!(
                        "Please provide retry as the number of tries after the first one (1 to {MOST_RETRIES}), or as object."
                    ));
                    None
                }
            },
        };

        let mut flag = |name: &str| match given(name) {
            None => false,
            Some(Bson::Boolean(flag)) => *flag,
            Some(_) => {
                wrong.push(format!("Please provide {name} as boolean."));
                false
            }
        };
        let throws = flag("throwOnError");
        let may_fail = flag("allowFailure");
        let only_public = flag("onlyPublicAddresses");

        let most = match given("maxResponseSize") {
            None => {
                if download.is_some() {
                    MOST_SAVED
                } else {
                    MOST_ANSWER
                }
            }
            Some(other) => match whole(other).and_then(|bytes| u64::try_from(bytes).ok()).filter(|bytes| *bytes > 0) {
                Some(bytes) => bytes,
                None => {
                    wrong.push("Please provide maxResponseSize as positive number of bytes.".to_owned());
                    MOST_ANSWER
                }
            },
        };

        if wrong.is_empty() {
            Ok(Self { reads, download, redirects, retry, throws, may_fail, most, only_public })
        } else {
            Err(Thrown::validation(wrong))
        }
    }
}

/// The tries a call asks for with an object : `{ count, delay, factor, maxDelay, statusCodes, onNetworkError }`.
fn retry_of(asked: &Document, wrong: &mut Vec<String>) -> Option<Retry> {
    let given = |name: &str| asked.get(name).filter(|value| !is_nullish(value));
    let mut number = |name: &str, default: u64, most: u64| match given(name) {
        None => default,
        Some(value) => {
            match whole(value).and_then(|number| u64::try_from(number).ok()).filter(|number| *number <= most) {
                Some(number) => number,
                None => {
                    wrong.push(format!("Please provide retry.{name} as number from 0 to {most}."));
                    default
                }
            }
        }
    };
    let count = u32::try_from(number("count", 3, u64::from(MOST_RETRIES))).unwrap_or(MOST_RETRIES);
    let delay = number("delay", 300, 600_000);
    let max_delay = number("maxDelay", 30_000, 600_000);
    let factor = match given("factor") {
        None => 2.0,
        Some(value) => match as_number(value).filter(|factor| factor.is_finite() && (1.0..=10.0).contains(factor)) {
            Some(factor) => factor,
            None => {
                wrong.push("Please provide retry.factor as number from 1 to 10.".to_owned());
                2.0
            }
        },
    };
    let statuses = match given("statusCodes") {
        None => RETRIED.to_vec(),
        Some(Bson::Array(codes)) => {
            let read: Option<Vec<i32>> = codes
                .iter()
                .map(|code| {
                    whole(code).and_then(|code| i32::try_from(code).ok()).filter(|code| (100..600).contains(code))
                })
                .collect();
            read.unwrap_or_else(|| {
                wrong.push("Please provide retry.statusCodes as array of HTTP status codes.".to_owned());
                Vec::new()
            })
        }
        Some(_) => {
            wrong.push("Please provide retry.statusCodes as array of HTTP status codes.".to_owned());
            Vec::new()
        }
    };
    let unanswered = match given("onNetworkError") {
        None => true,
        Some(Bson::Boolean(flag)) => *flag,
        Some(_) => {
            wrong.push("Please provide retry.onNetworkError as boolean.".to_owned());
            true
        }
    };
    (count > 0).then_some(Retry { count, delay, factor, max_delay, statuses, unanswered })
}

/// A number without a part after its point, as the whole number it is.
fn whole(value: &Bson) -> Option<i64> {
    let number = as_number(value).filter(|number| number.fract() == 0.0 && number.abs() < 9.0e15)?;
    #[expect(clippy::cast_possible_truncation, reason = "a number without a part after its point, far below 2^63")]
    let whole = number as i64;
    Some(whole)
}

/// The message for a key which holds none of the values it can hold, in the words of the validation of `method`.
pub(super) fn one_of(name: &str, allowed: &[&str]) -> String {
    format!("Invalid value for {name}. Allowed values are [{}].", allowed.join(", "))
}

/// A key of a call which has to be a text, as that text : nothing for a key which is not given.
///
/// # Errors
///
/// A bad request, for a key which holds something else.
pub(super) fn text_of(holder: &Document, name: &str, shown: &str) -> Outcome<Option<String>> {
    match holder.get(name).filter(|value| !is_nullish(value)) {
        None => Ok(None),
        Some(Bson::String(text)) => Ok(Some(text.clone())),
        // A number is the text it prints as : a key, a password.
        Some(value @ (Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_))) => Ok(Some(to_text(value))),
        Some(_) => Err(Thrown::validation(vec![format!("Please provide {shown} as string.")])),
    }
}

/// Whether a key of a call is given and holds something (`!!value`).
pub(super) fn has(holder: &Document, name: &str) -> bool {
    holder.get(name).is_some_and(is_truthy)
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn messages(call: &Document) -> Vec<String> {
        match Wishes::of(call) {
            Err(Thrown::Errors(errors)) => {
                errors.iter().map(|error| error.get_str("message").unwrap_or_default().to_owned()).collect()
            }
            other => panic!("errors, not {other:?}"),
        }
    }

    #[test]
    fn a_call_which_asks_for_nothing_is_read_as_it_always_was() {
        let wishes = Wishes::of(&doc! { "url": "http://one/x", "method": "POST", "body": {} }).expect("wishes");
        assert_eq!(
            wishes,
            Wishes {
                reads: Reads::Auto,
                download: None,
                redirects: 0,
                retry: None,
                throws: false,
                may_fail: false,
                most: MOST_ANSWER,
                only_public: false,
            }
        );
        // What is `null` is not given.
        let nulls = doc! { "responseType": null, "download": null, "retry": null, "followRedirects": null, "throwOnError": null, "maxResponseSize": null };
        assert_eq!(Wishes::of(&nulls).expect("wishes"), wishes);
    }

    #[test]
    fn what_a_call_asks_for_is_read() {
        let wishes = Wishes::of(&doc! {
            "responseType": "buffer", "followRedirects": 3, "retry": 2, "throwOnError": true, "allowFailure": true,
            "maxResponseSize": 1024, "onlyPublicAddresses": true,
        })
        .expect("wishes");
        assert_eq!(
            (wishes.reads, wishes.redirects, wishes.throws, wishes.may_fail, wishes.most, wishes.only_public),
            (Reads::Buffer, 3, true, true, 1024, true)
        );
        assert_eq!(
            wishes.retry,
            Some(Retry {
                count: 2,
                delay: 300,
                factor: 2.0,
                max_delay: 30_000,
                statuses: RETRIED.to_vec(),
                unanswered: true
            })
        );
        for (kind, reads) in
            [("auto", Reads::Auto), ("json", Reads::Json), ("text", Reads::Text), ("base64", Reads::Base64)]
        {
            assert_eq!(Wishes::of(&doc! { "responseType": kind }).expect("wishes").reads, reads);
        }
        assert_eq!(Wishes::of(&doc! { "followRedirects": true }).expect("wishes").redirects, 10);
        assert_eq!(Wishes::of(&doc! { "followRedirects": false, "download": true }).expect("wishes").redirects, 0);
        // A number of JavaScript is a double : 2.0 is 2.
        assert_eq!(Wishes::of(&doc! { "retry": 2.0 }).expect("wishes").retry.map(|retry| retry.count), Some(2));
        assert_eq!(Wishes::of(&doc! { "retry": 0 }).expect("wishes").retry, None);
        assert_eq!(Wishes::of(&doc! { "retry": false }).expect("wishes").retry, None);
        let retry = Wishes::of(&doc! { "retry": { "count": 5, "delay": 10, "factor": 3, "maxDelay": 50, "statusCodes": [503], "onNetworkError": false } })
            .expect("wishes")
            .retry
            .expect("tries");
        assert_eq!(
            retry,
            Retry { count: 5, delay: 10, factor: 3.0, max_delay: 50, statuses: vec![503], unanswered: false }
        );
        assert_eq!(Wishes::of(&doc! { "retry": { "count": 0 } }).expect("wishes").retry, None);
    }

    #[test]
    fn a_download_says_where_its_file_goes_and_follows_redirects() {
        let wishes = Wishes::of(&doc! { "download": true }).expect("wishes");
        assert_eq!((wishes.download, wishes.redirects, wishes.most), (Some(Download::default()), 10, MOST_SAVED));
        let wishes = Wishes::of(&doc! { "download": "reports/a.pdf" }).expect("wishes");
        assert_eq!(wishes.download, Some(Download { path: Some("reports/a.pdf".to_owned()), name: None }));
        let wishes =
            Wishes::of(&doc! { "download": { "path": "a.bin", "fileName": "report.pdf" }, "maxResponseSize": 10 })
                .expect("wishes");
        assert_eq!(
            wishes.download,
            Some(Download { path: Some("a.bin".to_owned()), name: Some("report.pdf".to_owned()) })
        );
        assert_eq!(wishes.most, 10);
        assert_eq!(Wishes::of(&doc! { "download": false }).expect("wishes").download, None);
        assert_eq!(Wishes::of(&doc! { "download": {} }).expect("wishes").download, Some(Download::default()));
    }

    #[test]
    fn the_wait_before_a_try_grows_and_follows_what_the_server_asks_for() {
        let retry = Retry { count: 3, delay: 100, factor: 2.0, max_delay: 350, statuses: Vec::new(), unanswered: true };
        assert_eq!(retry.wait(1, None), Some(100));
        assert_eq!(retry.wait(2, None), Some(200));
        assert_eq!(retry.wait(3, None), Some(350), "never longer than the longest wait");
        assert_eq!(retry.wait(4, None), None, "no try is left");
        assert_eq!(retry.wait(1, Some(0)), Some(0));
        assert_eq!(retry.wait(1, Some(1)), Some(350), "a second the server asks for is cut at the longest wait");
        let long = Retry { max_delay: 5000, ..retry };
        assert_eq!(long.wait(1, Some(2)), Some(2000));
    }

    #[test]
    fn what_a_key_can_not_hold_is_said_for_every_key_at_once() {
        assert_eq!(
            messages(&doc! {
                "responseType": "xml", "download": 5, "followRedirects": "yes", "retry": "often", "throwOnError": 1,
                "allowFailure": "no", "maxResponseSize": 0,
            }),
            [
                "Invalid value for responseType. Allowed values are [auto, json, text, base64, buffer].",
                "Please provide download as boolean, string or object.",
                "Please provide followRedirects as boolean, or as the number of redirects to follow : 0 to 50.",
                "Please provide retry as the number of tries after the first one (1 to 10), or as object.",
                "Please provide throwOnError as boolean.",
                "Please provide allowFailure as boolean.",
                "Please provide maxResponseSize as positive number of bytes.",
            ]
        );
        assert_eq!(
            messages(&doc! { "responseType": 5, "followRedirects": 51, "retry": 11, "maxResponseSize": 1.5 }),
            [
                "Invalid value for responseType. Allowed values are [auto, json, text, base64, buffer].",
                "Please provide followRedirects as boolean, or as the number of redirects to follow : 0 to 50.",
                "Please provide retry as the number of tries after the first one (1 to 10), or as object.",
                "Please provide maxResponseSize as positive number of bytes.",
            ]
        );
        assert_eq!(
            messages(
                &doc! { "retry": { "count": 99, "delay": -1, "factor": 0, "maxDelay": "x", "statusCodes": [99], "onNetworkError": 1 } }
            ),
            [
                "Please provide retry.count as number from 0 to 10.",
                "Please provide retry.delay as number from 0 to 600000.",
                "Please provide retry.maxDelay as number from 0 to 600000.",
                "Please provide retry.factor as number from 1 to 10.",
                "Please provide retry.statusCodes as array of HTTP status codes.",
                "Please provide retry.onNetworkError as boolean.",
            ]
        );
        assert_eq!(
            messages(&doc! { "retry": { "statusCodes": 503 } }),
            ["Please provide retry.statusCodes as array of HTTP status codes."]
        );
        assert_eq!(
            messages(&doc! { "download": { "path": 5, "fileName": "a/b.pdf" } }),
            [
                "Please provide download.path as string.",
                "Please provide download.fileName as the name of a file, without a folder."
            ]
        );
        // Every one of them is the error of a bad request.
        let Err(Thrown::Errors(errors)) = Wishes::of(&doc! { "throwOnError": "x" }) else { panic!("errors") };
        assert_eq!(errors[0].get("code"), Some(&Bson::Int32(400)));
    }

    #[test]
    fn texts_of_a_call_are_read_and_nothing_else_is_taken_for_one() {
        let holder = doc! { "a": "text", "b": 5, "c": 1.5, "d": true, "e": null, "f": "" };
        assert_eq!(text_of(&holder, "a", "auth.a").expect("a text"), Some("text".to_owned()));
        assert_eq!(text_of(&holder, "b", "auth.b").expect("a text"), Some("5".to_owned()));
        assert_eq!(text_of(&holder, "c", "auth.c").expect("a text"), Some("1.5".to_owned()));
        assert_eq!(text_of(&holder, "e", "auth.e").expect("nothing"), None);
        assert_eq!(text_of(&holder, "missing", "auth.missing").expect("nothing"), None);
        assert_eq!(text_of(&holder, "f", "auth.f").expect("a text"), Some(String::new()));
        let Err(Thrown::Errors(errors)) = text_of(&holder, "d", "auth.d") else { panic!("errors") };
        assert_eq!(errors[0].get_str("message").ok(), Some("Please provide auth.d as string."));
        assert!(
            has(&holder, "a") && has(&holder, "b") && !has(&holder, "e") && !has(&holder, "f") && !has(&holder, "x")
        );
        assert_eq!(
            one_of("bodyType", &["json", "form"]),
            "Invalid value for bodyType. Allowed values are [json, form]."
        );
    }
}
