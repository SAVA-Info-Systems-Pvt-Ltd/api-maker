//! A security key or a passkey as the second factor (`[auth.mfa.web_authn]`) : the first challenge of a factor asks the browser
//! to make a credential (`create`), the next ones to sign with it (`request`) ; a verified one raises the session with
//! `mfa/webauthn`.
//!
//! The credential is kept in the factor (`web_authn_credential`) as GoTrue keeps it, so that a key which was enrolled there
//! still opens the account here, and the other way round. The ones API Maker kept in its own form before are still read.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::mfa::{self, CHALLENGE_SECONDS, Of};
use super::users::field;
use super::{AuthError, Result, Settings, ok, params, passkeys, redirects};
use crate::supabase::{Asked, Context, Reply};
use crate::webauthn::cbor::{self, Cbor};
use crate::webauthn::{self, Named, RelyingParty};

/// The way of a session one of them raised.
const METHOD: &str = "mfa/webauthn";

/// Who the credentials of a project are for. `[auth.webauthn]` says it. Where it is not set, it is the page the browser is on
/// (`rpId` and `rpOrigins`, which supabase-js tells), when it is one the settings let people come back to : else anybody could
/// have a person sign for a page of their own. What a request names beside the settings does not count.
fn party_of(settings: &Settings, body: &Map<String, Value>) -> RelyingParty {
    let party = passkeys::party(settings);
    if settings.webauthn.set {
        return party;
    }
    let asked = body.get("webauthn").and_then(Value::as_object);
    let id = asked.and_then(|asked| asked.get("rpId")).and_then(Value::as_str).filter(|id| !id.is_empty());
    let origins = asked.and_then(|asked| asked.get("rpOrigins")).and_then(Value::as_array);
    let (Some(id), Some(origins)) = (id, origins) else { return party };
    let origins: Vec<String> = origins
        .iter()
        .filter_map(Value::as_str)
        .filter(|origin| {
            let host = url::Url::parse(origin).ok().and_then(|url| url.host_str().map(str::to_owned));
            let of_the_id =
                host.is_some_and(|host| host == id || host.strip_suffix(id).is_some_and(|rest| rest.ends_with('.')));
            of_the_id && redirects::allowed(&settings.site_url, &settings.redirect_urls, origin)
        })
        .map(str::to_owned)
        .collect();
    if origins.is_empty() { party } else { RelyingParty { id: id.to_owned(), origins, ..party } }
}

/// A credential of a factor : what checks a signature with it.
struct Kept {
    id: Vec<u8>,
    key: Vec<u8>,
    count: u32,
    transports: Vec<String>,
}

impl Kept {
    /// The one a factor holds, in GoTrue's form, or in the one API Maker had.
    fn of(credential: &Value) -> Option<Self> {
        let bytes = |name: &str| credential[name].as_str().and_then(webauthn::unb64);
        let count = credential["authenticator"]["signCount"].as_u64().or_else(|| credential["sign_count"].as_u64());
        let transports = credential["transport"].as_array().or_else(|| credential["transports"].as_array());
        let transports = transports.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        Some(Self {
            transports,
            id: bytes("id")?,
            key: bytes("publicKey").or_else(|| bytes("public_key"))?,
            count: count.and_then(|count| u32::try_from(count).ok()).unwrap_or(0),
        })
    }
}

/// Bytes in Base64, `null` for none.
fn in_base64(bytes: Option<&[u8]>) -> Value {
    bytes.map_or(Value::Null, |bytes| json!(STANDARD.encode(bytes)))
}

/// Some fields of a value : the ones which are there.
fn of_fields(value: &Value, names: &[&str]) -> Map<String, Value> {
    names
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), value.get(name).filter(|value| !value.is_null())?.clone())))
        .collect()
}

/// A value of CBOR in JSON, its bytes in Base64.
fn of_cbor(value: &Cbor) -> Value {
    match value {
        Cbor::Integer(number) => i64::try_from(*number).map_or(Value::Null, Value::from),
        Cbor::Bytes(bytes) => in_base64(Some(bytes)),
        Cbor::Text(text) => json!(text),
        Cbor::Array(items) => items.iter().map(of_cbor).collect(),
        Cbor::Map(pairs) => Value::Object(
            pairs
                .iter()
                .filter_map(
                    |(key, value)| if let Cbor::Text(key) = key { Some((key.clone(), of_cbor(value))) } else { None },
                )
                .collect(),
        ),
        Cbor::Tag(_, inner) => of_cbor(inner),
        Cbor::Bool(flag) => json!(flag),
        Cbor::Float(number) => json!(number),
        Cbor::Null => Value::Null,
    }
}

