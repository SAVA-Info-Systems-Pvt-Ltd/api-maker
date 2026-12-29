//! What was done to the accounts of a project, in `auth.audit_log_entries`, as Supabase Auth notes it : who (a user, or the
//! server with its key), what, and about what. `GET /admin/audit` lists it, a project reads it by SQL.
//! `[auth.audit_log] disable_postgres = true` notes nothing.
//!
//! An entry is noted once what it tells of is done. One which can not be written is told in the log of the engine : nobody's
//! sign-in fails for it.

use serde_json::{Map, Value, json};

use super::Settings;
use super::users::{INSTANCE, field};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context};

/// What was done, and the kind of log it is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Action(&'static str, &'static str);

pub(super) const LOGIN: Action = Action("login", "account");
pub(super) const LOGOUT: Action = Action("logout", "account");
pub(super) const INVITE_ACCEPTED: Action = Action("invite_accepted", "account");
pub(super) const SIGNED_UP: Action = Action("user_signedup", "team");
pub(super) const INVITED: Action = Action("user_invited", "team");
pub(super) const DELETED: Action = Action("user_deleted", "team");
pub(super) const MODIFIED: Action = Action("user_modified", "user");
pub(super) const RECOVERY_REQUESTED: Action = Action("user_recovery_requested", "user");
pub(super) const REAUTHENTICATE_REQUESTED: Action = Action("user_reauthenticate_requested", "user");
pub(super) const CONFIRMATION_REQUESTED: Action = Action("user_confirmation_requested", "user");
pub(super) const REPEATED_SIGN_UP: Action = Action("user_repeated_signup", "user");
pub(super) const UPDATED_PASSWORD: Action = Action("user_updated_password", "user");
pub(super) const TOKEN_REVOKED: Action = Action("token_revoked", "token");
pub(super) const TOKEN_REFRESHED: Action = Action("token_refreshed", "token");
pub(super) const FACTOR_ENROLLED: Action = Action("factor_in_progress", "factor");
pub(super) const FACTOR_UNENROLLED: Action = Action("factor_unenrolled", "factor");
pub(super) const CHALLENGE_CREATED: Action = Action("challenge_created", "factor");
pub(super) const VERIFICATION_ATTEMPTED: Action = Action("verification_attempted", "factor");
pub(super) const FACTOR_DELETED: Action = Action("factor_deleted", "factor");
pub(super) const FACTOR_UPDATED: Action = Action("factor_updated", "factor");
pub(super) const IDENTITY_LINKED: Action = Action("identity_linked", "user");
pub(super) const IDENTITY_UNLINKED: Action = Action("identity_unlinked", "user");
pub(super) const PASSKEY_CREATED: Action = Action("passkey_created", "user");
pub(super) const PASSKEY_UPDATED: Action = Action("passkey_updated", "user");
pub(super) const PASSKEY_DELETED: Action = Action("passkey_deleted", "user");
pub(super) const RECOVERY_CODES_GENERATED: Action = Action("recovery_codes_generated", "factor");
pub(super) const RECOVERY_CODES_VERIFIED: Action = Action("recovery_codes_verified", "factor");
pub(super) const RECOVERY_CODES_REGENERATED: Action = Action("recovery_codes_regenerated", "factor");
pub(super) const RECOVERY_CODES_DELETED: Action = Action("recovery_codes_deleted", "factor");

/// Who did something.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Actor {
    id: String,
    /// The phone of a user, else their email ; the role of a server.
    username: String,
    /// `full_name` of what a user says of themselves.
    name: Option<Value>,
    via_sso: bool,
}

impl Actor {
    /// A user, as the database has them ([`super::users::raw_user`]).
    pub(super) fn user(user: &Value) -> Self {
        Self {
            id: field(user, "id").unwrap_or_default().to_owned(),
            username: field(user, "phone").or_else(|| field(user, "email")).unwrap_or_default().to_owned(),
            name: user["user_metadata"].get("full_name").cloned(),
            via_sso: user["_sso"].as_bool().unwrap_or(false),
        }
    }

    /// Somebody who was just made, by their address and what they said of themselves.
    pub(super) fn made(id: &str, address: &str, data: &Map<String, Value>) -> Self {
        let (id, username) = (id.to_owned(), address.to_owned());
        Self { id, username, name: data.get("full_name").cloned(), via_sso: false }
    }

