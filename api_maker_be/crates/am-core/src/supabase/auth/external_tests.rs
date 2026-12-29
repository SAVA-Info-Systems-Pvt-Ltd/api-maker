//! Users of other providers : the whole OAuth flow against providers served by the test (a GitHub Enterprise and a
//! realm of Keycloak at its own address), sign-in with an ID token, identities linked and unlinked. The live test needs
//! a database with Supabase's schemas (`AM_TEST_SUPABASE_DB`).

use std::collections::BTreeMap;
use std::sync::Arc;

use bytes::Bytes;
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::*;
use crate::testing::{MockAsked, mock_http, mock_json};

#[test]
fn values_are_encoded_as_go_encodes_them() {
    assert_eq!(go_escape("http://localhost:3000/welcome"), "http%3A%2F%2Flocalhost%3A3000%2Fwelcome");
    assert_eq!(go_escape("user:email"), "user%3Aemail");
    assert_eq!(go_escape("a b"), "a+b");
    let mut pairs = BTreeMap::new();
    pairs.insert("state".to_owned(), "s".to_owned());
    pairs.insert("client_id".to_owned(), "c d".to_owned());
    assert_eq!(go_encode(&pairs), "client_id=c+d&state=s");
    assert_eq!(with_query("http://x.test/p?b=2#frag", "code", "c1"), "http://x.test/p?b=2&code=c1");
    assert_eq!(text_array(&["a@b.test".to_owned(), "q\"o\\te".to_owned()]), r#"{"a@b.test","q\"o\\te"}"#);
}

#[test]
fn a_failed_callback_says_why_in_the_query_and_the_fragment() {
    let failed = failure_location(
        "http://localhost:3000/welcome?keep=1",
        &AuthError::new(422, "provider_email_needs_verification", "Unverified email with github."),
    );
    assert_eq!(
        failed,
        "http://localhost:3000/welcome?error=access_denied&error_code=provider_email_needs_verification\
         &error_description=Unverified+email+with+github.&keep=1\
         #error=access_denied&error_code=provider_email_needs_verification&error_description=Unverified+email+with+github.&sb="
    );
    let denied = failure_location("http://x.test/", &AuthError::oauth("access_denied", "User denied"));
    assert_eq!(
        denied,
        "http://x.test/?error=access_denied&error_description=User+denied#error=access_denied&error_description=User+denied&sb="
    );
    // An email somebody else has is the user's to change ; linking an identity answers it with 400.
    let taken = |status| failure_location("http://x.test/", &AuthError::new(status, "email_exists", "x"));
    assert!(taken(422).contains("error=access_denied") && taken(400).contains("error=invalid_request"));
    assert!(failure_location("http://x.test/", &AuthError::unexpected("x")).contains("error=server_error"));
}

/// A project whose settings switch providers on, without a database.
fn project_with(providers: &str) -> (tempfile::TempDir, Context) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    let config = "[project]\nname = \"p\"\n\n[db]\nurl = \"postgresql://u:p@127.0.0.1:1/p\"\n";
    std::fs::write(own.join("config.toml"), format!("{config}{providers}")).unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    (folder, context)
}

