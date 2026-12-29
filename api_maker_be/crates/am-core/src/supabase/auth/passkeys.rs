//! Passkeys (`[auth.passkey] enabled`, `[auth.webauthn]`), as supabase-js asks for them : a signed-in user registers
//! one (`POST /passkeys/registration/options`, then `…/verify` with what the browser made), anyone signs in with one
//! (`POST /passkeys/authentication/options`, then `…/verify`), and a user lists, renames and removes its own
//! (`GET /passkeys`, `PATCH|DELETE /passkeys/{id}`) ; the service role lists and removes a user's
//! (`/admin/users/{id}/passkeys`).
//!
//! On GoTrue's own tables : `auth.webauthn_challenges` (a challenge lives five minutes and is used once) and
//! `auth.webauthn_credentials` (the id of a credential and its public key in COSE, as the authenticator wrote them).
//! Passkeys are discoverable : a person signs in without saying who they are, the passkey says it.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde_json::{Value, json};

use super::audit::{self, Actor, Entry};
use super::users::{self, Session, field, ts};
use super::{AuthError, Result, Settings, no_method, nowhere, ok, params};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};
use crate::webauthn::{self, Named, RelyingParty};

/// How long a challenge lives.
const CHALLENGE_SECONDS: i64 = 300;
/// The longest name of a passkey.
const MOST_NAME: usize = 120;
/// The most passkeys of a user.
const MOST_PASSKEYS: usize = 10;

/// The names of the authenticators, by the id of their model : the list Supabase Auth 2.200 ships (`aaguids.json`).
static NAMES: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/passkey_names.json")).unwrap_or_default());

/// The name a new passkey gets : the one of what keeps it (`iCloud Keychain`), which its owner can change.
fn name_of(aaguid: [u8; 16]) -> &'static str {
    NAMES.get(&uuid::Uuid::from_bytes(aaguid).to_string()).map_or("Passkey", String::as_str)
}

/// Who passkeys are made for.
pub(super) fn party(settings: &Settings) -> RelyingParty {
    RelyingParty {
        id: settings.webauthn.rp_id.clone(),
        name: settings.webauthn.rp_display_name.clone(),
        origins: settings.webauthn.rp_origins.clone(),
    }
}

/// The handle of a user an authenticator keeps : its id as a text, as GoTrue gives it.
pub(super) fn user_handle(user_id: &str) -> Vec<u8> {
    user_id.as_bytes().to_vec()
}

/// Whether a handle is the one of a user : GoTrue's, or the 16 bytes of the id, which API Maker gave before.
pub(super) fn is_handle_of(handle: &[u8], user_id: &str) -> bool {
    handle == user_id.as_bytes() || uuid::Uuid::parse_str(user_id).is_ok_and(|id| handle == id.as_bytes())
}

/// What GoTrue says of an answer which is not true ; the log says why.
fn failed(error: &webauthn::Refused) -> AuthError {
    tracing::info!(why = %error.0, "a passkey was refused");
    AuthError::new(400, "webauthn_verification_failed", "Credential verification failed")
}

fn not_found() -> AuthError {
    AuthError::new(404, "validation_failed", "Passkey not found")
}

/// Who may add a passkey or take one away, which opens the account with no other factor : a user who has a second factor does
/// it in a session it raised.
fn may_manage(user: &Value, session: &Session) -> Result<()> {
    if users::has_second_factor(user) && !session.raised {
        let said = "AAL2 session is required to manage passkeys when MFA is enabled";
        return Err(AuthError::new(403, "insufficient_aal", said));
    }
    Ok(())
}

/// The caller, who registers a passkey : somebody, and not one of a single sign-on.
async fn registering(context: &Context, caller: &Caller) -> Result<Value> {
    let (user, session) = users::signed_in_self(context, caller).await?;
    if caller.claims.get("is_anonymous").and_then(Value::as_bool).unwrap_or(false) {
        let said = "Anonymous user not allowed to perform these actions";
        return Err(AuthError::new(403, "no_authorization", said));
    }
    if user["_sso"].as_bool().unwrap_or(false) {
        return Err(AuthError::new(422, "validation_failed", "SSO users cannot register passkeys"));
    }
    may_manage(&user, &session)?;
    Ok(user)
}

