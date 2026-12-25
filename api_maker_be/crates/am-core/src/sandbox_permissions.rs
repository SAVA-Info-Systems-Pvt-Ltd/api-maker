//! What code on Deno may do, as an account says it : `permissions` beside the version and the Dockerfile of Deno in the
//! Sandbox Settings, and of a group of separate sandboxes (`separateSandboxSettings.permissions`).
//!
//! ```json
//! "permissions": { "net": ["api.stripe.com"], "run": false, "read": true }
//! ```
//!
//! Each kind Deno knows ([`Kind`]) is `true` (all of it), `false` (nothing) or a list (only these). A kind which is left
//! out, or `null`, stays as it is where the code runs ([`Permissions::of_code`], [`Permissions::of_functions`]).

use am_sandbox::Runtime;
use am_sandbox::permissions::{Allowed, Kind, Permissions};
use am_value::js::value::to_text;
use bson::{Bson, Document, doc};

/// The key the permissions are stored under.
pub const KEY: &str = "permissions";

/// Whether a value says nothing.
fn is_silent(value: &Bson) -> bool {
    matches!(value, Bson::Null | Bson::Undefined)
}

/// The entries of a list, each without the spaces around it ; the empty ones are left out.
fn entries_of(list: &[Bson]) -> Vec<String> {
    list.iter().map(|entry| to_text(entry).trim().to_owned()).filter(|entry| !entry.is_empty()).collect()
}

/// The permissions stored settings say (`stored` : the ones of a runtime, or of a group). What can not be one says
/// nothing : it is refused when it is saved ([`refusal`]).
#[must_use]
pub fn read(stored: &Document) -> Permissions {
    let mut permissions = Permissions::default();
    let Ok(said) = stored.get_document(KEY) else { return permissions };
    for (name, value) in said {
        let Some(kind) = Kind::of_name(name) else { continue };
        let allowed = match value {
            Bson::Boolean(true) => Allowed::Everything,
            Bson::Boolean(false) => Allowed::Nothing,
            Bson::Array(list) => {
                let mut entries = entries_of(list);
                entries.retain(|entry| Permissions::refuse_entry(kind, entry).is_none());
                // An empty list allows nothing.
                if entries.is_empty() { Allowed::Nothing } else { Allowed::Only(entries) }
            }
            _ => continue,
        };
        permissions.set(kind, allowed);
    }
    permissions
}

/// Permissions as settings store them.
#[must_use]
pub fn written(permissions: &Permissions) -> Document {
    let mut said = Document::new();
    for kind in Kind::ALL {
        let value = match permissions.get(kind) {
            Some(Allowed::Everything) => Bson::Boolean(true),
            Some(Allowed::Nothing) => Bson::Boolean(false),
            Some(Allowed::Only(entries)) => Bson::Array(entries.iter().cloned().map(Bson::String).collect()),
            None => continue,
        };
        said.insert(kind.name(), value);
    }
    said
}

/// Why the permissions of stored settings can not be saved, in the words of a person. `runtime` : the one the settings
/// are of. `None` for settings which say none, and for permissions which can be.
#[must_use]
pub fn refusal(runtime: &dyn Runtime, stored: &Document) -> Option<String> {
    let said = stored.get(KEY).filter(|said| !is_silent(said))?;
    let names = || Kind::ALL.map(Kind::name).join(", ");
    let Bson::Document(said) = said else {
        return Some(format!("The permissions are an object, with a value for each of them : {}.", names()));
    };
    if said.values().all(is_silent) {
        return None;
    }
    if !runtime.has_permissions() {
        return Some(format!(
            "{} has no permissions : its code may do everything inside its sandbox. Permissions are Deno's.",
            runtime.label()
        ));
    }
    for (name, value) in said {
        let Some(kind) = Kind::of_name(name) else {
            return Some(format!("'{name}' is no permission of Deno : {}.", names()));
        };
        let refused = match value {
            Bson::Boolean(_) => None,
            value if is_silent(value) => None,
            Bson::Array(list) if list.iter().all(|entry| matches!(entry, Bson::String(_))) => {
                Permissions::refuse_list(kind, &entries_of(list))
            }
            _ => {
                Some(format!("{} ({name}) : true for all of it, false for nothing, or a list of texts.", kind.label()))
            }
        };
        if refused.is_some() {
            return refused;
        }
    }
    None
}

