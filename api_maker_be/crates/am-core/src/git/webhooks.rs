//! The webhooks of Git hosts a deployment hook takes ([`crate::sites::deploy`]) : a Git host calls the hook on a push.
//! The call says which host sent it by its headers ([`Host::of`]), and its body which branch was pushed and to which
//! commit ([`event_of`]) : GitHub, GitLab, Bitbucket (Cloud, and Data Center), Gitea, Forgejo, Gogs, Azure DevOps, and
//! any other host which sends a body as GitHub does. The secret of the hook is checked as the host proves it
//! ([`proof`]) : the HMAC SHA-256 of the body (GitHub, Gitea, Forgejo, Gogs, Bitbucket), the token of GitLab, the
//! password of a basic authorization (Azure DevOps), or `secret` in the address (any caller, as before).

use bson::{Bson, Document};
use serde_json::Value;

/// The Git host which called a hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Host {
    GitHub,
    GitLab,
    Bitbucket,
    Gitea,
    Forgejo,
    Gogs,
    AzureDevOps,
    /// Any other caller : a pipeline of another CI, a script, a host not known here.
    #[default]
    Other,
}

impl Host {
    /// The host of a call, by its headers (names in lower case) and its body.
    pub(crate) fn of(headers: &Document, body: &Value) -> Self {
        let has = |name: &str| headers.get(name).is_some();
        // Gitea and Forgejo also send the headers of GitHub and of Gogs : their own first.
        if has("x-forgejo-event") {
            Self::Forgejo
        } else if has("x-gitea-event") {
            Self::Gitea
        } else if has("x-gogs-event") {
            Self::Gogs
        } else if has("x-github-event") {
            Self::GitHub
        } else if has("x-gitlab-event") || has("x-gitlab-token") {
            Self::GitLab
        } else if has("x-event-key") {
            Self::Bitbucket
        } else if body.get("eventType").and_then(Value::as_str).is_some_and(|kind| kind.starts_with("git.")) {
            Self::AzureDevOps
        } else {
            Self::Other
        }
    }

    /// Its name, as the runs say who started them.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
            Self::Bitbucket => "Bitbucket",
            Self::Gitea => "Gitea",
            Self::Forgejo => "Forgejo",
            Self::Gogs => "Gogs",
            Self::AzureDevOps => "Azure DevOps",
            Self::Other => "A webhook",
        }
    }
}

/// What a call of a hook says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Event {
    pub(crate) host: Host,
    /// The event, as the host names it (`push`, `Push Hook`, `repo:push`, `ping`) : empty when it names none.
    pub(crate) name: String,
    /// Whether the event is about commits pushed : a push of a branch, of a tag, or a branch deleted.
    pub(crate) push: bool,
    /// The branch pushed : empty for a tag, or for a call which names none.
    pub(crate) branch: String,
    /// The tag pushed.
    pub(crate) tag: String,
    /// The commit the branch went to.
    pub(crate) commit: String,
    /// The branch was deleted.
    pub(crate) deleted: bool,
    /// Who pushed.
    pub(crate) by: String,
}

impl Event {
    /// Whether the call names no event : a call by a person or a script, which runs what the hook does.
    pub(crate) fn is_plain(&self) -> bool {
        self.name.is_empty() && !self.push
    }

    /// Whether the event is a ping, a test of the webhook by its host.
    pub(crate) fn is_ping(&self) -> bool {
        let name = self.name.to_lowercase();
        name == "ping" || name.contains("diagnostics:ping") || name == "test"
    }

    /// Why the call does nothing, in words : `None` when it runs what the hook does on `branch` (empty : any).
    pub(crate) fn nothing_to_do(&self, branch: &str) -> Option<String> {
        if self.is_plain() {
            return None;
        }
        if self.is_ping() {
            return Some(format!("{} says hello : the hook answers. A push starts it.", self.host.name()));
        }
        if !self.push {
            return Some(format!("The event {} is no push : nothing to do.", self.name));
        }
        if !self.tag.is_empty() {
            return Some(format!("The tag {} was pushed : a hook runs on a push of a branch.", self.tag));
        }
        if self.deleted {
            return Some(format!("The branch {} was deleted : nothing to do.", self.branch));
        }
        if self.branch.is_empty() {
            return Some("The push names no branch : nothing to do.".to_owned());
        }
        if !branch.is_empty() && self.branch != branch {
            return Some(format!("The push is on {} : this hook follows {branch}.", self.branch));
        }
        None
    }
}