fn too_many() -> AuthError {
    AuthError::new(422, "too_many_passkeys", "Maximum number of passkeys reached")
}

/// The challenge and the credential an app sends to be verified.
fn answered(asked: &Asked, shape: &params::Shape, made: bool) -> Result<(String, Value)> {
    let mut body = params::of(asked, shape)?;
    let id = body.get("challenge_id").and_then(Value::as_str).unwrap_or_default().to_owned();
    if id.is_empty() {
        return Err(AuthError::validation("challenge_id is required"));
    }
    let credential = body.remove("credential").ok_or_else(|| AuthError::validation("credential is required"))?;
    if params::id(&id).is_err() {
        return Err(AuthError::validation("challenge_id must be a valid UUID"));
    }
    // (GoTrue uses up the challenge of an answer it can not read. Nobody can try a second one with it here either.)
    let credential = if webauthn::is_answer(&credential, made) { credential } else { Value::Null };
    Ok((id, credential))
}

fn unread() -> AuthError {
    AuthError::new(400, "webauthn_verification_failed", "Invalid credential response")
}

/// The JSON of a passkey (`PasskeyListItem`) : its name and when it was last used, when it has them.
fn passkey_json(alias: &str) -> String {
    format!(
        "json_strip_nulls(json_build_object('id', {alias}.id, 'friendly_name', nullif({alias}.friendly_name, ''), \
         'created_at', {created}, 'last_used_at', {used}))",
        created = ts(&format!("{alias}.created_at")),
        used = ts(&format!("{alias}.last_used_at")),
    )
}

/// Keeps a challenge : what checks the answer to it.
async fn keep_challenge(
    context: &Context,
    user_id: Option<&str>,
    kind: &str,
    challenge: &[u8],
    party: &RelyingParty,
) -> Result<String> {
    let id = uuid::Uuid::new_v4().to_string();
    let session = json!({
        "challenge": webauthn::b64(challenge),
        "rp_id": party.id,
        "rp_origins": party.origins,
        "user_id": user_id,
        "user_verification": "preferred",
    });
    context
        .sql(
            &format!(
                "{} INSERT INTO auth.webauthn_challenges (id, user_id, challenge_type, session_data, created_at, expires_at) \
                 VALUES ($1::uuid, $2::uuid, $3::text, $4::jsonb, now(), now() + make_interval(secs => $5::bigint))",
                super::without_old("webauthn_challenges", super::A_DAY_OLD)
            ),
            &[
                Some(id.clone()),
                user_id.map(str::to_owned),
                Some(kind.to_owned()),
                Some(session.to_string()),
                Some(CHALLENGE_SECONDS.to_string()),
            ],
        )
        .await
        .map_err(|error| AuthError::database("Database error saving challenge", &error))?;
    Ok(id)
}

/// Takes a challenge, once : its session, refused when it is of another kind, another user, or too old.
async fn take_challenge(context: &Context, id: &str, kind: &str, user_id: Option<&str>) -> Result<Value> {
    let taken = context
        .sql_json(
            "DELETE FROM auth.webauthn_challenges WHERE id = $1::uuid AND challenge_type = $2::text \
             AND user_id IS NOT DISTINCT FROM $3::uuid \
             RETURNING json_build_object('session', session_data, 'expired', expires_at < now())::text",
            &[Some(id.to_owned()), Some(kind.to_owned()), user_id.map(str::to_owned)],
        )
        .await
        .map_err(|error| AuthError::database("Database error consuming challenge", &error))?
        .ok_or_else(|| AuthError::new(400, "webauthn_challenge_not_found", "Challenge not found or already used"))?;
    if taken.get("expired").and_then(Value::as_bool).unwrap_or(true) {
        return Err(AuthError::new(400, "webauthn_challenge_expired", "Challenge has expired"));
    }
    Ok(taken.get("session").cloned().unwrap_or(Value::Null))
}

/// The challenge a session kept.
fn challenge_of(session: &Value) -> Vec<u8> {
    session.get("challenge").and_then(Value::as_str).and_then(webauthn::unb64).unwrap_or_default()
}