/// The permissions of Deno as the admin panel offers them : their names, what a person calls them, an example of a
/// list, and what custom code (`code`) and the Edge Functions of a Supabase project (`functions`) may do when the
/// account says nothing.
#[must_use]
pub fn offered() -> Vec<Bson> {
    let (code, functions) = (Permissions::of_code(), Permissions::of_functions());
    let whole = |permissions: &Permissions, kind| permissions.get(kind) == Some(&Allowed::Everything);
    Kind::ALL
        .into_iter()
        .map(|kind| {
            Bson::Document(doc! {
                "name": kind.name(),
                "label": kind.label(),
                "example": kind.example(),
                "code": whole(&code, kind),
                "functions": whole(&functions, kind),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use am_sandbox::{Deno, Node};

    use super::*;

    #[test]
    fn permissions_are_read_as_an_account_says_them() {
        let stored = doc! { "permissions": {
            "net": [" api.stripe.com ", "", "10.0.0.5:8080"], "run": false, "read": true, "write": [], "env": null,
            "ffi": "yes", "telepathy": true,
        } };
        let read = read(&stored);
        assert_eq!(
            read.get(Kind::Net),
            Some(&Allowed::Only(vec!["api.stripe.com".to_owned(), "10.0.0.5:8080".to_owned()]))
        );
        assert_eq!((read.get(Kind::Run), read.get(Kind::Read)), (Some(&Allowed::Nothing), Some(&Allowed::Everything)));
        assert_eq!(read.get(Kind::Write), Some(&Allowed::Nothing), "an empty list allows nothing");
        assert_eq!((read.get(Kind::Env), read.get(Kind::Ffi)), (None, None));
        assert_eq!(
            written(&read),
            doc! { "net": ["api.stripe.com", "10.0.0.5:8080"], "read": true, "write": false, "run": false }
        );
        assert_eq!(super::read(&doc! { "permissions": written(&read) }), read);
        assert!(super::read(&Document::new()).is_empty());
        assert!(super::read(&doc! { "permissions": "all" }).is_empty());
    }

    #[test]
    fn what_can_be_no_permission_is_refused_in_words() {
        let refused = |permissions: Bson| refusal(&Deno, &doc! { "permissions": permissions });
        assert_eq!(refused(Bson::Null), None);
        assert_eq!(refused(Bson::Document(doc! { "net": true, "run": ["ffmpeg"], "env": null })), None);
        assert!(refused(Bson::Boolean(true)).is_some_and(|said| said.contains("are an object")));
        assert!(
            refused(Bson::Document(doc! { "network": true }))
                .is_some_and(|said| said.starts_with("'network' is no permission of Deno : net, read,"))
        );
        assert!(
            refused(Bson::Document(doc! { "net": "all" })).is_some_and(
                |said| said == "Network (net) : true for all of it, false for nothing, or a list of texts."
            )
        );
        assert!(refused(Bson::Document(doc! { "net": [5] })).is_some());
        assert!(
            refused(Bson::Document(doc! { "net": ["https://api.stripe.com/v1"] }))
                .is_some_and(|said| said.contains("is no host"))
        );
        // Node.js asks nobody : a permission there would hold nothing back.
        let on_node = refusal(&Node, &doc! { "permissions": { "net": false } }).expect("refused");
        assert!(on_node.starts_with("Node.js has no permissions"), "{on_node}");
        assert_eq!(refusal(&Node, &doc! { "permissions": { "net": null } }), None);
        assert_eq!(refusal(&Node, &Document::new()), None);
    }

    #[test]
    fn the_panel_is_told_what_is_allowed_when_nothing_is_said() {
        let offered = offered();
        let of = |name: &str, key: &str| {
            let found =
                offered.iter().filter_map(Bson::as_document).find(|kind| kind.get_str("name").ok() == Some(name));
            found.and_then(|kind| kind.get_bool(key).ok())
        };
        assert_eq!(offered.len(), Kind::ALL.len());
        assert_eq!((of("run", "code"), of("run", "functions")), (Some(true), Some(false)));
        assert_eq!((of("net", "code"), of("net", "functions")), (Some(true), Some(true)));
    }
}