/// A text of a JSON value at a path of keys.
fn at<'a>(value: &'a Value, path: &[&str]) -> &'a str {
    let mut current = value;
    for step in path {
        current = &current[*step];
    }
    current.as_str().unwrap_or_default()
}

/// A commit which says that a branch went away : all zeros.
fn is_zero(commit: &str) -> bool {
    !commit.is_empty() && commit.bytes().all(|byte| byte == b'0')
}

/// What a ref names : the branch of `refs/heads/…`, the tag of `refs/tags/…`.
fn branch_or_tag(reference: &str) -> (String, String) {
    if let Some(branch) = reference.strip_prefix("refs/heads/") {
        return (branch.to_owned(), String::new());
    }
    if let Some(tag) = reference.strip_prefix("refs/tags/") {
        return (String::new(), tag.to_owned());
    }
    (String::new(), String::new())
}

/// The body of a call as JSON : a form of GitHub carries it in `payload`.
pub(crate) fn body_of(body: &Bson) -> Value {
    // As `JSON.stringify` writes it.
    let value: Value = serde_json::from_str(&am_value::json::to_string(body)).unwrap_or(Value::Null);
    if let Some(payload) = value.get("payload").and_then(Value::as_str)
        && let Ok(parsed) = serde_json::from_str::<Value>(payload)
    {
        return parsed;
    }
    value
}

/// What a call of a hook says, from its headers (names in lower case) and its body.
pub(crate) fn event_of(headers: &Document, body: &Value) -> Event {
    let header = |name: &str| headers.get_str(name).unwrap_or_default().to_owned();
    let host = Host::of(headers, body);
    let mut event = Event { host, ..Event::default() };
    match host {
        Host::GitHub | Host::Gitea | Host::Forgejo | Host::Gogs | Host::Other => {
            event.name = match host {
                Host::GitHub => header("x-github-event"),
                Host::Gitea => header("x-gitea-event"),
                Host::Forgejo => header("x-forgejo-event"),
                Host::Gogs => header("x-gogs-event"),
                _ => String::new(),
            };
            let reference = at(body, &["ref"]);
            if (event.name.is_empty() && !reference.is_empty()) || event.name == "push" {
                event.push = true;
                if event.name.is_empty() {
                    "push".clone_into(&mut event.name);
                }
                (event.branch, event.tag) = branch_or_tag(reference);
                event.commit = at(body, &["after"]).to_owned();
                event.deleted = body["deleted"].as_bool().unwrap_or(false) || is_zero(&event.commit);
                event.by = [
                    at(body, &["pusher", "name"]),
                    at(body, &["pusher", "login"]),
                    at(body, &["pusher", "username"]),
                    at(body, &["sender", "login"]),
                ]
                .into_iter()
                .find(|name| !name.is_empty())
                .unwrap_or_default()
                .to_owned();
            }
        }
        Host::GitLab => {
            event.name = header("x-gitlab-event");
            let kind = at(body, &["object_kind"]);
            if kind == "push" || kind == "tag_push" || event.name == "Push Hook" || event.name == "Tag Push Hook" {
                event.push = true;
                (event.branch, event.tag) = branch_or_tag(at(body, &["ref"]));
                event.commit = at(body, &["after"]).to_owned();
                event.deleted = is_zero(&event.commit);
                event.by = [at(body, &["user_username"]), at(body, &["user_name"])]
                    .into_iter()
                    .find(|name| !name.is_empty())
                    .unwrap_or_default()
                    .to_owned();
            }
        }
        Host::Bitbucket => {
            event.name = header("x-event-key");
            if event.name == "repo:push" {
                // Bitbucket Cloud : the changes of the push, the last one of a branch.
                event.push = true;
                let changes = body["push"]["changes"].as_array().cloned().unwrap_or_default();
                if let Some(change) =
                    changes.iter().rev().find(|change| !change["new"].is_null() || !change["old"].is_null())
                {
                    let side = if change["new"].is_null() { &change["old"] } else { &change["new"] };
                    let name = at(side, &["name"]).to_owned();
                    match at(side, &["type"]) {
                        "branch" | "named_branch" => event.branch = name,
                        "tag" | "annotated_tag" => event.tag = name,
                        _ => {}
                    }
                    event.commit = at(&change["new"], &["target", "hash"]).to_owned();
                    event.deleted = change["new"].is_null();
                }
                event.by = at(body, &["actor", "display_name"]).to_owned();
            } else if event.name == "repo:refs_changed" {
                // Bitbucket Data Center.
                event.push = true;
                let changes = body["changes"].as_array().cloned().unwrap_or_default();
                if let Some(change) = changes.last() {
                    (event.branch, event.tag) = branch_or_tag(at(change, &["ref", "id"]));
                    event.commit = at(change, &["toHash"]).to_owned();
                    event.deleted = at(change, &["type"]) == "DELETE" || is_zero(&event.commit);
                }
                event.by = at(body, &["actor", "displayName"]).to_owned();
            }
        }
        Host::AzureDevOps => {
            event.name = at(body, &["eventType"]).to_owned();
            if event.name == "git.push" {
                event.push = true;
                let updates = body["resource"]["refUpdates"].as_array().cloned().unwrap_or_default();
                if let Some(update) = updates.first() {
                    (event.branch, event.tag) = branch_or_tag(at(update, &["name"]));
                    event.commit = at(update, &["newObjectId"]).to_owned();
                    event.deleted = is_zero(&event.commit);
                }
                event.by = at(body, &["resource", "pushedBy", "displayName"]).to_owned();
            }
        }
    }
    event
}

