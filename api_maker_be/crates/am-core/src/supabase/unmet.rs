//! What the app asked the endpoints for and this server does not know : an address which is not there, a field nobody reads, a
//! preference nobody follows. The app is answered as Supabase answers it, and what it asked for is kept, counted and told by
//! `doctor` and the admin panel : nothing is left out in silence.
//!
//! It is kept in `.run/unmet.json` of the project, by the words of the request alone : never a value, a token or a name of a
//! person's file.

use std::cell::RefCell;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

/// The most things kept : one who asks for more is no app of the project.
const MOST: usize = 200;
/// The most things one request says.
const MOST_OF_ONE: usize = 8;
/// How long a count which grew may wait before it is written.
const WRITTEN_EVERY: Duration = Duration::from_secs(30);

tokio::task_local! {
    /// What the request which is answered now asked for and nobody knows.
    static SAID: RefCell<Vec<String>>;
}

/// Says that the request asks for something nobody knows here (`the field "x"`). Never with a value of the request.
pub(super) fn note(what: impl FnOnce() -> String) {
    let _ = SAID.try_with(|said| {
        let mut said = said.borrow_mut();
        if said.len() < MOST_OF_ONE {
            said.push(what());
        }
    });
}

/// Says that the body or the query of the request has a field nobody reads.
pub(super) fn note_field(name: &str) {
    note(|| format!("the field \"{}\"", name.chars().take(60).collect::<String>()));
}

/// Answers a request, and gives what was noted meanwhile.
async fn listen<T>(answer: impl Future<Output = T>) -> (T, Vec<String>) {
    let answered = async {
        let reply = answer.await;
        (reply, SAID.with(RefCell::take))
    };
    SAID.scope(RefCell::default(), answered).await
}

/// A path without the names in it which are of the app : `/object/vault/a.pdf` is `/object/{…}`.
pub(super) fn shape(path: &str) -> String {
    let mut shape = String::new();
    for piece in path.split('/').filter(|piece| !piece.is_empty()).take(6) {
        let is_word = piece.len() <= 32
            && piece.bytes().all(|byte| byte.is_ascii_lowercase() || b"-_.".contains(&byte))
            && (shape.is_empty() || KNOWN.contains(&piece));
        shape.push('/');
        shape.push_str(if is_word { piece } else { "{…}" });
    }
    if shape.is_empty() { "/".to_owned() } else { shape }
}

/// The words of Supabase's addresses which may follow the first one : another one is a name of the app.
const KNOWN: [&str; 46] = [
    "admin",
    "api",
    "apps",
    "audit",
    "authenticated",
    "authorize",
    "broadcast",
    "bucket",
    "callback",
    "challenge",
    "clients",
    "copy",
    "custom-providers",
    "factors",
    "health",
    "identities",
    "image",
    "info",
    "invite",
    "keys",
    "lifecycle",
    "list",
    "list-v2",
    "metadata",
    "move",
    "namespaces",
    "oauth",
    "object",
    "passkeys",
    "presign",
    "providers",
    "public",
    "purge",
    "render",
    "resumable",
    "sign",
    "sso",
    "tenants",
    "tokens",
    "upload",
    "users",
    "v1",
    "v2",
    "verify",
    "version",
    "versioning",
];

/// The service of a path, and the path within it.
fn service_of(path: &str) -> (&'static str, &str) {
    const SERVICES: [(&str, &str); 6] = [
        ("/rest/v1", "Data API"),
        ("/auth/v1", "Auth"),
        ("/storage/v1", "Storage"),
        ("/realtime/v1", "Realtime"),
        ("/graphql/v1", "GraphQL"),
        ("/functions/v1", "Edge Functions"),
    ];
    SERVICES
        .into_iter()
        .find_map(|(before, name)| Some((name, path.strip_prefix(before)?)))
        .unwrap_or(("Supabase", path))
}

/// Something the app asked for, and how often.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    /// Which service it asked (`Auth`, `Storage`, `Data API`, `Realtime`).
    pub service: String,
    /// What it asked for.
    pub what: String,
    /// How often.
    pub times: u64,
    /// When it first did, in milliseconds.
    pub first: i64,
    /// When it last did.
    pub last: i64,
}

/// What is kept for a project.
#[derive(Debug)]
pub struct Unmet {
    file: PathBuf,
    kept: Mutex<Kept>,
}

#[derive(Debug, Default)]
struct Kept {
    seen: Vec<Seen>,
    written: Option<Instant>,
}

/// The file of a project.
fn file_of(folder: &Path) -> PathBuf {
    folder.join(".run").join("unmet.json")
}