/// The credentials of a user, for a page to name : their ids alone, as Supabase Auth names them.
async fn credentials_of(context: &Context, user_id: &str) -> Result<Vec<Named>> {
    let sql = "SELECT encode(credential_id, 'hex') FROM auth.webauthn_credentials WHERE user_id = $1::uuid ORDER BY created_at";
    let found = context
        .sql(sql, &[Some(user_id.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error finding passkeys", &error))?;
    let named = |row: &Vec<Option<String>>| {
        let id = hex::decode(row.first()?.as_deref()?).ok()?;
        Some(Named { id, transports: Vec::new() })
    };
    Ok(found.rows.iter().filter_map(named).collect())
}

/// `/passkeys…`.
///
/// # Errors
///
/// Passkeys off, and what each step refuses.
pub(super) async fn route(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    path: &str,
    now: i64,
) -> Result<Reply> {
    if !settings.passkeys {
        return Err(AuthError::new(404, "passkey_disabled", "Passkeys are disabled"));
    }
    let party = party(settings);
    match (asked.method.as_str(), path) {
        ("POST", "/passkeys/registration/options") => {
            let user = registering(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            let name = field(&user, "email").or_else(|| field(&user, "phone")).unwrap_or_default();
            let display = field(&user["user_metadata"], "name").unwrap_or(name);
            let exclude = credentials_of(context, &user_id).await?;
            if exclude.len() >= MOST_PASSKEYS {
                return Err(too_many());
            }
            let challenge = webauthn::challenge();
            let selection = json!({ "residentKey": "required", "userVerification": "preferred" });
            let more = json!({ "authenticatorSelection": selection, "attestation": "none" });
            let handle = user_handle(&user_id);
            let options = webauthn::creation_options(&party, (&handle, name, display), &challenge, &exclude, more);
            let id = keep_challenge(context, Some(&user_id), "registration", &challenge, &party).await?;
            Ok(ok(&json!({ "challenge_id": id, "options": options, "expires_at": now + CHALLENGE_SECONDS })))
        }
        ("POST", "/passkeys/registration/verify") => {
            let user = registering(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            let (challenge, credential) = answered(asked, &params::PASSKEY_REGISTRATION, true)?;
            let session = take_challenge(context, &challenge, "registration", Some(&user_id)).await?;
            if credential.is_null() {
                return Err(unread());
            }
            let made = webauthn::verify_registration(&party, &challenge_of(&session), &credential, false)
                .map_err(|error| failed(&error))?;
            let kept = context
                .sql_json(
                    &format!(
                        "WITH person AS (SELECT id FROM auth.users WHERE id = $1::uuid FOR UPDATE), \
                         had AS (SELECT count(*) AS had FROM person, auth.webauthn_credentials c WHERE c.user_id = person.id), \
                         made AS (INSERT INTO auth.webauthn_credentials (id, user_id, credential_id, public_key, attestation_type, \
                           aaguid, sign_count, transports, backup_eligible, backed_up, friendly_name, created_at, updated_at) \
                         SELECT gen_random_uuid(), $1::uuid, decode($2, 'hex'), decode($3, 'hex'), $4::text, $5::uuid, $6::bigint, \
                           $7::jsonb, $8::boolean, $9::boolean, $10::text, now(), now() FROM had WHERE had < {MOST_PASSKEYS} \
                         RETURNING *) SELECT {}::text FROM made p",
                        passkey_json("p")
                    ),
                    &[
                        Some(user_id),
                        Some(hex::encode(&made.credential_id)),
                        Some(hex::encode(&made.public_key)),
                        Some(made.attestation_type.clone()),
                        Some(uuid::Uuid::from_bytes(made.aaguid).to_string()),
                        Some(made.sign_count.to_string()),
                        Some(json!(made.transports).to_string()),
                        Some(made.backup_eligible.to_string()),
                        Some(made.backed_up.to_string()),
                        Some(name_of(made.aaguid).to_owned()),
                    ],
                )
                .await
                .map_err(|error| {
                    if error.code() == Some("23505") {
                        AuthError::new(422, "webauthn_credential_exists", "This credential is already registered")
                    } else {
                        AuthError::database("Database error creating passkey", &error)
                    }
                })?
                .ok_or_else(too_many)?;
            let noted = Entry::of(&Actor::user(&user), audit::PASSKEY_CREATED, json!({ "passkey_id": kept["id"] }));
            audit::note(context, settings, &[noted.from(asked)]).await;
            Ok(ok(&kept))
        }
        ("POST", "/passkeys/authentication/options") => {
            let challenge = webauthn::challenge();
            let options = webauthn::request_options(&party, &challenge, &[], Some("preferred"));
            let id = keep_challenge(context, None, "authentication", &challenge, &party).await?;
            Ok(ok(&json!({ "challenge_id": id, "options": options, "expires_at": now + CHALLENGE_SECONDS })))
        }
        ("POST", "/passkeys/authentication/verify") => {
            let (challenge, credential) = answered(asked, &params::PASSKEY_AUTHENTICATION, false)?;
            let session = take_challenge(context, &challenge, "authentication", None).await?;
            if credential.is_null() {
                return Err(unread());
            }
            let unknown = || failed(&webauthn::Refused("nobody here has this passkey".to_owned()));
            let id = webauthn::credential_id_of(&credential).ok_or_else(unread)?;
            let kept = context
                .sql_json(
                    "SELECT json_build_object('id', id, 'user_id', user_id, 'public_key', encode(public_key, 'hex'), \
                     'sign_count', sign_count)::text FROM auth.webauthn_credentials WHERE credential_id = decode($1, 'hex')",
                    &[Some(hex::encode(&id))],
                )
                .await
                .map_err(|error| AuthError::database("Database error loading passkey", &error))?
                .ok_or_else(unknown)?;
            let user_id = field(&kept, "user_id").unwrap_or_default().to_owned();
            let public_key = field(&kept, "public_key").and_then(|key| hex::decode(key).ok()).unwrap_or_default();
            let count = kept["sign_count"].as_u64().and_then(|count| u32::try_from(count).ok()).unwrap_or(0);
            let asserted =
                webauthn::verify_assertion(&party, &challenge_of(&session), &credential, &public_key, count, false)
                    .map_err(|error| failed(&error))?;
            // A passkey says whose it is : it has to, as nobody said who signs in.
            if !asserted.user_handle.as_ref().is_some_and(|handle| is_handle_of(handle, &user_id)) {
                return Err(failed(&webauthn::Refused("the passkey is of another user".to_owned())));
            }
            if asserted.clone_warning {
                tracing::warn!(user_id, "the counter of a passkey did not go up : it may have been copied");
            }
            let user = users::raw_user(context, &user_id).await?.ok_or_else(unknown)?;
            let refused = |code: &str, said: &str| Err(AuthError::new(403, code, said));
            if field(&user, "email").is_some() && field(&user, "email_confirmed_at").is_none() {
                return refused("email_not_confirmed", "Email not confirmed");
            }
            if field(&user, "phone").is_some() && field(&user, "phone_confirmed_at").is_none() {
                return refused("phone_not_confirmed", "Phone not confirmed");
            }
            if super::sessions::is_banned(&user) {
                return refused("user_banned", "User is banned");
            }
            context
                .sql(
                    "UPDATE auth.webauthn_credentials SET sign_count = $2::bigint, backed_up = $3::boolean, last_used_at = now(), \
                     updated_at = now() WHERE id = $1::uuid",
                    &[
                        field(&kept, "id").map(str::to_owned),
                        Some(asserted.sign_count.to_string()),
                        Some(asserted.backed_up.to_string()),
                    ],
                )
                .await
                .map_err(|error| AuthError::database("Database error updating passkey", &error))?;
            let noted = Entry::of(&Actor::user(&user), audit::LOGIN, json!({ "passkey_id": kept["id"] })).from(asked);
            super::sessions::issue_noted(context, settings, asked, &user_id, "passkey", noted, now).await
        }
        ("GET", "/passkeys") => {
            let user = users::signed_in_user(context, caller).await?;
            list(context, field(&user, "id").unwrap_or_default()).await
        }
        (
            _,
            "/passkeys"
            | "/passkeys/registration/options"
            | "/passkeys/registration/verify"
            | "/passkeys/authentication/options"
            | "/passkeys/authentication/verify",
        ) => Ok(no_method()),
        (method, rest) => {
            let passkey = rest.trim_start_matches("/passkeys/");
            if passkey.contains('/') {
                return Ok(nowhere(path));
            }
            if !matches!(method, "PATCH" | "DELETE") {
                return Ok(no_method());
            }
            let (user, session) = users::signed_in_self(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            if method == "DELETE" {
                may_manage(&user, &session)?;
                let gone = remove(context, &user_id, passkey).await?;
                let about = json!({ "passkey_id": passkey });
                let noted = Entry::of(&Actor::user(&user), audit::PASSKEY_DELETED, about).from(asked);
                audit::note(context, settings, &[noted]).await;
                return Ok(gone);
            }
            if params::id(passkey).is_err() {
                return Err(not_found());
            }
            let body = params::of(asked, &params::PASSKEY_UPDATE)?;
            let name = body.get("friendly_name").and_then(Value::as_str).unwrap_or_default();
            if name.is_empty() {
                return Err(AuthError::validation("friendly_name is required"));
            }
            if name.chars().count() > MOST_NAME {
                return Err(AuthError::validation(format!("friendly_name must be {MOST_NAME} characters or less")));
            }
            let renamed = context
                .sql_json(
                    &format!(
                        "WITH changed AS (UPDATE auth.webauthn_credentials SET friendly_name = $3::text, updated_at = now() \
                         WHERE id = $1::uuid AND user_id = $2::uuid RETURNING *) SELECT {}::text FROM changed p",
                        passkey_json("p")
                    ),
                    &[Some(passkey.to_owned()), Some(user_id), Some(name.to_owned())],
                )
                .await
                .map_err(|error| AuthError::database("Database error updating passkey", &error))?
                .ok_or_else(not_found)?;
            let noted = Entry::of(&Actor::user(&user), audit::PASSKEY_UPDATED, json!({ "passkey_id": renamed["id"] }));
            audit::note(context, settings, &[noted.from(asked)]).await;
            Ok(ok(&renamed))
        }
    }
}

/// The passkeys of a user, oldest first.
async fn list(context: &Context, user_id: &str) -> Result<Reply> {
    let listed = context
        .sql_json(
            &format!(
                "SELECT coalesce(json_agg({} ORDER BY p.created_at), '[]')::text FROM auth.webauthn_credentials p WHERE p.user_id = $1::uuid",
                passkey_json("p")
            ),
            &[Some(user_id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding passkeys", &error))?
        .unwrap_or_else(|| json!([]));
    Ok(ok(&listed))
}

/// A passkey of a user goes.
async fn remove(context: &Context, user_id: &str, passkey: &str) -> Result<Reply> {
    if params::id(passkey).is_err() {
        return Err(not_found());
    }
    let gone = context
        .sql(
            "DELETE FROM auth.webauthn_credentials WHERE id = $1::uuid AND user_id = $2::uuid RETURNING id",
            &[Some(passkey.to_owned()), Some(user_id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error deleting passkey", &error))?;
    if gone.rows.is_empty() {
        return Err(not_found());
    }
    Ok(Reply { status: 204, headers: Vec::new(), body: bytes::Bytes::new() })
}

/// `/admin/users/{id}/passkeys[/{passkey}]` : the user, and the passkey.
pub(super) fn admin_path(rest: &str) -> Option<(String, Option<String>)> {
    let rest = rest.strip_prefix("/users/")?;
    let (user, after) = rest.split_once('/')?;
    let after = after.strip_prefix("passkeys")?;
    let passkey = after.strip_prefix('/').filter(|id| !id.is_empty()).map(str::to_owned);
    if !after.is_empty() && passkey.is_none() {
        return None;
    }
    Some((user.to_owned(), passkey))
}

/// The passkeys of a user for the service role : `GET` lists them, `DELETE` removes one.
///
/// # Errors
///
/// An id which is no UUID, a passkey which is not the user's.
pub(super) async fn admin(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    path: (String, Option<String>),
) -> Result<Reply> {
    let (user, passkey) = path;
    super::admin::user_of(context, &user).await?;
    match (asked.method.as_str(), passkey) {
        ("GET", None) => list(context, &user).await,
        ("DELETE", Some(passkey)) => {
            let gone = remove(context, &user, &passkey).await?;
            let about = json!({ "passkey_id": passkey, "user_id": user });
            let noted = Entry::of(&Actor::server(caller), audit::PASSKEY_DELETED, about).from(asked);
            audit::note(context, settings, &[noted]).await;
            Ok(gone)
        }
        _ => Ok(no_method()),
    }
}

#[cfg(test)]
#[path = "passkeys_tests.rs"]
mod tests;