/// What a call proves of the secret of a hook, beside `secret` in its address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Proof {
    /// It proves it.
    Matches,
    /// It tries, and fails.
    Wrong,
    /// It does not try.
    None,
}

/// Two texts compared in a time which does not tell where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq as _;
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

/// The HMAC of a body, in hexadecimal : SHA-256 or SHA-1.
fn hmac_hex(secret: &str, body: &[u8], sha1: bool) -> String {
    use hmac::{KeyInit as _, Mac as _};
    // An HMAC takes a key of any length : nothing here fails.
    if sha1 {
        let Ok(mut mac) = hmac::Hmac::<sha1::Sha1>::new_from_slice(secret.as_bytes()) else { return String::new() };
        mac.update(body);
        hex::encode(mac.finalize().into_bytes())
    } else {
        let Ok(mut mac) = hmac::Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()) else { return String::new() };
        mac.update(body);
        hex::encode(mac.finalize().into_bytes())
    }
}

/// What a call proves of the secret : by the signature of its body, a token of GitLab, a basic authorization, or the
/// header `x-am-secret`. `raw` is the body as it came : a signature over a body which was not kept proves nothing.
pub(crate) fn proof(headers: &Document, raw: Option<&[u8]>, secret: &str) -> Proof {
    let header = |name: &str| headers.get_str(name).ok().map(str::trim).filter(|value| !value.is_empty());
    if secret.is_empty() {
        return Proof::Wrong;
    }
    for name in
        ["x-hub-signature-256", "x-gitea-signature", "x-forgejo-signature", "x-gogs-signature", "x-hub-signature"]
    {
        let Some(signature) = header(name) else { continue };
        let Some(raw) = raw else { return Proof::Wrong };
        let (sha1, hex) = match signature.split_once('=') {
            Some(("sha256", hex)) => (false, hex),
            Some(("sha1", hex)) => (true, hex),
            Some(_) => return Proof::Wrong,
            None => (false, signature),
        };
        let wanted = hmac_hex(secret, raw, sha1);
        return if same(wanted.as_bytes(), hex.to_ascii_lowercase().as_bytes()) {
            Proof::Matches
        } else {
            Proof::Wrong
        };
    }
    for name in ["x-gitlab-token", "x-am-secret"] {
        if let Some(token) = header(name) {
            return if same(token.as_bytes(), secret.as_bytes()) { Proof::Matches } else { Proof::Wrong };
        }
    }
    if let Some(basic) = header("authorization").and_then(|value| value.strip_prefix("Basic ")) {
        use base64::Engine as _;
        let decoded = base64::engine::general_purpose::STANDARD.decode(basic.trim()).unwrap_or_default();
        let decoded = String::from_utf8_lossy(&decoded);
        let password = decoded.split_once(':').map_or(decoded.as_ref(), |(_, password)| password);
        return if same(password.as_bytes(), secret.as_bytes()) { Proof::Matches } else { Proof::Wrong };
    }
    Proof::None
}

#[cfg(test)]
mod tests {
    use bson::doc;
    use serde_json::json;

    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> Document {
        let mut headers = Document::new();
        for (name, value) in pairs {
            headers.insert(*name, *value);
        }
        headers
    }