/// What a project's file holds, the latest first. Nothing when there is none.
#[must_use]
pub fn read(folder: &Path) -> Vec<Seen> {
    let text = std::fs::read_to_string(file_of(folder)).unwrap_or_default();
    let mut seen: Vec<Seen> = serde_json::from_str(&text).unwrap_or_default();
    seen.sort_by_key(|one| std::cmp::Reverse(one.last));
    seen
}

impl Unmet {
    /// What is kept for the project of a folder, with what its file holds.
    #[must_use]
    pub fn of(folder: &Path) -> Self {
        Self { file: file_of(folder), kept: Mutex::new(Kept { seen: read(folder), written: None }) }
    }

    /// Answers a request (its method, its path), and keeps what it asked for in vain.
    pub(super) async fn answered<T>(&self, method: &str, path: &str, answer: impl Future<Output = T>) -> T {
        let (reply, said) = listen(answer).await;
        if !said.is_empty() {
            let (service, path) = service_of(path);
            let address = format!("{method} {}", shape(path));
            self.keep(said.into_iter().map(|what| (service, format!("{what} ({address})"))).collect());
        }
        reply
    }

    /// Keeps things nobody knows, each with the service it was asked of.
    pub(super) fn keep(&self, said: Vec<(&'static str, String)>) {
        let now = chrono::Utc::now().timestamp_millis();
        let mut kept = self.kept.lock();
        let mut is_new = false;
        for (service, what) in said {
            match kept.seen.iter().position(|seen| seen.service == service && seen.what == what) {
                Some(at) => {
                    kept.seen[at].times += 1;
                    kept.seen[at].last = now;
                }
                None if kept.seen.len() < MOST => {
                    is_new = true;
                    tracing::warn!(service, what, "the app asks for something this server does not know");
                    kept.seen.push(Seen { service: service.to_owned(), what, times: 1, first: now, last: now });
                }
                None => {}
            }
        }
        if is_new || kept.written.is_none_or(|written| written.elapsed() > WRITTEN_EVERY) {
            kept.written = Some(Instant::now());
            let text = serde_json::to_string_pretty(&kept.seen).unwrap_or_default();
            drop(kept);
            // (A folder which cannot be written leaves what is kept in memory.)
            let _ = self.file.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(&self.file, text);
        }
    }

    /// What is kept, the latest first.
    #[must_use]
    pub fn all(&self) -> Vec<Seen> {
        let mut seen = self.kept.lock().seen.clone();
        seen.sort_by_key(|one| std::cmp::Reverse(one.last));
        seen
    }

    /// Forgets all of it : what is asked for again comes back.
    pub fn forget(&self) {
        self.kept.lock().seen.clear();
        let _ = std::fs::remove_file(&self.file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_a_request_asks_for_is_kept_and_counted() {
        let folder = tempfile::tempdir().expect("a folder");
        let unmet = Unmet::of(folder.path());
        for _ in 0..3 {
            let answer = async {
                note_field("new");
                7
            };
            assert_eq!(unmet.answered("POST", "/auth/v1/otp", answer).await, 7);
        }
        // Outside of a request nothing is kept, and nothing fails.
        note(|| panic!("nobody listens"));
        let all = unmet.all();
        assert_eq!((all.len(), all[0].times, all[0].what.as_str()), (1, 3, "the field \"new\" (POST /otp)"));
        // `doctor`, another program, reads it, and the next start of the engine goes on with it.
        assert_eq!(read(folder.path())[0].service, "Auth");
        assert_eq!(Unmet::of(folder.path()).all()[0].what, all[0].what);
        unmet.forget();
        assert!(unmet.all().is_empty() && read(folder.path()).is_empty());
    }

    #[test]
    fn it_does_not_grow_without_end() {
        let folder = tempfile::tempdir().expect("a folder");
        let unmet = Unmet::of(folder.path());
        unmet.keep((0..500).map(|n| ("Storage", format!("GET /{n}"))).collect());
        assert_eq!(unmet.all().len(), MOST);
    }

    #[test]
    fn the_names_of_the_app_are_left_out() {
        assert_eq!(shape("/object/vault/ann@example.com/a.pdf"), "/object/{…}/{…}/{…}");
        assert_eq!(shape("/bucket/photos/lifecycle"), "/bucket/{…}/lifecycle");
        assert_eq!(shape("/admin/users/0b2f8c2e-1111-4222-8333-444455556666/keys"), "/admin/users/{…}/keys");
        assert_eq!(shape("/"), "/");
    }
}