/// What an authenticator says of itself, read.
fn authenticator_told(data: &[u8]) -> Option<Value> {
    let (party, rest) = data.split_at_checked(32)?;
    let (head, rest) = rest.split_at_checked(5)?;
    let count = u32::from_be_bytes(head[1..].try_into().ok()?);
    let (mut attested, mut rest) = (json!({ "aaguid": null, "credential_id": null, "public_key": null }), rest);
    if head[0] & 0x40 != 0 {
        let (aaguid, after) = rest.split_at_checked(16)?;
        let (length, after) = after.split_at_checked(2)?;
        let (id, after) = after.split_at_checked(usize::from(u16::from_be_bytes(length.try_into().ok()?)))?;
        let (_, used) = cbor::decode_prefix(after).ok()?;
        let (key, after) = after.split_at_checked(used)?;
        attested = json!({
            "aaguid": in_base64(Some(aaguid)),
            "credential_id": in_base64(Some(id)),
            "public_key": in_base64(Some(key)),
        });
        rest = after;
    }
    let more = (head[0] & 0x80 != 0).then_some(rest);
    Some(json!({
        "rpid": in_base64(Some(party)), "flags": head[0], "sign_count": count, "att_data": attested, "ext_data": in_base64(more),
    }))
}

/// The answer of a browser as Supabase Auth keeps the last one of a factor (`last_webauthn_challenge_data`), which a project may
/// check once more itself : as it came, and read.
fn answer_told(answer: &Value, made: bool) -> Option<Value> {
    let given = &answer["response"];
    let bytes = |name: &str| given[name].as_str().and_then(webauthn::unb64);
    let client: Value = serde_json::from_slice(&bytes("clientDataJSON")?).ok()?;
    let mut said = of_fields(&client, &["type", "challenge", "origin", "topOrigin"]);
    if client["crossOrigin"] == true {
        said.insert("crossOrigin".to_owned(), json!(true));
    }
    let mut read = json!({ "CollectedClientData": said });
    let mut raw = of_fields(given, &["clientDataJSON", "authenticatorData"]);
    if made {
        let Cbor::Map(object) = cbor::decode(&bytes("attestationObject")?).ok()? else { return None };
        let part = |name: &str| {
            object.iter().find(|(key, _)| matches!(key, Cbor::Text(key) if key == name)).map(|(_, value)| value)
        };
        let Some(Cbor::Bytes(data)) = part("authData") else { return None };
        let mut attested = json!({ "AuthData": authenticator_told(data)?, "authData": in_base64(Some(data)), "fmt": part("fmt").map(of_cbor) });
        if let Some(statement) =
            part("attStmt").map(of_cbor).filter(|statement| statement.as_object().is_some_and(|map| !map.is_empty()))
        {
            attested["attStmt"] = statement;
        }
        read["AttestationObject"] = attested;
        read["Transports"] = given["transports"].clone();
        raw.extend(of_fields(given, &["attestationObject", "transports"]));
        for name in ["authenticatorData", "publicKey"] {
            raw.insert(name.to_owned(), given[name].clone());
        }
        raw.insert("publicKeyAlgorithm".to_owned(), json!(given["publicKeyAlgorithm"].as_i64().unwrap_or(0)));
    } else {
        read["AuthenticatorData"] = authenticator_told(&bytes("authenticatorData")?)?;
        read["Signature"] = in_base64(bytes("signature").as_deref());
        read["UserHandle"] = in_base64(bytes("userHandle").as_deref());
        raw.extend(of_fields(given, &["signature", "userHandle"]));
    }
    let id = answer["rawId"].as_str().and_then(webauthn::unb64)?;
    let mut both = of_fields(answer, &["authenticatorAttachment"]);
    if let Some(more) = answer["clientExtensionResults"].as_object().filter(|more| !more.is_empty()) {
        both.insert("clientExtensionResults".to_owned(), json!(more));
    }
    let mut whole = of_fields(answer, &["id", "type", "rawId"]);
    whole.insert("response".to_owned(), Value::Object(raw));
    whole.extend(both.clone());
    let mut told = json!({ "ID": answer["id"], "Type": answer["type"], "rawId": in_base64(Some(&id)), "Response": read, "Raw": whole });
    for (name, value) in both {
        told[name] = value;
    }
    Some(told)
}

