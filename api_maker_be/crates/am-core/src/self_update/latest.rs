//! The latest version of API Maker on npm, for the quiet mark of the admin panel : a new version is out
//! (`GET /api/sites/instances/settings/engine-version`, `EngineUpdateS` of the panel). The registry is asked at most a
//! few times a day, whoever opens the panel ; a server which can not reach it (no internet) shows no mark.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use bson::{Bson, Document, doc};

use super::{is_older, numbers_of, package_name, registry, this_arch, this_version};

/// How long the latest version read from the registry is kept.
const KEPT_FOR: Duration = Duration::from_secs(6 * 60 * 60);
/// How long a registry which did not answer is left alone.
const UNREACHED_FOR: Duration = Duration::from_secs(60 * 60);
/// How long the registry may take to answer.
const WAIT: Duration = Duration::from_secs(10);

/// When the latest version was read, and what it was : `None` when the registry did not answer.
type Read = (Instant, Option<String>);

/// The latest version as it was read last. Behind a lock, so that tabs which open at the same time ask the registry
/// once.
static LATEST: LazyLock<tokio::sync::Mutex<Option<Read>>> = LazyLock::new(|| tokio::sync::Mutex::new(None));

/// The version of this server and the latest one of npm : `{ current, latest, newer }`. `latest` is missing when the
/// registry could not be reached, `newer` says that the latest version comes after this one.
pub async fn engine_version() -> Bson {
    Bson::Document(answer_of(this_version(), latest().await.as_deref()))
}

/// The answer for a version and the latest one, if known.
fn answer_of(current: &str, latest: Option<&str>) -> Document {
    let mut answer = doc! { "current": current };
    if let Some(latest) = latest {
        answer.insert("latest", latest);
    }
    answer.insert("newer", latest.is_some_and(|latest| is_older(current, latest)));
    answer
}

/// The latest version : the one kept while it is fresh, else the registry's.
async fn latest() -> Option<String> {
    let mut kept = LATEST.lock().await;
    if let Some((at, latest)) = kept.as_ref() {
        let lasts = if latest.is_some() { KEPT_FOR } else { UNREACHED_FOR };
        if at.elapsed() < lasts {
            return latest.clone();
        }
    }
    let latest = latest_of_registry().await;
    *kept = Some((Instant::now(), latest.clone()));
    latest
}

/// The version the registry tags `latest` for the package of this machine (the document the page of the updates
/// reads its versions from). Nothing when the registry does not answer, or answers no version.
async fn latest_of_registry() -> Option<String> {
    let address = format!("{}/{}", registry(), package_name(this_arch()).replacen('/', "%2F", 1));
    let fetched = crate::fetch::get(&address, WAIT).await.ok()?;
    if fetched.status != 200 {
        return None;
    }
    let metadata: serde_json::Value = serde_json::from_slice(&fetched.body).ok()?;
    let latest = metadata["dist-tags"]["latest"].as_str()?;
    numbers_of(latest).is_some().then(|| latest.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the answer says of `newer`.
    fn newer(current: &str, latest: &str) -> Option<bool> {
        answer_of(current, Some(latest)).get_bool("newer").ok()
    }

    #[test]
    fn a_newer_version_is_marked_and_an_older_or_equal_one_is_not() {
        let newer_one = answer_of("4.5.0", Some("4.6.0"));
        assert_eq!(newer_one, doc! { "current": "4.5.0", "latest": "4.6.0", "newer": true });
        assert_eq!(newer("4.5.0", "4.5.0"), Some(false));
        assert_eq!(newer("4.6.0", "4.5.0"), Some(false));
        // A beta comes before its release, and after the release before it.
        assert_eq!(newer("4.5.0-beta.1", "4.5.0"), Some(true));
        assert_eq!(newer("4.6.0-beta.1", "4.5.0"), Some(false));
    }

    #[test]
    fn a_registry_which_did_not_answer_marks_nothing() {
        assert_eq!(answer_of("4.5.0", None), doc! { "current": "4.5.0", "newer": false });
    }
}
