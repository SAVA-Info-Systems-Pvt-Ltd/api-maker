//! Passkeys and WebAuthn factors, made and used by an authenticator of the tests as supabase-js asks for them. The live
//! test needs a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use bytes::Bytes;
use serde_json::{Value, json};

use super::*;
use crate::webauthn::testing::Authenticator;

#[test]
fn the_admin_paths_of_passkeys_are_read() {
    let user = "0b2f8c2e-1111-4222-8333-444455556666";
    assert_eq!(admin_path(&format!("/users/{user}/passkeys")), Some((user.to_owned(), None)));
    assert_eq!(admin_path(&format!("/users/{user}/passkeys/p1")), Some((user.to_owned(), Some("p1".to_owned()))));
    assert_eq!(admin_path(&format!("/users/{user}")), None);
    assert_eq!(admin_path(&format!("/users/{user}/factors")), None);
    assert_eq!(admin_path(&format!("/users/{user}/passkeysx")), None);
    // The handle is the text of the id, as Supabase Auth gives it ; the 16 bytes of one made before are known too.
    assert_eq!(user_handle(user), user.as_bytes());
}

const ORIGIN: &str = "http://localhost:3000";

fn asked(method: &str, path: &str, query: &str, headers: &[(&str, String)], body: &Value) -> Asked {
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect(),
        body: if body.is_null() { Bytes::new() } else { Bytes::from(body.to_string()) },
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

fn json_of(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap_or(Value::Null)
}

fn context_with(url: &str, more: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!("[project]\nname = \"passkeys\"\n\n[db]\nurl = \"{url}\"\n\n[auth]\nsite_url = \"{ORIGIN}\"\n\n{more}"),
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn passkeys_are_registered_used_and_removed_and_webauthn_factors_raise_sessions() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let (_folder, context) = context_with(
        &url,
        "[auth.passkey]\nenabled = true\n\n[auth.webauthn]\nrp_id = \"localhost\"\nrp_display_name = \"TeamBoard\"\n\
         rp_origins = [\"http://localhost:3000\"]\n\n[auth.mfa.web_authn]\nenroll_enabled = true\nverify_enabled = true\n",
    );
    let auth = |asked: Asked| {
        let context = &context;
        async move { super::super::handle(context, &asked, chrono::Utc::now().timestamp()).await }
    };
    let anon = context.keys.anon_key.clone();
    let service = context.keys.service_role_key.clone();
    let admin = [("apikey", service.clone()), ("authorization", format!("Bearer {service}"))];
    let key = [("apikey", anon.clone())];
    let settings = auth(asked("GET", "/auth/v1/settings", "", &key, &Value::Null)).await;
    assert_eq!(json_of(&settings)["passkeys_enabled"], json!(true));

    // A user who signed in with a password.
    let email = format!("pk-{}@example.com", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let made = auth(asked(
        "POST",
        "/auth/v1/admin/users",
        "",
        &admin,
        &json!({ "email": email, "password": "a-good-password", "email_confirm": true }),
    ))
    .await;
    assert_eq!(made.status, 200, "{}", String::from_utf8_lossy(&made.body));
    let user_id = json_of(&made)["id"].as_str().unwrap().to_owned();
    let signed = auth(asked(
        "POST",
        "/auth/v1/token",
        "grant_type=password",
        &key,
        &json!({ "email": email, "password": "a-good-password" }),
    ))
    .await;
    let access = json_of(&signed)["access_token"].as_str().unwrap().to_owned();
    let bearer = [("apikey", anon.clone()), ("authorization", format!("Bearer {access}"))];

    // 1. The user registers a passkey.
    let mut authenticator = Authenticator::new();
    let options = auth(asked("POST", "/auth/v1/passkeys/registration/options", "", &bearer, &json!({}))).await;
    assert_eq!(options.status, 200, "{}", String::from_utf8_lossy(&options.body));
    let options = json_of(&options);
    assert_eq!(options["options"]["rp"], json!({ "name": "TeamBoard", "id": "localhost" }));
    assert_eq!(options["options"]["user"]["name"], json!(email));
    assert_eq!(options["options"]["authenticatorSelection"]["residentKey"], json!("required"));
    let credential = authenticator.register("localhost", ORIGIN, options["options"]["challenge"].as_str().unwrap());
    let verified = auth(asked(
        "POST",
        "/auth/v1/passkeys/registration/verify",
        "",
        &bearer,
        &json!({ "challenge_id": options["challenge_id"], "credential": credential }),
    ))
    .await;
    assert_eq!(verified.status, 200, "{}", String::from_utf8_lossy(&verified.body));
    let passkey = json_of(&verified);
    assert!(passkey["id"].is_string() && passkey["created_at"].is_string());
    assert_eq!(passkey["friendly_name"], json!("Passkey"), "an authenticator whose model has no name in the list");
    let passkey_id = passkey["id"].as_str().unwrap().to_owned();
    // The same challenge is used once ; the same credential is registered once.
    let again = auth(asked(
        "POST",
        "/auth/v1/passkeys/registration/verify",
        "",
        &bearer,
        &json!({ "challenge_id": options["challenge_id"], "credential": credential }),
    ))
    .await;
    assert_eq!(json_of(&again)["error_code"], json!("webauthn_challenge_not_found"));
    let options =
        json_of(&auth(asked("POST", "/auth/v1/passkeys/registration/options", "", &bearer, &json!({}))).await);
    assert_eq!(
        options["options"]["excludeCredentials"][0]["id"],
        json!(crate::webauthn::b64(&authenticator.credential_id))
    );
    let twice = authenticator.register("localhost", ORIGIN, options["options"]["challenge"].as_str().unwrap());
    let twice = auth(asked(
        "POST",
        "/auth/v1/passkeys/registration/verify",
        "",
        &bearer,
        &json!({ "challenge_id": options["challenge_id"], "credential": twice }),
    ))
    .await;
    assert_eq!((twice.status, json_of(&twice)["error_code"].clone()), (422, json!("webauthn_credential_exists")));

    // 2. Anyone signs in with it : the passkey says who.
    let options = json_of(&auth(asked("POST", "/auth/v1/passkeys/authentication/options", "", &key, &json!({}))).await);
    assert_eq!(options["options"]["rpId"], json!("localhost"));
    assert!(options["options"].get("allowCredentials").is_none(), "any passkey of the site");
    let used = authenticator.assert(
        "localhost",
        ORIGIN,
        options["options"]["challenge"].as_str().unwrap(),
        Some(&user_handle(&user_id)),
    );
    let session = auth(asked(
        "POST",
        "/auth/v1/passkeys/authentication/verify",
        "",
        &key,
        &json!({ "challenge_id": options["challenge_id"], "credential": used }),
    ))
    .await;
    assert_eq!(session.status, 200, "{}", String::from_utf8_lossy(&session.body));
    let session = json_of(&session);
    assert_eq!(session["user"]["id"], json!(user_id));
    let claims =
        context.keys.verify(session["access_token"].as_str().unwrap(), chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["amr"][0]["method"], json!("passkey"));
    // A signature of another page, or with a passkey the site does not know, signs nobody in.
    let options = json_of(&auth(asked("POST", "/auth/v1/passkeys/authentication/options", "", &key, &json!({}))).await);
    let phished =
        authenticator.assert("localhost", "http://evil.test", options["options"]["challenge"].as_str().unwrap(), None);
    let phished = auth(asked(
        "POST",
        "/auth/v1/passkeys/authentication/verify",
        "",
        &key,
        &json!({ "challenge_id": options["challenge_id"], "credential": phished }),
    ))
    .await;
    assert_eq!(json_of(&phished)["error_code"], json!("webauthn_verification_failed"));
    let options = json_of(&auth(asked("POST", "/auth/v1/passkeys/authentication/options", "", &key, &json!({}))).await);
    let unknown =
        Authenticator::new().assert("localhost", ORIGIN, options["options"]["challenge"].as_str().unwrap(), None);
    let unknown = auth(asked(
        "POST",
        "/auth/v1/passkeys/authentication/verify",
        "",
        &key,
        &json!({ "challenge_id": options["challenge_id"], "credential": unknown }),
    ))
    .await;
    assert_eq!(json_of(&unknown)["error_code"], json!("webauthn_verification_failed"));
    // A challenge which waited too long.
    let options = json_of(&auth(asked("POST", "/auth/v1/passkeys/authentication/options", "", &key, &json!({}))).await);
    context
        .sql(
            "UPDATE auth.webauthn_challenges SET expires_at = now() - interval '1 second' WHERE id = $1::uuid",
            &[options["challenge_id"].as_str().map(str::to_owned)],
        )
        .await
        .unwrap();
    let late = authenticator.assert("localhost", ORIGIN, options["options"]["challenge"].as_str().unwrap(), None);
    let late = auth(asked(
        "POST",
        "/auth/v1/passkeys/authentication/verify",
        "",
        &key,
        &json!({ "challenge_id": options["challenge_id"], "credential": late }),
    ))
    .await;
    assert_eq!(json_of(&late)["error_code"], json!("webauthn_challenge_expired"));

    // 3. The user lists and renames its passkeys.
    let listed = json_of(&auth(asked("GET", "/auth/v1/passkeys", "", &bearer, &Value::Null)).await);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert!(listed[0]["last_used_at"].is_string(), "used once");
    let renamed = auth(asked(
        "PATCH",
        &format!("/auth/v1/passkeys/{passkey_id}"),
        "",
        &bearer,
        &json!({ "friendly_name": "My phone" }),
    ))
    .await;
    assert_eq!(json_of(&renamed)["friendly_name"], json!("My phone"));
    let long = auth(asked(
        "PATCH",
        &format!("/auth/v1/passkeys/{passkey_id}"),
        "",
        &bearer,
        &json!({ "friendly_name": "x".repeat(121) }),
    ))
    .await;
    assert_eq!(long.status, 400);

    // 4. The service role lists them and removes one ; it signs nobody in afterwards.
    let listed = json_of(
        &auth(asked("GET", &format!("/auth/v1/admin/users/{user_id}/passkeys"), "", &admin, &Value::Null)).await,
    );
    assert_eq!(listed[0]["friendly_name"], json!("My phone"));
    let removed = auth(asked(
        "DELETE",
        &format!("/auth/v1/admin/users/{user_id}/passkeys/{passkey_id}"),
        "",
        &admin,
        &Value::Null,
    ))
    .await;
    assert_eq!(removed.status, 204);
    let removed = auth(asked("DELETE", &format!("/auth/v1/passkeys/{passkey_id}"), "", &bearer, &Value::Null)).await;
    assert_eq!((removed.status, &json_of(&removed)["msg"]), (404, &json!("Passkey not found")));
    let options = json_of(&auth(asked("POST", "/auth/v1/passkeys/authentication/options", "", &key, &json!({}))).await);
    let used = authenticator.assert("localhost", ORIGIN, options["options"]["challenge"].as_str().unwrap(), None);
    let gone = auth(asked(
        "POST",
        "/auth/v1/passkeys/authentication/verify",
        "",
        &key,
        &json!({ "challenge_id": options["challenge_id"], "credential": used }),
    ))
    .await;
    assert_eq!(json_of(&gone)["error_code"], json!("webauthn_verification_failed"));

    // 5. A WebAuthn factor : made by its first challenge, used by the next ones ; each raises the session.
    let factor = json_of(
        &auth(asked(
            "POST",
            "/auth/v1/factors",
            "",
            &bearer,
            &json!({ "factor_type": "webauthn", "friendly_name": "Key" }),
        ))
        .await,
    );
    assert_eq!(factor["type"], json!("webauthn"));
    let factor_id = factor["id"].as_str().unwrap().to_owned();
    let mut key_device = Authenticator::new();
    let challenge = json_of(
        &auth(asked(
            "POST",
            &format!("/auth/v1/factors/{factor_id}/challenge"),
            "",
            &bearer,
            &json!({ "webauthn": { "rpId": "localhost", "rpOrigins": [ORIGIN] } }),
        ))
        .await,
    );
    assert_eq!(challenge["webauthn"]["type"], json!("create"));
    let public = &challenge["webauthn"]["credential_options"]["publicKey"];
    let made = key_device.register("localhost", ORIGIN, public["challenge"].as_str().unwrap());
    let raised = auth(asked(
        "POST",
        &format!("/auth/v1/factors/{factor_id}/verify"),
        "",
        &bearer,
        &json!({ "challenge_id": challenge["id"], "webauthn": { "type": "create", "rpId": "localhost", "credential_response": made } }),
    ))
    .await;
    assert_eq!(raised.status, 200, "{}", String::from_utf8_lossy(&raised.body));
    let raised = json_of(&raised);
    let claims = context.keys.verify(raised["access_token"].as_str().unwrap(), chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["aal"], json!("aal2"));
    assert!(claims["amr"].as_array().unwrap().iter().any(|entry| entry["method"] == json!("mfa/webauthn")));
    let raised_bearer =
        [("apikey", anon.clone()), ("authorization", format!("Bearer {}", raised["access_token"].as_str().unwrap()))];
    let challenge = json_of(
        &auth(asked("POST", &format!("/auth/v1/factors/{factor_id}/challenge"), "", &raised_bearer, &json!({}))).await,
    );
    assert_eq!(challenge["webauthn"]["type"], json!("request"));
    let public = &challenge["webauthn"]["credential_options"]["publicKey"];
    assert_eq!(public["allowCredentials"][0]["id"], json!(crate::webauthn::b64(&key_device.credential_id)));
    // Another authenticator does not answer for this factor.
    let stranger = Authenticator::new().assert("localhost", ORIGIN, public["challenge"].as_str().unwrap(), None);
    let refused = auth(asked(
        "POST",
        &format!("/auth/v1/factors/{factor_id}/verify"),
        "",
        &raised_bearer,
        &json!({ "challenge_id": challenge["id"], "webauthn": { "type": "request", "credential_response": stranger } }),
    ))
    .await;
    // (Supabase Auth has no word of its own for it.)
    assert_eq!((refused.status, &json_of(&refused)["error_code"]), (500, &json!("unexpected_failure")));
    let signed = key_device.assert("localhost", ORIGIN, public["challenge"].as_str().unwrap(), None);
    let again = auth(asked(
        "POST",
        &format!("/auth/v1/factors/{factor_id}/verify"),
        "",
        &raised_bearer,
        &json!({ "challenge_id": challenge["id"], "webauthn": { "type": "request", "credential_response": signed } }),
    ))
    .await;
    assert_eq!(again.status, 200, "{}", String::from_utf8_lossy(&again.body));

    // The user of the test goes.
    auth(asked("DELETE", &format!("/auth/v1/admin/users/{user_id}"), "", &admin, &Value::Null)).await;

    // Passkeys off : nothing of them answers, and no WebAuthn factor is made.
    let (_other, off) = context_with(&url, "");
    let now = || chrono::Utc::now().timestamp();
    let off_key = [("apikey", off.keys.anon_key.clone())];
    let off_admin = [
        ("apikey", off.keys.service_role_key.clone()),
        ("authorization", format!("Bearer {}", off.keys.service_role_key)),
    ];
    let settings =
        super::super::handle(&off, &asked("GET", "/auth/v1/settings", "", &off_key, &Value::Null), now()).await;
    assert_eq!(json_of(&settings)["passkeys_enabled"], json!(false));
    let refused = super::super::handle(
        &off,
        &asked("POST", "/auth/v1/passkeys/authentication/options", "", &off_key, &json!({})),
        now(),
    )
    .await;
    assert_eq!((refused.status, json_of(&refused)["error_code"].clone()), (404, json!("passkey_disabled")));
    let other_email = format!("pk-off-{}@example.com", &uuid::Uuid::new_v4().simple().to_string()[..10]);
    let made = super::super::handle(
        &off,
        &asked(
            "POST",
            "/auth/v1/admin/users",
            "",
            &off_admin,
            &json!({ "email": other_email, "password": "a-good-password", "email_confirm": true }),
        ),
        now(),
    )
    .await;
    let other_id = json_of(&made)["id"].as_str().unwrap().to_owned();
    let signed = super::super::handle(
        &off,
        &asked(
            "POST",
            "/auth/v1/token",
            "grant_type=password",
            &off_key,
            &json!({ "email": other_email, "password": "a-good-password" }),
        ),
        now(),
    )
    .await;
    let off_bearer = [
        ("apikey", off.keys.anon_key.clone()),
        ("authorization", format!("Bearer {}", json_of(&signed)["access_token"].as_str().unwrap())),
    ];
    let enrolled = super::super::handle(
        &off,
        &asked("POST", "/auth/v1/factors", "", &off_bearer, &json!({ "factor_type": "webauthn" })),
        now(),
    )
    .await;
    assert_eq!(json_of(&enrolled)["error_code"], json!("mfa_webauthn_enroll_not_enabled"));
    super::super::handle(
        &off,
        &asked("DELETE", &format!("/auth/v1/admin/users/{other_id}"), "", &off_admin, &Value::Null),
        now(),
    )
    .await;
}