/// Keeps the last challenge of a factor, and how it was answered. (A database of an older Supabase has no place for it.)
async fn keep_last(context: &Context, factor_id: &str, challenge: &Value, kind: &str, response: &Value) {
    let Some(answer) = answer_told(response, kind == "create") else { return };
    let session = of_fields(
        &challenge["session"],
        &["challenge", "rpId", "user_id", "allowed_credentials", "expires", "userVerification", "credParams"],
    );
    let told = json!({
        "challenge": {
            "challenge_id": challenge["id"],
            "factor_id": factor_id,
            "created_at": challenge["created"],
            "ip_address": challenge["address"],
            "web_authn_session_data": session,
        },
        "type": kind,
        "credential_response": answer,
    });
    let sql = "UPDATE auth.mfa_factors SET last_webauthn_challenge_data = $2::jsonb WHERE id = $1::uuid";
    if let Err(error) = context.sql(sql, &[Some(factor_id.to_owned()), Some(told.to_string())]).await {
        tracing::info!(%error, "the last challenge of a WebAuthn factor is not kept");
    }
}

/// The credentials of the verified factors of a user.
async fn credentials_of(context: &Context, of: Of<'_>) -> Result<Vec<Kept>> {
    let found = context
        .sql(
            "SELECT web_authn_credential::text FROM auth.mfa_factors WHERE user_id = $1::uuid AND factor_type = 'webauthn' \
             AND status = 'verified' ORDER BY created_at",
            &[Some(of.id().to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding factors", &error))?;
    let read =
        |row: &Vec<Option<String>>| serde_json::from_str(row.first()?.as_deref()?).ok().as_ref().and_then(Kept::of);
    Ok(found.rows.iter().filter_map(read).collect())
}

/// `POST /factors/{id}/challenge` : the options of the browser, to make the credential of a new factor or to sign with one.
pub(super) async fn challenge(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    of: Of<'_>,
    factor: &Value,
    now: i64,
) -> Result<Reply> {
    let body = params::of(asked, &params::CHALLENGE)?;
    let party = party_of(settings, &body);
    let challenge = webauthn::challenge();
    let kept = credentials_of(context, of).await?;
    let (kind, options, of_kind) = if factor["status"] == "verified" {
        let named = |credential: Kept| Named { id: credential.id, transports: credential.transports };
        let named: Vec<Named> = kept.into_iter().map(named).collect();
        let allowed: Vec<Value> = named.iter().map(|one| in_base64(Some(&one.id))).collect();
        let options = webauthn::request_options(&party, &challenge, &named, None);
        ("request", options, ("allowed_credentials", Value::Array(allowed)))
    } else {
        // One this person has already is not made again.
        let transports = || vec!["usb".to_owned(), "nfc".to_owned()];
        let had: Vec<Named> =
            kept.into_iter().map(|credential| Named { id: credential.id, transports: transports() }).collect();
        let name = field(of.user, "email").unwrap_or_default();
        let handle = passkeys::user_handle(of.id());
        let more = json!({ "authenticatorSelection": {} });
        let options = webauthn::creation_options(&party, (&handle, name, name), &challenge, &had, more);
        let algorithms = options["pubKeyCredParams"].clone();
        ("create", options, ("credParams", algorithms))
    };
    let expires = chrono::DateTime::from_timestamp(now + CHALLENGE_SECONDS, 0).unwrap_or_default();
    let mut session = json!({
        "challenge": webauthn::b64(&challenge),
        "type": kind,
        "rpId": party.id,
        "rpOrigins": party.origins,
        "user_id": STANDARD.encode(of.id()),
        "expires": expires.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        "userVerification": "",
    });
    session[of_kind.0] = of_kind.1;
    let id =
        mfa::keep_challenge(context, asked, field(factor, "id").unwrap_or_default(), (None, Some(&session))).await?;
    Ok(ok(&json!({
        "id": id,
        "type": "webauthn",
        "expires_at": now + CHALLENGE_SECONDS,
        "webauthn": { "type": kind, "credential_options": { "publicKey": options } },
    })))
}

/// `POST /factors/{id}/verify` : the credential the browser made is kept, or what it signed is checked with it ; the session
/// is raised.
pub(super) async fn verify(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    of: Of<'_>,
    factor: &Value,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    let factor_id = field(factor, "id").unwrap_or_default();
    let answer = body.get("webauthn").ok_or_else(|| AuthError::validation("WebAuthn config required"))?;
    let kind = answer["type"].as_str().unwrap_or_default();
    if !matches!(kind, "create" | "request") {
        return Err(AuthError::validation("WebAuthn type must be create or request"));
    }
    let response = answer
        .get("credential_response")
        .filter(|response| !response.is_null())
        .ok_or_else(|| AuthError::validation("credential_response required"))?;
    let challenge_id = body.get("challenge_id").and_then(Value::as_str).unwrap_or_default();
    let challenge = mfa::challenge_of(context, asked, factor_id, challenge_id).await?;
    let session = &challenge["session"];
    let party = RelyingParty {
        id: session["rpId"].as_str().unwrap_or_default().to_owned(),
        name: settings.webauthn.rp_display_name.clone(),
        origins: session["rpOrigins"]
            .as_array()
            .map(|origins| origins.iter().filter_map(Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default(),
    };
    let expected = session["challenge"].as_str().and_then(webauthn::unb64).unwrap_or_default();
    let refused = |why: &str| {
        tracing::info!(why, "a WebAuthn factor was not verified");
        AuthError::unexpected(if kind == "create" {
            "Unexpected failure, please check server logs for more information"
        } else {
            "Failed to validate WebAuthn MFA response"
        })
    };
    if !webauthn::is_answer(response, kind == "create") {
        return Err(AuthError::validation("Invalid credential_response"));
    }
    // What was asked for is what is answered : a new credential never takes the place of the one of a factor which counts.
    if session["type"].as_str() != Some(kind) || (kind == "create") == (factor["status"] == "verified") {
        return Err(refused("the answer is not of the kind which was asked for"));
    }
    let credential = if kind == "create" {
        let made =
            webauthn::verify_registration(&party, &expected, response, false).map_err(|error| refused(&error.0))?;
        let kept = json!({
            "id": STANDARD.encode(&made.credential_id),
            "publicKey": STANDARD.encode(&made.public_key),
            "attestationType": made.attestation_type,
            "attestationFormat": made.attestation_type,
            "transport": made.transports,
            "flags": {
                "userPresent": true,
                "userVerified": made.user_verified,
                "backupEligible": made.backup_eligible,
                "backupState": made.backed_up,
            },
            "authenticator": {
                "AAGUID": STANDARD.encode(made.aaguid),
                "signCount": made.sign_count,
                "cloneWarning": false,
                "attachment": response["authenticatorAttachment"].as_str().unwrap_or_default(),
            },
        });
        (kept, Some(uuid::Uuid::from_bytes(made.aaguid).to_string()))
    } else {
        let id = webauthn::credential_id_of(response);
        let kept = credentials_of(context, of).await?;
        let kept = kept
            .iter()
            .find(|kept| Some(&kept.id) == id.as_ref())
            .ok_or_else(|| refused("the credential is of no factor of this person"))?;
        let asserted = webauthn::verify_assertion(&party, &expected, response, &kept.key, kept.count, false)
            .map_err(|error| refused(&error.0))?;
        if asserted.user_handle.as_ref().is_some_and(|handle| !passkeys::is_handle_of(handle, of.id())) {
            return Err(refused("the credential is of another person"));
        }
        // (A credential in the older form has its count beside its key.)
        (json!({ "signCount": asserted.sign_count, "id": STANDARD.encode(&kept.id) }), None)
    };
    let token = mfa::token_of_raised(context, settings, of, METHOD, now).await?;
    let (credential, aaguid) = credential;
    let (sql, values) = if kind == "create" {
        (
            "UPDATE auth.mfa_factors SET web_authn_credential = $2::jsonb, web_authn_aaguid = $3::uuid, updated_at = now() \
             WHERE id = $1::uuid AND status <> 'verified'",
            vec![Some(factor_id.to_owned()), Some(credential.to_string()), aaguid],
        )
    } else {
        (
            "UPDATE auth.mfa_factors SET updated_at = now(), web_authn_credential = CASE WHEN web_authn_credential ? 'authenticator' \
               THEN jsonb_set(web_authn_credential, '{authenticator,signCount}', $2::jsonb->'signCount') \
               ELSE web_authn_credential || jsonb_build_object('sign_count', $2::jsonb->'signCount') END \
             WHERE user_id = $1::uuid AND factor_type = 'webauthn' \
             AND translate(rtrim(web_authn_credential->>'id', '='), '-_', '+/') = rtrim($2::jsonb->>'id', '=')",
            vec![Some(of.id().to_owned()), Some(credential.to_string())],
        )
    };
    context.sql(sql, &values).await.map_err(|error| AuthError::database("Database error saving factor", &error))?;
    keep_last(context, factor_id, &challenge, kind, response).await;
    let raised = mfa::raise(context, settings, of, factor_id, Some(challenge_id), METHOD, token).await?;
    mfa::verified(context, settings, asked, of, factor, challenge_id).await;
    Ok(raised)
}