    #[test]
    fn a_push_of_github_says_its_branch_its_commit_and_who() {
        let body = json!({ "ref": "refs/heads/main", "after": "abc123", "pusher": { "name": "octocat" } });
        let event = event_of(&headers(&[("x-github-event", "push")]), &body);
        assert_eq!(event.host, Host::GitHub);
        assert!(event.push && !event.deleted);
        assert_eq!((event.branch.as_str(), event.commit.as_str(), event.by.as_str()), ("main", "abc123", "octocat"));
        assert_eq!(event.nothing_to_do("main"), None);
        assert!(event.nothing_to_do("dev").expect("nothing").contains("on main"));
        assert_eq!(event.nothing_to_do(""), None);
        let ping = event_of(&headers(&[("x-github-event", "ping")]), &json!({ "zen": "Keep it simple." }));
        assert!(ping.is_ping());
        assert!(ping.nothing_to_do("main").expect("nothing").contains("hello"));
        let tag = event_of(&headers(&[("x-github-event", "push")]), &json!({ "ref": "refs/tags/v1", "after": "abc" }));
        assert!(tag.nothing_to_do("main").expect("nothing").contains("tag v1"));
        let deleted = event_of(
            &headers(&[("x-github-event", "push")]),
            &json!({ "ref": "refs/heads/old", "after": "0000000000", "deleted": true }),
        );
        assert!(deleted.nothing_to_do("").expect("nothing").contains("deleted"));
        let issue = event_of(&headers(&[("x-github-event", "issues")]), &json!({}));
        assert!(issue.nothing_to_do("main").expect("nothing").contains("no push"));
    }

    #[test]
    fn a_push_of_gitlab_says_its_branch() {
        let body =
            json!({ "object_kind": "push", "ref": "refs/heads/dev", "after": "def456", "user_username": "jane" });
        let event = event_of(&headers(&[("x-gitlab-event", "Push Hook"), ("x-gitlab-token", "s")]), &body);
        assert_eq!(event.host, Host::GitLab);
        assert_eq!((event.branch.as_str(), event.commit.as_str(), event.by.as_str()), ("dev", "def456", "jane"));
        let tag = event_of(
            &headers(&[("x-gitlab-event", "Tag Push Hook")]),
            &json!({ "object_kind": "tag_push", "ref": "refs/tags/v2" }),
        );
        assert_eq!(tag.tag, "v2");
        let deleted = event_of(
            &headers(&[("x-gitlab-event", "Push Hook")]),
            &json!({ "object_kind": "push", "ref": "refs/heads/x", "after": "0000000000000000000000000000000000000000" }),
        );
        assert!(deleted.deleted);
    }

    #[test]
    fn a_push_of_bitbucket_cloud_and_data_center_says_its_branch() {
        let cloud = json!({
            "actor": { "display_name": "Sam" },
            "push": { "changes": [{ "new": { "type": "branch", "name": "main", "target": { "hash": "aaa111" } }, "old": { "type": "branch", "name": "main" } }] }
        });
        let event = event_of(&headers(&[("x-event-key", "repo:push")]), &cloud);
        assert_eq!(event.host, Host::Bitbucket);
        assert_eq!((event.branch.as_str(), event.commit.as_str(), event.by.as_str()), ("main", "aaa111", "Sam"));
        let closed = json!({ "push": { "changes": [{ "new": null, "old": { "type": "branch", "name": "gone" } }] } });
        let event = event_of(&headers(&[("x-event-key", "repo:push")]), &closed);
        assert!(event.deleted && event.branch == "gone");
        let center = json!({
            "actor": { "displayName": "Kim" },
            "changes": [{ "ref": { "id": "refs/heads/release" }, "toHash": "bbb222", "type": "UPDATE" }]
        });
        let event = event_of(&headers(&[("x-event-key", "repo:refs_changed")]), &center);
        assert_eq!((event.branch.as_str(), event.commit.as_str(), event.by.as_str()), ("release", "bbb222", "Kim"));
        let ping = event_of(&headers(&[("x-event-key", "diagnostics:ping")]), &json!({}));
        assert!(ping.is_ping());
    }

