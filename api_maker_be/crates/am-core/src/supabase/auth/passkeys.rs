//! Passkeys (`[auth.passkey] enabled`, `[auth.webauthn]`), as supabase-js asks for them : a signed-in user registers
//! one (`POST /passkeys/registration/options`, then `…/verify` with what the browser made), anyone signs in with one
//! (`POST /passkeys/authentication/options`, then `…/verify`), and a user lists, renames and removes its own
//! (`GET /passkeys`, `PATCH|DELETE /passkeys/{id}`) ; the service role lists and removes a user's
//! (`/admin/users/{id}/passkeys`).
//!
//! On GoTrue's own tables : `auth.webauthn_challenges` (a challenge lives five minutes and is used once) and
//! `auth.webauthn_credentials` (the id of a credential and its public key in COSE, as the authenticator wrote them).
//! Passkeys are discoverable : a person signs in without saying who they are, the passkey says it.

use serde_json::{Map, Value, json};

use super::users::{self, field, ts};
use super::{AuthError, Result, Settings, ok, text};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};
use crate::webauthn::{self, Named, RelyingParty};

/// How long a challenge lives.
const CHALLENGE_SECONDS: i64 = 300;
/// The longest name of a passkey.
const MOST_NAME: usize = 120;

/// Who passkeys are made for.
pub(super) fn party(settings: &Settings) -> RelyingParty {
    RelyingParty {
        id: settings.webauthn.rp_id.clone(),
        name: settings.webauthn.rp_display_name.clone(),
        origins: settings.webauthn.rp_origins.clone(),
    }
}

/// The handle of a user an authenticator keeps : the 16 bytes of its id.
pub(super) fn user_handle(user_id: &str) -> Vec<u8> {
    uuid::Uuid::parse_str(user_id).map(|id| id.as_bytes().to_vec()).unwrap_or_else(|_| user_id.as_bytes().to_vec())
}

fn failed(error: &webauthn::Refused) -> AuthError {
    AuthError::new(400, "webauthn_verification_failed", format!("WebAuthn verification failed: {}", error.0))
}

fn not_found() -> AuthError {
    AuthError::new(404, "passkey_not_found", "Passkey not found")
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
            "INSERT INTO auth.webauthn_challenges (id, user_id, challenge_type, session_data, created_at, expires_at) \
             VALUES ($1::uuid, $2::uuid, $3::text, $4::jsonb, now(), now() + make_interval(secs => $5::bigint))",
            &[
                Some(id.clone()),
                user_id.map(str::to_owned),
                Some(kind.to_owned()),
                Some(session.to_string()),
                Some(CHALLENGE_SECONDS.to_string()),
            ],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error saving challenge: {error}")))?;
    Ok(id)
}