/// The way to each of the four providers of Midday's sign-in page, as GoTrue sends it (recorded on Supabase by the Midday
/// project of `api_maker_internal_work`) : what the client asked is passed on, but not to Apple, whose own address takes
/// nothing else ; Google's address is the one of its discovery document. The page of X asks for PKCE.
#[tokio::test]
async fn each_provider_is_sent_what_gotrue_sends_it() {
    let table = |name: &str| {
        format!(
            "\n[auth.external.{name}]\nenabled = true\nclient_id = \"{name}-id, {name}-app\"\nsecret = \"{name}-secret\"\n"
        )
    };
    let (_folder, context) = project_with(&["google", "apple", "azure", "github", "x", "workos"].map(table).concat());
    let settings = Settings::of(&context);
    let way = async |query: &str, verifier: Option<&str>| {
        let query =
            pairs_of(&format!("{query}&redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fcb&invite_token=secret&State=mine"));
        let name = query["provider"].clone();
        let chosen = Chosen::of(&context, &settings, &name, query.get("scopes").map(String::as_str)).await.unwrap();
        let page = page_of(&chosen, &chosen.callback(&settings), &name, &query, "s", verifier);
        let (base, query) = page.split_once('?').map(|(base, query)| (base.to_owned(), pairs_of(query))).unwrap();
        assert_eq!(query["client_id"], format!("{}-id", name.to_lowercase()), "the first of its clients");
        assert_eq!(query["state"], "s");
        assert!(!query.contains_key("State"), "the server's to write, whatever the letters");
        assert!(!query.contains_key("invite_token"), "no business of the provider");
        (base, query)
    };
    let (base, google) = way("provider=google&prompt=select_account&nonce=n&scope=mine", None).await;
    assert_eq!(base, "https://accounts.google.com/o/oauth2/v2/auth");
    assert_eq!(google.get("prompt").map(String::as_str), Some("select_account"));
    assert_eq!(google.get("nonce").map(String::as_str), Some("n"));
    assert_eq!(google.get("scope").map(String::as_str), Some("mine"), "what the client says wins");
    assert_eq!(google.get("redirect_to").map(String::as_str), Some("http://localhost:3000/cb"));
    let (base, apple) = way("provider=apple&prompt=select_account&scopes=more", None).await;
    assert_eq!(base, "https://appleid.apple.com/auth/authorize");
    assert_eq!(
        apple.keys().map(String::as_str).collect::<Vec<_>>(),
        ["client_id", "redirect_uri", "response_mode", "response_type", "scope", "state"],
        "Apple's address takes nothing of the client"
    );
    assert_eq!(apple.get("response_mode").map(String::as_str), Some("form_post"));
    assert_eq!(apple.get("scope").map(String::as_str), Some("email name"));
    let (base, azure) = way("provider=azure&scopes=email+profile+openid", None).await;
    assert_eq!(base, "https://login.microsoftonline.com/common/oauth2/v2.0/authorize");
    assert_eq!(azure.get("scope").map(String::as_str), Some("openid email profile openid"));
    let (base, github) = way("provider=GitHub", None).await;
    assert_eq!(base, "https://github.com/login/oauth/authorize");
    assert_eq!(github.get("scope").map(String::as_str), Some("user:email"));
    let (_, workos) = way("provider=workos&workos_provider=GoogleOAuth", None).await;
    assert_eq!(workos.get("provider").map(String::as_str), Some("GoogleOAuth"));
    // (The example of RFC 7636.)
    let (base, x) = way("provider=x&code_challenge=mine", Some("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")).await;
    assert_eq!(base, "https://x.com/i/oauth2/authorize");
    assert_eq!(x.get("code_challenge").map(String::as_str), Some("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
    assert_eq!(x.get("code_challenge_method").map(String::as_str), Some("S256"));
}

#[tokio::test]
async fn a_provider_which_is_none_says_why() {
    let (_folder, context) = project_with("\n[auth.external.github]\nenabled = true\nclient_id = \"a\"\n");
    let settings = Settings::of(&context);
    let why = async |name: &str| Chosen::of(&context, &settings, name, None).await.err().unwrap_or_default();
    assert_eq!(why("github").await, "missing OAuth secret");
    assert_eq!(why("google").await, "provider is not enabled");
    assert_eq!(why("nobody").await, "Provider nobody could not be found");
}

/// The providers of the test : a GitHub Enterprise and a realm of Keycloak, what they say of their users set by
/// the test.
struct Providers {
    base: String,
    github_user: Arc<Mutex<Value>>,
    github_emails: Arc<Mutex<Value>>,
    keycloak_user: Arc<Mutex<Value>>,
    key: Arc<am_crypto::jws::EcKey>,
    seen: Arc<Mutex<Vec<MockAsked>>>,
}

async fn providers() -> Providers {
    let github_user = Arc::new(Mutex::new(json!({})));
    let github_emails = Arc::new(Mutex::new(json!([])));
    let keycloak_user = Arc::new(Mutex::new(json!({})));
    let key = Arc::new(am_crypto::jws::EcKey::generate("kc1").unwrap());
    let issuer = Arc::new(Mutex::new(String::new()));
    let (user, emails, keycloak, public, named) = (
        Arc::clone(&github_user),
        Arc::clone(&github_emails),
        Arc::clone(&keycloak_user),
        key.public_jwk(),
        Arc::clone(&issuer),
    );
    let (base, seen) = mock_http(move |asked| {
        let bearer = asked.header("authorization").unwrap_or_default().to_owned();
        match (asked.method.as_str(), asked.path.as_str()) {
            ("POST", "/login/oauth/access_token") => match asked.value("code").as_deref() {
                Some("good") => {
                    mock_json(200, &json!({ "access_token": "gho_1", "token_type": "bearer", "scope": "user:email" }))
                }
                _ => mock_json(400, &json!({ "error": "bad_verification_code" })),
            },
            ("GET", "/api/v3/user") if bearer == "Bearer gho_1" => mock_json(200, &user.lock()),
            ("GET", "/api/v3/user/emails") if bearer == "Bearer gho_1" => mock_json(200, &emails.lock()),
            ("GET", "/realms/t/.well-known/openid-configuration") => {
                let issuer = named.lock().clone();
                mock_json(
                    200,
                    &json!({ "issuer": issuer, "jwks_uri": format!("{issuer}/protocol/openid-connect/certs"),
                        "id_token_signing_alg_values_supported": ["ES256"] }),
                )
            }
            ("GET", "/realms/t/protocol/openid-connect/certs") => mock_json(200, &json!({ "keys": [public.clone()] })),
            ("POST", "/realms/t/protocol/openid-connect/token") => {
                mock_json(200, &json!({ "access_token": "kc_1", "refresh_token": "kc_r", "token_type": "Bearer" }))
            }
            ("GET", "/realms/t/protocol/openid-connect/userinfo") if bearer == "Bearer kc_1" => {
                mock_json(200, &keycloak.lock())
            }
            _ => mock_json(404, &json!({ "error": "not found" })),
        }
    })
    .await;
    *issuer.lock() = format!("{base}/realms/t");
    Providers { base, github_user, github_emails, keycloak_user, key, seen }
}

fn asked(method: &str, path: &str, query: &str, headers: &[(&str, String)], body: &[u8]) -> Asked {
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect(),
        body: Bytes::from(body.to_vec()),
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

fn location(reply: &Reply) -> String {
    reply.headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone()).unwrap_or_default()
}

fn query_of(address: &str) -> BTreeMap<String, String> {
    let before = address.split('#').next().unwrap_or_default();
    pairs_of(before.split_once('?').map_or("", |(_, query)| query))
}

fn fragment_of(address: &str) -> BTreeMap<String, String> {
    pairs_of(address.split_once('#').map_or("", |(_, fragment)| fragment))
}

fn json_of(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap_or(Value::Null)
}

/// The state the engine gave the provider, from the address it sent the browser to.
fn state_of(address: &str) -> String {
    query_of(address).get("state").cloned().unwrap_or_default()
}

async fn sql_text(context: &Context, sql: &str, values: &[Option<String>]) -> Option<String> {
    context.sql(sql, values).await.unwrap().rows.first().and_then(|row| row.first().cloned().flatten())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn users_of_other_providers_sign_in_link_and_unlink_as_gotrue_does_it() {
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
    let providers = providers().await;
    let base = providers.base.clone();
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!(
            "[project]\nname = \"oauth\"\n\n[db]\nurl = \"{url}\"\n\n[auth]\nsite_url = \"http://localhost:3000\"\n\
             additional_redirect_urls = [\"http://localhost:3000/**\"]\nenable_manual_linking = true\n\n\
             [auth.email]\nenable_confirmations = true\n\n\
             [auth.external.github]\nenabled = true\nclient_id = \"gh-client\"\nsecret = \"gh-secret\"\nurl = \"{base}\"\n\n\
             [auth.external.keycloak]\nenabled = true\nclient_id = \"kc-client,kc-ios\"\nsecret = \"kc-secret\"\nurl = \"{base}/realms/t\"\n"
        ),
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let auth = |asked: Asked| {
        let context = &context;
        async move { super::super::handle(context, &asked, chrono::Utc::now().timestamp()).await }
    };
    let apikey = context.keys.anon_key.clone();
    let service = context.keys.service_role_key.clone();
    let tag = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let email = format!("octo-{tag}@example.com");
    let github_id = format!("{}", u32::from_str_radix(&tag[..6], 16).unwrap());
    *providers.github_user.lock() = json!({ "id": github_id.parse::<u64>().unwrap(), "login": "octocat", "name": "The Octocat", "avatar_url": "https://a.test/o.png" });
    *providers.github_emails.lock() = json!([
        { "email": format!("work-{tag}@example.com"), "verified": false, "primary": false },
        { "email": email.to_uppercase(), "verified": true, "primary": true }
    ]);

    // 1. The implicit flow : the browser goes to GitHub, comes back with a code, gets a session in its fragment.
    let start = auth(asked(
        "GET",
        "/auth/v1/authorize",
        "provider=github&redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fwelcome&scopes=repo",
        &[],
        b"",
    ))
    .await;
    assert_eq!(start.status, 302);
    let sent = location(&start);
    assert!(sent.starts_with(&format!("{base}/login/oauth/authorize?")), "{sent}");
    let asked_of_github = query_of(&sent);
    assert_eq!(asked_of_github.get("client_id").map(String::as_str), Some("gh-client"));
    assert_eq!(asked_of_github.get("scope").map(String::as_str), Some("user:email repo"));
    assert_eq!(asked_of_github.get("response_type").map(String::as_str), Some("code"));
    let callback_url = format!("{}/auth/v1/callback", context.project.external_url);
    assert_eq!(asked_of_github.get("redirect_uri"), Some(&callback_url));
    let back = auth(asked("GET", "/auth/v1/callback", &format!("code=good&state={}", state_of(&sent)), &[], b"")).await;
    assert_eq!(back.status, 302);
    let page = location(&back);
    assert!(page.starts_with("http://localhost:3000/welcome#"), "{page}");
    let session = fragment_of(&page);
    assert_eq!(session.get("provider_token").map(String::as_str), Some("gho_1"));
    assert_eq!(session.get("token_type").map(String::as_str), Some("bearer"));
    assert_eq!(session.get("expires_in").map(String::as_str), Some("3600"));
    let access = session.get("access_token").cloned().unwrap();
    let claims = context.keys.verify(&access, chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["email"], json!(email));
    assert_eq!(claims["amr"][0]["method"], json!("oauth"));
    assert_eq!(claims["app_metadata"], json!({ "provider": "github", "providers": ["github"] }));
    assert_eq!(claims["user_metadata"]["user_name"], json!("octocat"));
    assert_eq!(claims["user_metadata"]["email_verified"], json!(true));
    let user_id = claims["sub"].as_str().unwrap().to_owned();
    let exchanged =
        providers.seen.lock().iter().find(|asked| asked.path == "/login/oauth/access_token").cloned().unwrap();
    // (`gh-client:gh-secret`.)
    assert_eq!(exchanged.header("authorization"), Some("Basic Z2gtY2xpZW50OmdoLXNlY3JldA=="));
    assert_eq!(exchanged.value("redirect_uri"), Some(callback_url.clone()));
    let identity = sql_text(
        &context,
        "SELECT identity_data::text FROM auth.identities WHERE provider = 'github' AND provider_id = $1",
        &[Some(github_id.clone())],
    )
    .await
    .unwrap();
    let identity: Value = serde_json::from_str(&identity).unwrap();
    assert_eq!(identity["sub"], json!(github_id));
    assert_eq!(identity["iss"], json!(format!("{base}/api/v3")));
    assert_eq!(identity["phone_verified"], json!(false));
    assert!(identity.get("picture").is_none(), "an empty claim is left out");
    let confirmed = sql_text(
        &context,
        "SELECT (email_confirmed_at IS NOT NULL)::text FROM auth.users WHERE id = $1::uuid",
        &[Some(user_id.clone())],
    )
    .await;
    assert_eq!(confirmed.as_deref(), Some("true"), "GitHub verified the email");

    // A state is good once.
    let again = format!("code=good&state={}", state_of(&sent));
    let again = auth(asked("GET", "/auth/v1/callback", &again, &[], b"")).await;
    assert!(location(&again).contains("error_code=bad_oauth_state"), "{}", location(&again));

    // 2. The same identity again : the same user, its metadata updated.
    providers.github_user.lock()["name"] = json!("Octo Renamed");
    let start = auth(asked("GET", "/auth/v1/authorize", "provider=github", &[], b"")).await;
    let back =
        auth(asked("GET", "/auth/v1/callback", &format!("code=good&state={}", state_of(&location(&start))), &[], b""))
            .await;
    let page = location(&back);
    assert!(page.starts_with("http://localhost:3000#"), "the site when no page was asked : {page}");
    let claims = context.keys.verify(&fragment_of(&page)["access_token"], chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["sub"], json!(user_id));
    assert_eq!(claims["user_metadata"]["name"], json!("Octo Renamed"));

    // 3. PKCE : a code on the page, exchanged for a session with the provider's token.
    use base64::Engine as _;
    use sha2::Digest as _;
    let verifier = "a-verifier-of-the-test-which-is-long-enough-0123456789";
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let start = auth(asked(
        "GET",
        "/auth/v1/authorize",
        &format!("provider=github&redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fcb%3Fnext%3D1&code_challenge={challenge}&code_challenge_method=s256"),
        &[],
        b"",
    ))
    .await;
    let sent = location(&start);
    assert!(!query_of(&sent).contains_key("code_challenge"), "the challenge stays with the engine");
    let back = auth(asked("GET", "/auth/v1/callback", &format!("code=good&state={}", state_of(&sent)), &[], b"")).await;
    let page = location(&back);
    assert!(page.starts_with("http://localhost:3000/cb?code="), "{page}");
    let code = query_of(&page)["code"].clone();
    assert_eq!(query_of(&page).get("next").map(String::as_str), Some("1"));
    let key = [("apikey", apikey.clone())];
    let body = json!({ "auth_code": code, "code_verifier": verifier }).to_string();
    let exchanged = auth(asked("POST", "/auth/v1/token", "grant_type=pkce", &key, body.as_bytes())).await;
    assert_eq!(exchanged.status, 200, "{}", String::from_utf8_lossy(&exchanged.body));
    let answer = json_of(&exchanged);
    assert_eq!(answer["provider_token"], json!("gho_1"));
    assert_eq!(answer["user"]["id"], json!(user_id));
    let keys: Vec<String> = answer.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys.iter().position(|key| key == "provider_token"),
        keys.iter().position(|key| key == "user").map(|at| at + 1)
    );
    let again = auth(asked("POST", "/auth/v1/token", "grant_type=pkce", &key, body.as_bytes())).await;
    assert_eq!(again.status, 404, "a code is exchanged once");

    // 4. Keycloak with the same verified email : the identity is linked to the same user.
    let kc_sub = format!("kc-{tag}");
    *providers.keycloak_user.lock() =
        json!({ "sub": kc_sub, "name": "Kay Cloak", "email": email, "email_verified": true });
    let start = auth(asked("GET", "/auth/v1/authorize", "provider=keycloak", &[], b"")).await;
    let sent = location(&start);
    assert!(sent.starts_with(&format!("{base}/realms/t/protocol/openid-connect/auth?")), "{sent}");
    let back = auth(asked("GET", "/auth/v1/callback", &format!("code=any&state={}", state_of(&sent)), &[], b"")).await;
    let claims =
        context.keys.verify(&fragment_of(&location(&back))["access_token"], chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["sub"], json!(user_id), "linked by the verified email");
    assert_eq!(claims["app_metadata"]["providers"], json!(["github", "keycloak"]));

    // 5. An email Keycloak did not verify, confirmations on : a mail, and the page is told.
    let stranger = format!("stranger-{tag}@example.com");
    *providers.keycloak_user.lock() =
        json!({ "sub": format!("kc2-{tag}"), "email": stranger, "email_verified": false });
    let start = auth(asked(
        "GET",
        "/auth/v1/authorize",
        "provider=keycloak&redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fwelcome",
        &[],
        b"",
    ))
    .await;
    let back =
        auth(asked("GET", "/auth/v1/callback", &format!("code=any&state={}", state_of(&location(&start))), &[], b""))
            .await;
    let page = location(&back);
    assert_eq!(query_of(&page).get("error").map(String::as_str), Some("access_denied"), "{page}");
    assert_eq!(fragment_of(&page).get("error_code").map(String::as_str), Some("provider_email_needs_verification"));
    assert_eq!(
        query_of(&page).get("error_description").map(String::as_str),
        Some("Unverified email with keycloak. A confirmation email has been sent to your keycloak email")
    );
    assert!(context.mailbox.newest_first().iter().any(|mail| mail.to.contains(&stranger)), "the confirmation mail");

    // 6. The user said no at the provider ; no state ; a state of nobody ; a code the provider refuses.
    let start = auth(asked(
        "GET",
        "/auth/v1/authorize",
        "provider=github&redirect_to=http%3A%2F%2Flocalhost%3A3000%2Fwelcome",
        &[],
        b"",
    ))
    .await;
    let state = state_of(&location(&start));
    let denied = auth(asked(
        "GET",
        "/auth/v1/callback",
        &format!("error=access_denied&error_description=The+user+said+no&state={state}"),
        &[],
        b"",
    ))
    .await;
    let page = location(&denied);
    assert_eq!(fragment_of(&page).get("error_description").map(String::as_str), Some("The user said no"));
    assert!(!fragment_of(&page).contains_key("error_code"));
    // Without a state which says where they came from, they go to the site, and the error in its query alone.
    let site = Settings::of(&context).site_url.clone();
    for (query, why) in [
        (
            "code=good",
            "error=invalid_request&error_code=bad_oauth_callback&error_description=OAuth+state+parameter+missing",
        ),
        (
            "code=good&state=not-a-state",
            "error=invalid_request&error_code=bad_oauth_state&error_description=OAuth+state+parameter+is+invalid",
        ),
        (
            "code=good&state=5f0c1c5e-0000-4000-8000-000000000000",
            "error=invalid_request&error_code=bad_oauth_state&error_description=OAuth+state+not+found+or+expired",
        ),
    ] {
        let lost = auth(asked("GET", "/auth/v1/callback", query, &[], b"")).await;
        assert_eq!((lost.status, location(&lost)), (303, format!("{site}?{why}")));
    }
    let refused = auth(asked("GET", "/auth/v1/callback", &format!("code=bad&state={state}"), &[], b"")).await;
    let page = location(&refused);
    assert_eq!(query_of(&page).get("error").map(String::as_str), Some("server_error"));
    assert_eq!(
        query_of(&page).get("error_description").map(String::as_str),
        Some("Unable to exchange external code: bad")
    );
    // The form Apple posts back works as the query.
    let posted = auth(asked("POST", "/auth/v1/callback", "", &[], format!("code=good&state={state}").as_bytes())).await;
    assert!(location(&posted).contains("#access_token="), "{}", location(&posted));

    // 7. Manual linking : the signed-in user links a new Keycloak identity, then unlinks it.
    let bearer = [("apikey", apikey.clone()), ("authorization", format!("Bearer {access}"))];
    let kc_third = format!("kc3-{tag}");
    *providers.keycloak_user.lock() =
        json!({ "sub": kc_third, "email": format!("third-{tag}@example.com"), "email_verified": true });
    let link = auth(asked(
        "GET",
        "/auth/v1/user/identities/authorize",
        "provider=keycloak&skip_http_redirect=true",
        &bearer,
        b"",
    ))
    .await;
    assert_eq!(link.status, 200, "{}", String::from_utf8_lossy(&link.body));
    let sent = json_of(&link)["url"].as_str().unwrap().to_owned();
    let back = auth(asked("GET", "/auth/v1/callback", &format!("code=any&state={}", state_of(&sent)), &[], b"")).await;
    let claims =
        context.keys.verify(&fragment_of(&location(&back))["access_token"], chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["sub"], json!(user_id), "linked to the user who asked");
    let link = auth(asked(
        "GET",
        "/auth/v1/user/identities/authorize",
        "provider=keycloak&skip_http_redirect=true",
        &bearer,
        b"",
    ))
    .await;
    let back = auth(asked(
        "GET",
        "/auth/v1/callback",
        &format!("code=any&state={}", state_of(json_of(&link)["url"].as_str().unwrap())),
        &[],
        b"",
    ))
    .await;
    assert_eq!(
        query_of(&location(&back)).get("error_description").map(String::as_str),
        Some("Identity is already linked")
    );
    let identity_id = sql_text(
        &context,
        "SELECT id::text FROM auth.identities WHERE provider = 'keycloak' AND provider_id = $1",
        &[Some(kc_third.clone())],
    )
    .await
    .unwrap();
    let gone = auth(asked("DELETE", &format!("/auth/v1/user/identities/{identity_id}"), "", &bearer, b"")).await;
    assert_eq!((gone.status, json_of(&gone)), (200, json!({})));
    let unknown = auth(asked("DELETE", &format!("/auth/v1/user/identities/{identity_id}"), "", &bearer, b"")).await;
    assert_eq!(json_of(&unknown)["error_code"], json!("identity_not_found"));
    let providers_now = sql_text(
        &context,
        "SELECT raw_app_meta_data->>'providers' FROM auth.users WHERE id = $1::uuid",
        &[Some(user_id.clone())],
    )
    .await;
    assert_eq!(providers_now.as_deref(), Some(r#"["github", "keycloak"]"#));

    // 8. Sign-in with an ID token of Keycloak, checked with its published key.
    let now = chrono::Utc::now().timestamp();
    let id_sub = format!("idt-{tag}");
    let id_email = format!("idt-{tag}@example.com");
    let nonce_hash = hex::encode(sha2::Sha256::digest(b"n-1"));
    let token = |claims: Value, key: &am_crypto::jws::EcKey| {
        am_crypto::jws::sign_es256(claims.as_object().unwrap(), key).unwrap()
    };
    let good = json!({ "iss": format!("{base}/realms/t"), "aud": "kc-ios", "sub": id_sub, "email": id_email, "email_verified": true, "nonce": nonce_hash, "exp": now + 300, "iat": now });
    let grant = |body: Value| asked("POST", "/auth/v1/token", "grant_type=id_token", &key, body.to_string().as_bytes());
    let signed_in =
        auth(grant(json!({ "provider": "keycloak", "id_token": token(good.clone(), &providers.key), "nonce": "n-1" })))
            .await;
    assert_eq!(signed_in.status, 200, "{}", String::from_utf8_lossy(&signed_in.body));
    let answer = json_of(&signed_in);
    assert_eq!(answer["user"]["email"], json!(id_email));
    assert_eq!(answer["user"]["app_metadata"]["provider"], json!("keycloak"));
    assert!(answer["user"]["email_confirmed_at"].is_string());
    let refused = |reply: &Reply| (reply.status, json_of(reply));
    let wrong_nonce =
        auth(grant(json!({ "provider": "keycloak", "id_token": token(good.clone(), &providers.key), "nonce": "n-2" })))
            .await;
    assert_eq!(
        refused(&wrong_nonce),
        (400, json!({ "error": "invalid nonce", "error_description": "Nonces mismatch" }))
    );
    let mut other_audience = good.clone();
    other_audience["aud"] = json!("someone-else");
    let wrong_audience = auth(grant(
        json!({ "provider": "keycloak", "id_token": token(other_audience, &providers.key), "nonce": "n-1" }),
    ))
    .await;
    assert_eq!(
        json_of(&wrong_audience)["error_description"],
        json!("Unacceptable audience in id_token: [someone-else]")
    );
    let mut expired = good.clone();
    expired["exp"] = json!(now - 10);
    let late =
        auth(grant(json!({ "provider": "keycloak", "id_token": token(expired, &providers.key), "nonce": "n-1" })))
            .await;
    assert_eq!(json_of(&late)["error_description"], json!("Bad ID token"));
    let stranger_key = am_crypto::jws::EcKey::generate("kc1").unwrap();
    let forged =
        auth(grant(json!({ "provider": "keycloak", "id_token": token(good.clone(), &stranger_key), "nonce": "n-1" })))
            .await;
    assert_eq!(json_of(&forged)["error_description"], json!("Bad ID token"));
    let no_nonce =
        auth(grant(json!({ "provider": "keycloak", "id_token": token(good.clone(), &providers.key) }))).await;
    assert_eq!(json_of(&no_nonce)["error"], json!("invalid request"));
    let off = auth(grant(json!({ "provider": "google", "id_token": "x.y.z" }))).await;
    assert_eq!((off.status, json_of(&off)["error_code"].clone()), (400, json!("provider_disabled")));
    let empty = auth(grant(json!({ "provider": "keycloak" }))).await;
    assert_eq!(json_of(&empty), json!({ "error": "invalid request", "error_description": "id_token required" }));

    // 9. The last identity is not unlinked ; nothing is linked when manual linking is off.
    let signed: Value = json_of(&signed_in);
    let own_bearer =
        [("apikey", apikey.clone()), ("authorization", format!("Bearer {}", signed["access_token"].as_str().unwrap()))];
    let only = signed["user"]["identities"][0]["identity_id"].as_str().unwrap().to_owned();
    let last = auth(asked("DELETE", &format!("/auth/v1/user/identities/{only}"), "", &own_bearer, b"")).await;
    assert_eq!(json_of(&last)["error_code"], json!("single_identity_not_deletable"));

    // The users of the test go.
    let admin = [("apikey", service.clone()), ("authorization", format!("Bearer {service}"))];
    for id in [user_id, signed["user"]["id"].as_str().unwrap().to_owned()] {
        auth(asked("DELETE", &format!("/auth/v1/admin/users/{id}"), "", &admin, b"")).await;
    }
    context.sql("DELETE FROM auth.users WHERE email = $1", &[Some(stranger)]).await.unwrap();
}