    #[test]
    fn a_push_of_gitea_forgejo_gogs_and_azure_devops_says_its_branch() {
        let body = json!({ "ref": "refs/heads/main", "after": "ccc333", "pusher": { "login": "gopher" } });
        for (header, host) in
            [("x-gitea-event", Host::Gitea), ("x-forgejo-event", Host::Forgejo), ("x-gogs-event", Host::Gogs)]
        {
            // Gitea and Forgejo send the header of GitHub too.
            let event = event_of(&headers(&[(header, "push"), ("x-github-event", "push")]), &body);
            assert_eq!(event.host, host);
            assert_eq!((event.branch.as_str(), event.by.as_str()), ("main", "gopher"));
        }
        let azure = json!({
            "eventType": "git.push",
            "resource": { "refUpdates": [{ "name": "refs/heads/main", "newObjectId": "ddd444" }], "pushedBy": { "displayName": "Ana" } }
        });
        let event = event_of(&Document::new(), &azure);
        assert_eq!(event.host, Host::AzureDevOps);
        assert_eq!((event.branch.as_str(), event.commit.as_str(), event.by.as_str()), ("main", "ddd444", "Ana"));
    }

    #[test]
    fn a_call_which_names_no_event_runs_what_the_hook_does() {
        let plain = event_of(&Document::new(), &json!({}));
        assert!(plain.is_plain());
        assert_eq!(plain.nothing_to_do("main"), None);
        // A host not known here which sends a body as GitHub does.
        let other = event_of(&Document::new(), &json!({ "ref": "refs/heads/main", "after": "eee555" }));
        assert!(other.push && other.branch == "main");
        // A form of GitHub carries its body in payload.
        let form = Bson::Document(doc! { "payload": r#"{"ref":"refs/heads/x","after":"f"}"# });
        assert_eq!(body_of(&form)["ref"], "refs/heads/x");
    }

    #[test]
    fn the_secret_is_proven_as_each_host_proves_it() {
        let body = br#"{"ref":"refs/heads/main"}"#;
        let secret = "It's a Secret to Everybody";
        let sha256 = hmac_hex(secret, body, false);
        let sha1 = hmac_hex(secret, body, true);
        let with = |pairs: &[(&str, &str)]| proof(&headers(pairs), Some(body), secret);
        assert_eq!(with(&[("x-hub-signature-256", &format!("sha256={sha256}"))]), Proof::Matches);
        assert_eq!(with(&[("x-hub-signature-256", &format!("sha256={}", sha256.to_uppercase()))]), Proof::Matches);
        assert_eq!(with(&[("x-hub-signature-256", "sha256=00")]), Proof::Wrong);
        assert_eq!(with(&[("x-gitea-signature", &sha256)]), Proof::Matches);
        assert_eq!(with(&[("x-forgejo-signature", &sha256)]), Proof::Matches);
        assert_eq!(with(&[("x-gogs-signature", &sha256)]), Proof::Matches);
        assert_eq!(with(&[("x-hub-signature", &format!("sha256={sha256}"))]), Proof::Matches, "Bitbucket");
        assert_eq!(with(&[("x-hub-signature", &format!("sha1={sha1}"))]), Proof::Matches, "the old one of GitHub");
        assert_eq!(with(&[("x-hub-signature", "md5=abc")]), Proof::Wrong);
        assert_eq!(with(&[("x-gitlab-token", secret)]), Proof::Matches);
        assert_eq!(with(&[("x-gitlab-token", "nope")]), Proof::Wrong);
        assert_eq!(with(&[("x-am-secret", secret)]), Proof::Matches);
        {
            use base64::Engine as _;
            let basic = base64::engine::general_purpose::STANDARD.encode(format!("azure:{secret}"));
            assert_eq!(with(&[("authorization", &format!("Basic {basic}"))]), Proof::Matches);
            let wrong = base64::engine::general_purpose::STANDARD.encode("azure:nope");
            assert_eq!(with(&[("authorization", &format!("Basic {wrong}"))]), Proof::Wrong);
        }
        assert_eq!(with(&[]), Proof::None);
        // A signature over a body which was not kept proves nothing, and no secret is ever proven.
        assert_eq!(
            proof(&headers(&[("x-hub-signature-256", &format!("sha256={sha256}"))]), None, secret),
            Proof::Wrong
        );
        assert_eq!(proof(&headers(&[("x-gitlab-token", "")]), Some(body), ""), Proof::Wrong);
        // The example of the documentation of GitHub.
        assert_eq!(
            hmac_hex("It's a Secret to Everybody", b"Hello, World!", false),
            "757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17"
        );
    }
}