/// Takes a challenge, once : its session, refused when it is of another kind, another user, or too old.
async fn take_challenge(context: &Context, id: Option<&str>, kind: &str, user_id: Option<&str>) -> Result<Value> {
    let id = id
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
        .ok_or_else(|| AuthError::new(404, "webauthn_challenge_not_found", "Challenge not found"))?;
    let taken = context
        .sql_json(
            "DELETE FROM auth.webauthn_challenges WHERE id = $1::uuid AND challenge_type = $2::text \
             RETURNING json_build_object('user_id', user_id, 'session', session_data, 'expired', expires_at < now())::text",
            &[Some(id.to_owned()), Some(kind.to_owned())],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error finding challenge: {error}")))?
        .ok_or_else(|| AuthError::new(404, "webauthn_challenge_not_found", "Challenge not found"))?;
    if taken.get("user_id").and_then(Value::as_str) != user_id {
        return Err(AuthError::new(404, "webauthn_challenge_not_found", "Challenge not found"));
    }
    if taken.get("expired").and_then(Value::as_bool).unwrap_or(true) {
        return Err(AuthError::new(422, "webauthn_challenge_expired", "Challenge has expired"));
    }
    Ok(taken.get("session").cloned().unwrap_or(Value::Null))
}

/// The challenge a session kept.
fn challenge_of(session: &Value) -> Vec<u8> {
    session.get("challenge").and_then(Value::as_str).and_then(webauthn::unb64).unwrap_or_default()
}

/// The credentials of a user, for a page to name.
async fn credentials_of(context: &Context, user_id: &str) -> Result<Vec<Named>> {
    let found = context
        .sql(
            "SELECT encode(credential_id, 'hex'), transports::text FROM auth.webauthn_credentials WHERE user_id = $1::uuid ORDER BY created_at",
            &[Some(user_id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error finding passkeys: {error}")))?;
    Ok(found
        .rows
        .iter()
        .filter_map(|row| {
            let id = hex::decode(row.first().cloned().flatten()?).ok()?;
            let transports = row
                .get(1)
                .cloned()
                .flatten()
                .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
                .unwrap_or_default();
            Some(Named { id, transports })
        })
        .collect())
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
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    if !settings.passkeys {
        return Err(AuthError::new(404, "passkey_disabled", "Passkeys are disabled"));
    }
    let party = party(settings);
    match (asked.method.as_str(), path) {
        ("POST", "/passkeys/registration/options") => {
            let user = users::signed_in_user(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            let name = field(&user, "email")
                .filter(|email| !email.is_empty())
                .or_else(|| field(&user, "phone").filter(|phone| !phone.is_empty()))
                .unwrap_or(&user_id)
                .to_owned();
            let display = user["user_metadata"]
                .get("full_name")
                .or_else(|| user["user_metadata"].get("name"))
                .and_then(Value::as_str)
                .unwrap_or(&name)
                .to_owned();
            let challenge = webauthn::challenge();
            let exclude = credentials_of(context, &user_id).await?;
            let options = webauthn::creation_options(
                &party,
                &user_handle(&user_id),
                &name,
                &display,
                &challenge,
                &exclude,
                "required",
                "preferred",
            );
            let id = keep_challenge(context, Some(&user_id), "registration", &challenge, &party).await?;
            Ok(ok(&json!({ "challenge_id": id, "options": options, "expires_at": now + CHALLENGE_SECONDS })))
        }
        ("POST", "/passkeys/registration/verify") => {
            let user = users::signed_in_user(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            let session = take_challenge(context, text(body, "challenge_id"), "registration", Some(&user_id)).await?;
            let credential = body.get("credential").cloned().unwrap_or(Value::Null);
            let made = webauthn::verify_registration(&party, &challenge_of(&session), &credential, false)
                .map_err(|error| failed(&error))?;
            let friendly = text(body, "friendly_name").map(str::to_owned).unwrap_or_default();
            let kept = context
                .sql_json(
                    &format!(
                        "WITH taken AS (SELECT 1 FROM auth.webauthn_credentials WHERE credential_id = decode($2, 'hex')), \
                         made AS (INSERT INTO auth.webauthn_credentials (id, user_id, credential_id, public_key, attestation_type, \
                           aaguid, sign_count, transports, backup_eligible, backed_up, friendly_name, created_at, updated_at) \
                         SELECT gen_random_uuid(), $1::uuid, decode($2, 'hex'), decode($3, 'hex'), $4::text, $5::uuid, $6::bigint, \
                           $7::jsonb, $8::boolean, $9::boolean, $10::text, now(), now() WHERE NOT EXISTS (SELECT 1 FROM taken) \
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
                        Some(friendly),
                    ],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error saving passkey: {error}")))?
                .ok_or_else(|| AuthError::new(422, "passkey_already_exists", "This passkey is already registered"))?;
            Ok(ok(&kept))
        }
        ("POST", "/passkeys/authentication/options") => {
            let challenge = webauthn::challenge();
            let options = webauthn::request_options(&party, &challenge, &[], "preferred");
            let id = keep_challenge(context, None, "authentication", &challenge, &party).await?;
            Ok(ok(&json!({ "challenge_id": id, "options": options, "expires_at": now + CHALLENGE_SECONDS })))
        }
        ("POST", "/passkeys/authentication/verify") => {
            let session = take_challenge(context, text(body, "challenge_id"), "authentication", None).await?;
            let credential = body.get("credential").cloned().unwrap_or(Value::Null);
            let id = webauthn::credential_id_of(&credential).ok_or_else(not_found)?;
            let kept = context
                .sql_json(
                    "SELECT json_build_object('id', id, 'user_id', user_id, 'public_key', encode(public_key, 'hex'), \
                     'sign_count', sign_count)::text FROM auth.webauthn_credentials WHERE credential_id = decode($1, 'hex')",
                    &[Some(hex::encode(&id))],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error finding passkey: {error}")))?
                .ok_or_else(not_found)?;
            let user_id = kept.get("user_id").and_then(Value::as_str).unwrap_or_default().to_owned();
            let public_key = kept
                .get("public_key")
                .and_then(Value::as_str)
                .and_then(|key| hex::decode(key).ok())
                .unwrap_or_default();
            let count =
                kept.get("sign_count").and_then(Value::as_u64).and_then(|count| u32::try_from(count).ok()).unwrap_or(0);
            let asserted =
                webauthn::verify_assertion(&party, &challenge_of(&session), &credential, &public_key, count, false)
                    .map_err(|error| failed(&error))?;
            if asserted.user_handle.as_ref().is_some_and(|handle| *handle != user_handle(&user_id)) {
                return Err(failed(&webauthn::Refused("the passkey is of another user".to_owned())));
            }
            if asserted.clone_warning {
                tracing::warn!(user_id, "the counter of a passkey did not go up : it may have been copied");
            }
            context
                .sql(
                    "UPDATE auth.webauthn_credentials SET sign_count = $2::bigint, backed_up = $3::boolean, last_used_at = now(), \
                     updated_at = now() WHERE id = $1::uuid",
                    &[
                        kept.get("id").and_then(Value::as_str).map(str::to_owned),
                        Some(asserted.sign_count.to_string()),
                        Some(asserted.backed_up.to_string()),
                    ],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error updating passkey: {error}")))?;
            let user = users::raw_user(context, &user_id).await?.ok_or_else(not_found)?;
            if user.get("_banned").and_then(Value::as_bool).unwrap_or(false) {
                return Err(AuthError::new(403, "user_banned", "User is banned"));
            }
            super::sessions::issue(context, settings, asked, &user_id, "passkey", None, now).await
        }
        ("GET", "/passkeys") => {
            let user = users::signed_in_user(context, caller).await?;
            list(context, field(&user, "id").unwrap_or_default()).await
        }
        (method, rest) => {
            let Some(passkey) = rest.strip_prefix("/passkeys/").filter(|id| uuid::Uuid::parse_str(id).is_ok()) else {
                return Err(AuthError::new(404, "not_found", "Not Found"));
            };
            let user = users::signed_in_user(context, caller).await?;
            let user_id = field(&user, "id").unwrap_or_default().to_owned();
            match method {
                "PATCH" => {
                    let name = text(body, "friendly_name").unwrap_or_default();
                    if name.chars().count() > MOST_NAME {
                        return Err(AuthError::validation(format!(
                            "friendly_name is longer than {MOST_NAME} characters"
                        )));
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
                        .map_err(|error| AuthError::unexpected(format!("Database error updating passkey: {error}")))?
                        .ok_or_else(not_found)?;
                    Ok(ok(&renamed))
                }
                "DELETE" => remove(context, &user_id, passkey).await,
                _ => Err(AuthError::new(404, "not_found", "Not Found")),
            }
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
        .map_err(|error| AuthError::unexpected(format!("Database error finding passkeys: {error}")))?
        .unwrap_or_else(|| json!([]));
    Ok(ok(&listed))
}

/// A passkey of a user goes.
async fn remove(context: &Context, user_id: &str, passkey: &str) -> Result<Reply> {
    let gone = context
        .sql(
            "DELETE FROM auth.webauthn_credentials WHERE id = $1::uuid AND user_id = $2::uuid RETURNING id",
            &[Some(passkey.to_owned()), Some(user_id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error deleting passkey: {error}")))?;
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
pub(super) async fn admin(context: &Context, method: &str, path: (String, Option<String>)) -> Result<Reply> {
    let (user, passkey) = path;
    if uuid::Uuid::parse_str(&user).is_err() {
        return Err(AuthError::new(404, "user_not_found", "User not found"));
    }
    match (method, passkey) {
        ("GET", None) => list(context, &user).await,
        ("DELETE", Some(passkey)) if uuid::Uuid::parse_str(&passkey).is_ok() => remove(context, &user, &passkey).await,
        _ => Err(AuthError::new(404, "not_found", "Not Found")),
    }
}

#[cfg(test)]
#[path = "passkeys_tests.rs"]
mod tests;