    /// The server of a project, by the role of its key.
    pub(super) fn server(caller: &Caller) -> Self {
        Self { id: INSTANCE.to_owned(), username: caller.role.clone(), name: None, via_sso: false }
    }
}

/// An entry of the log.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Entry {
    payload: Value,
    address: String,
}

impl Entry {
    /// What somebody did ; `about` : what is said of it (`null` : nothing).
    pub(super) fn of(actor: &Actor, Action(action, kind): Action, about: Value) -> Self {
        // (Its names in the order of the alphabet, as Go writes a map : the column keeps the text.)
        let mut payload = json!({ "action": action, "actor_id": actor.id });
        if let Some(name) = &actor.name {
            payload["actor_name"] = name.clone();
        }
        payload["actor_username"] = json!(actor.username);
        payload["actor_via_sso"] = json!(actor.via_sso);
        payload["log_type"] = json!(kind);
        if !about.is_null() {
            payload["traits"] = about;
        }
        Self { payload, address: String::new() }
    }

    /// The same, with the address it was asked for from. (Supabase Auth keeps that of some actions only.)
    pub(super) fn from(mut self, asked: &Asked) -> Self {
        self.address = super::ip_of(asked);
        self
    }
}

/// What names a user in an entry of the server.
pub(super) fn whom(user: &Value) -> Value {
    json!({
        "user_email": user["email"].as_str().unwrap_or_default(),
        "user_id": user["id"],
        "user_phone": user["phone"].as_str().unwrap_or_default(),
    })
}

/// Notes entries, in their order. Nobody waits until the disk has them (`synchronous_commit`) : a sign-in is not slower for
/// what is noted of it.
pub(super) async fn note(context: &Context, settings: &Settings, entries: &[Entry]) {
    if !settings.audit || entries.is_empty() {
        return;
    }
    let sql = format!(
        "INSERT INTO auth.audit_log_entries (instance_id, id, payload, created_at, ip_address) \
         SELECT '{INSTANCE}'::uuid, gen_random_uuid(), entry->'payload', now() + at * interval '1 microsecond', entry->>'address' \
         FROM (SELECT set_config('synchronous_commit', 'off', true)) AS quick, \
         json_array_elements($1::json) WITH ORDINALITY AS noted(entry, at)"
    );
    let entries: Vec<Value> =
        entries.iter().map(|entry| json!({ "payload": entry.payload, "address": entry.address })).collect();
    if let Err(error) = context.sql_kept(&sql, &[Some(Value::Array(entries).to_string())]).await {
        tracing::warn!(%error, "what a user did could not be noted in auth.audit_log_entries");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_written_as_supabase_writes_it() {
        let user = json!({
            "id": "11111111-1111-4111-8111-111111111111", "email": "a@x.test", "phone": null, "_sso": false,
            "user_metadata": { "full_name": "Ana" }
        });
        let entry = Entry::of(&Actor::user(&user), LOGIN, json!({ "provider": "email" }));
        assert_eq!(
            entry.payload.to_string(),
            "{\"action\":\"login\",\"actor_id\":\"11111111-1111-4111-8111-111111111111\",\"actor_name\":\"Ana\",\
             \"actor_username\":\"a@x.test\",\"actor_via_sso\":false,\"log_type\":\"account\",\"traits\":{\"provider\":\"email\"}}"
        );
        // A phone goes before an email ; a name which is not there is left out, and so is what nothing is said of.
        let user = json!({ "id": "1", "email": "a@x.test", "phone": "4915", "_sso": true, "user_metadata": {} });
        let entry = Entry::of(&Actor::user(&user), LOGOUT, Value::Null);
        assert_eq!(
            entry.payload.to_string(),
            "{\"action\":\"logout\",\"actor_id\":\"1\",\"actor_username\":\"4915\",\"actor_via_sso\":true,\"log_type\":\"account\"}"
        );
        assert_eq!(
            whom(&json!({ "id": "1", "email": "a@x.test" })).to_string(),
            "{\"user_email\":\"a@x.test\",\"user_id\":\"1\",\"user_phone\":\"\"}"
        );
    }
}
