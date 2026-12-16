//! SSO with SAML against an identity provider of the tests : providers added by the service role, the request signed,
//! the response taken, PKCE, a response sent unasked, and what is refused. The live test needs a database with
//! Supabase's schemas (`AM_TEST_SUPABASE_DB`) : else it does nothing.

use std::collections::BTreeMap;
use std::io::Read as _;

use bytes::Bytes;
use serde_json::{Value, json};

use super::*;
use crate::saml::testing::{Said, TestProvider};

#[test]
fn a_key_of_pkcs1_is_wrapped_as_pkcs8() {
    let pem = include_str!("../testdata/idp_key.pem");
    let body: String = pem.lines().filter(|line| !line.starts_with("-----")).collect();
    let pkcs8 = STANDARD.decode(body).unwrap();
    // The PKCS#1 key inside the PKCS#8 one, wrapped again, reads as the same key.
    let pair = ring::signature::RsaKeyPair::from_pkcs8(&pkcs8).unwrap();
    let octets = pkcs8.windows(2).position(|pair| pair == [0x04, 0x82]).unwrap();
    let length = usize::from(pkcs8[octets + 2]) << 8 | usize::from(pkcs8[octets + 3]);
    let pkcs1 = &pkcs8[octets + 4..octets + 4 + length];
    let wrapped = pkcs8_of_pkcs1(pkcs1);
    let again = ring::signature::RsaKeyPair::from_pkcs8(&wrapped).unwrap();
    use ring::signature::KeyPair as _;
    assert_eq!(pair.public_key().as_ref(), again.public_key().as_ref());
    let mut short = Vec::new();
    der_length(5, &mut short);
    der_length(300, &mut short);
    assert_eq!(short, vec![5, 0x82, 0x01, 0x2c]);
}

#[test]
fn claims_come_from_the_attributes_the_mapping_names() {
    let assertion = saml::Assertion {
        issuer: "i".to_owned(),
        name_id: "n-1".to_owned(),
        name_id_format: saml::PERSISTENT.to_owned(),
        attributes: vec![
            saml::SamlAttribute {
                name: "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress".to_owned(),
                friendly_name: String::new(),
                values: vec!["a@b.test".to_owned()],
            },
            saml::SamlAttribute {
                name: "memberOf".to_owned(),
                friendly_name: "groups".to_owned(),
                values: vec!["x".to_owned(), "y".to_owned()],
            },
        ],
        session_index: None,
    };
    assert_eq!(user_id_of(&assertion).as_deref(), Some("n-1"));
    assert_eq!(email_of(&assertion).as_deref(), Some("a@b.test"));
    let mapping = json!({ "keys": {
        "groups": { "name": "groups", "array": true },
        "first": { "names": ["missing", "memberOf"] },
        "team": { "name": "team", "default": "none" }
    } });
    let claims = claims_of(&assertion, &mapping);
    assert_eq!(Value::Object(claims), json!({ "groups": ["x", "y"], "first": "x", "team": "none" }));
    let transient = saml::Assertion { name_id_format: saml::TRANSIENT.to_owned(), attributes: Vec::new(), ..assertion };
    assert_eq!(user_id_of(&transient), None, "a transient name id is no user's id");
    assert_eq!(email_of(&transient), None);
}

fn asked(method: &str, path: &str, query: &str, headers: &[(&str, String)], body: Bytes) -> Asked {
    Asked {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect(),
        body,
        remote: std::net::IpAddr::from([127, 0, 0, 1]),
    }
}

fn json_of(reply: &Reply) -> Value {
    serde_json::from_slice(&reply.body).unwrap_or(Value::Null)
}

fn location(reply: &Reply) -> String {
    reply.headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone()).unwrap_or_default()
}

fn pairs(text: &str) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(text.as_bytes()).into_owned().collect()
}

/// The request in an address the browser is sent to : its id, and the relay state.
fn request_of(url: &str) -> (String, String, BTreeMap<String, String>) {
    let query = pairs(url.split_once('?').unwrap().1);
    let mut inflated = String::new();
    flate2::read::DeflateDecoder::new(&STANDARD.decode(&query["SAMLRequest"]).unwrap()[..])
        .read_to_string(&mut inflated)
        .unwrap();
    let request = saml::xml::parse(&inflated).unwrap();
    (request.attribute("ID").unwrap().to_owned(), query.get("RelayState").cloned().unwrap_or_default(), query)
}

fn posted(response: &str, relay: &str) -> Bytes {
    let mut form =
        format!("SAMLResponse={}", url::form_urlencoded::byte_serialize(response.as_bytes()).collect::<String>());
    if !relay.is_empty() {
        form.push_str(&format!("&RelayState={relay}"));
    }
    Bytes::from(form)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn users_of_a_saml_provider_sign_in_as_gotrue_signs_them_in() {
    let Ok(url) = std::env::var("AM_TEST_SUPABASE_DB") else { return };
    let tag = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let key: String =
        include_str!("../testdata/idp_key.pem").lines().filter(|line| !line.starts_with("-----")).collect();
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        format!(
            "[project]\nname = \"sso\"\n\n[db]\nurl = \"{url}\"\n\n[auth]\nsite_url = \"http://localhost:3000\"\n\
             additional_redirect_urls = [\"http://localhost:3000/**\"]\n\n[auth.saml]\nenabled = true\nprivate_key = \"{key}\"\n"
        ),
    )
    .unwrap();
    let context = Context::of_folder(&own, &|_| None).unwrap();
    let auth = |asked: Asked| {
        let context = &context;
        async move { super::super::handle(context, &asked, chrono::Utc::now().timestamp()).await }
    };
    let service = context.keys.service_role_key.clone();
    let admin = [("apikey", service.clone()), ("authorization", format!("Bearer {service}"))];
    let anon = [("apikey", context.keys.anon_key.clone())];
    let issuer = format!("{}/auth/v1", context.project.external_url);
    let acs_url = format!("{issuer}/sso/saml/acs");
    let sp = format!("{issuer}/sso/saml/metadata");

    // The metadata of this service provider : its key's certificate, the same every time.
    let metadata = auth(asked("GET", "/auth/v1/sso/saml/metadata", "", &[], Bytes::new())).await;
    assert_eq!(metadata.status, 200);
    let text = String::from_utf8(metadata.body.to_vec()).unwrap();
    let read = saml::xml::parse(&text).unwrap();
    assert_eq!(read.attribute("entityID"), Some(sp.as_str()));
    assert!(text.contains("AuthnRequestsSigned=\"true\"") && text.contains("<X509Certificate>"));
    let again = auth(asked("GET", "/auth/v1/sso/saml/metadata", "download=true", &[], Bytes::new())).await;
    assert_eq!(again.body, metadata.body, "the same certificate");
    assert!(again.headers.iter().any(|(name, _)| name == "content-disposition"));

    // The service role adds a provider.
    let domain = format!("corp-{tag}.test");
    let idp = TestProvider::rsa(&format!("https://idp-{tag}.test/metadata"), &format!("https://idp-{tag}.test/sso"));
    let made = auth(asked(
        "POST",
        "/auth/v1/admin/sso/providers",
        "",
        &admin,
        Bytes::from(json!({ "type": "saml", "metadata_xml": idp.metadata(), "domains": [domain.to_uppercase()],
            "attribute_mapping": { "keys": { "groups": { "name": "groups", "array": true }, "team": { "name": "team", "default": "none" } } } }).to_string()),
    ))
    .await;
    assert_eq!(made.status, 201, "{}", String::from_utf8_lossy(&made.body));
    let provider = json_of(&made);
    let provider_id = provider["id"].as_str().unwrap().to_owned();
    assert_eq!(provider["saml"]["entity_id"], json!(idp.entity_id));
    assert_eq!(provider["domains"][0]["domain"], json!(domain), "in small letters");
    let twice = auth(asked(
        "POST",
        "/auth/v1/admin/sso/providers",
        "",
        &admin,
        Bytes::from(json!({ "type": "saml", "metadata_xml": idp.metadata() }).to_string()),
    ))
    .await;
    assert_eq!(json_of(&twice)["error_code"], json!("saml_idp_already_exists"));
    let other = TestProvider::ec(&format!("https://other-{tag}.test/metadata"), "https://other.test/sso");
    let taken = auth(asked(
        "POST",
        "/auth/v1/admin/sso/providers",
        "",
        &admin,
        Bytes::from(json!({ "type": "saml", "metadata_xml": other.metadata(), "domains": [domain] }).to_string()),
    ))
    .await;
    assert_eq!(json_of(&taken)["error_code"], json!("sso_domain_already_exists"));
    let insecure = auth(asked(
        "POST",
        "/auth/v1/admin/sso/providers",
        "",
        &admin,
        Bytes::from(json!({ "type": "saml", "metadata_url": "http://idp.test/metadata" }).to_string()),
    ))
    .await;
    assert_eq!(json_of(&insecure)["msg"], json!("metadata_url is not a HTTPS URL"));
    let listed = json_of(&auth(asked("GET", "/auth/v1/admin/sso/providers", "", &admin, Bytes::new())).await);
    assert!(listed["items"].as_array().unwrap().iter().any(|found| found["id"] == json!(provider_id)));
    assert!(
        !listed["items"].as_array().unwrap().iter().any(|found| found["saml"]["entity_id"] == json!(other.entity_id)),
        "nothing left of a refused one"
    );
    let not_admin = auth(asked("GET", "/auth/v1/admin/sso/providers", "", &anon, Bytes::new())).await;
    assert_eq!((not_admin.status, json_of(&not_admin)["error_code"].clone()), (403, json!("not_admin")));

    // 1. A user of the domain signs in : a signed request, a response taken, a session on its page.
    let start = auth(asked(
        "POST",
        "/auth/v1/sso",
        "",
        &anon,
        Bytes::from(
            json!({ "domain": domain, "redirect_to": "http://localhost:3000/welcome", "skip_http_redirect": true })
                .to_string(),
        ),
    ))
    .await;
    assert_eq!(start.status, 200, "{}", String::from_utf8_lossy(&start.body));
    let sent = json_of(&start)["url"].as_str().unwrap().to_owned();
    assert!(sent.starts_with(&idp.sso));
    let (request_id, relay, query) = request_of(&sent);
    assert_eq!(query["SigAlg"], saml::signature::RSA_SHA256);
    let signed = sent.split_once('?').unwrap().1.split("&Signature=").next().unwrap().to_owned();
    let pair = crate::oidc::tests::rsa_pair();
    let components: ring::signature::RsaPublicKeyComponents<Vec<u8>> = pair.public().into();
    assert!(crate::oidc::rsa_verifies(
        &components.n,
        &components.e,
        "RS256",
        signed.as_bytes(),
        &STANDARD.decode(&query["Signature"]).unwrap()
    ));
    let email = format!("ann-{tag}@{domain}");
    let said = Said {
        acs: acs_url.clone(),
        audience: sp.clone(),
        in_response_to: Some(request_id.clone()),
        name_id: format!("persistent-{tag}"),
        name_id_format: saml::PERSISTENT.to_owned(),
        // The claim Azure AD names the email with : read without a mapping, as GoTrue reads it.
        attributes: vec![
            ("http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress".to_owned(), vec![email.clone()]),
            ("groups".to_owned(), vec!["admins".to_owned(), "people".to_owned()]),
        ],
        now: chrono::Utc::now().timestamp(),
        sign_assertion: true,
        sign_response: false,
        issuer: None,
    };
    let back = auth(asked("POST", "/auth/v1/sso/saml/acs", "", &[], posted(&idp.response(&said), &relay))).await;
    assert_eq!(back.status, 302, "{}", location(&back));
    let page = location(&back);
    assert!(page.starts_with("http://localhost:3000/welcome#access_token="), "{page}");
    let session = pairs(page.split_once('#').unwrap().1);
    let claims = context.keys.verify(&session["access_token"], chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["email"], json!(email));
    assert_eq!(claims["amr"][0]["method"], json!("sso/saml"));
    assert_eq!(claims["app_metadata"]["provider"], json!(format!("sso:{provider_id}")));
    assert_eq!(claims["user_metadata"]["custom_claims"]["groups"], json!(["admins", "people"]));
    assert_eq!(claims["user_metadata"]["custom_claims"]["team"], json!("none"));
    let user_id = claims["sub"].as_str().unwrap().to_owned();
    let flags = context
        .sql(
            "SELECT is_sso_user::text, (email_confirmed_at IS NOT NULL)::text FROM auth.users WHERE id = $1::uuid",
            &[Some(user_id.clone())],
        )
        .await
        .unwrap();
    assert_eq!(flags.rows[0], vec![Some("true".to_owned()), Some("true".to_owned())]);
    // The same response again : its request was answered.
    let replayed = auth(asked("POST", "/auth/v1/sso/saml/acs", "", &[], posted(&idp.response(&said), &relay))).await;
    assert_eq!(replayed.status, 303);
    assert!(location(&replayed).contains("error_code=saml_relay_state_not_found"), "{}", location(&replayed));

    // 2. PKCE : a code on the page, exchanged with the verifier.
    use sha2::Digest as _;
    let verifier = "the-verifier-of-the-sso-test-0123456789-abcdefghijkl";
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let start = auth(asked("POST", "/auth/v1/sso", "", &anon, Bytes::from(json!({ "provider_id": provider_id, "skip_http_redirect": true, "code_challenge": challenge, "code_challenge_method": "s256" }).to_string()))).await;
    let (request_id, relay, _) = request_of(json_of(&start)["url"].as_str().unwrap());
    let back = auth(asked(
        "POST",
        "/auth/v1/sso/saml/acs",
        "",
        &[],
        posted(&idp.response(&Said { in_response_to: Some(request_id), ..said.clone() }), &relay),
    ))
    .await;
    let page = location(&back);
    assert!(page.starts_with("http://localhost:3000?code="), "{page}");
    let code = pairs(page.split_once('?').unwrap().1)["code"].clone();
    let exchanged = auth(asked(
        "POST",
        "/auth/v1/token",
        "grant_type=pkce",
        &anon,
        Bytes::from(json!({ "auth_code": code, "code_verifier": verifier }).to_string()),
    ))
    .await;
    assert_eq!(exchanged.status, 200, "{}", String::from_utf8_lossy(&exchanged.body));
    assert_eq!(json_of(&exchanged)["user"]["id"], json!(user_id), "the same user");

    // 3. A response signed by another key, and one without an email : the site is told.
    let start = auth(asked(
        "POST",
        "/auth/v1/sso",
        "",
        &anon,
        Bytes::from(json!({ "provider_id": provider_id, "skip_http_redirect": true }).to_string()),
    ))
    .await;
    let (request_id, relay, _) = request_of(json_of(&start)["url"].as_str().unwrap());
    let stranger = TestProvider::ec(&idp.entity_id, &idp.sso);
    let forged = auth(asked(
        "POST",
        "/auth/v1/sso/saml/acs",
        "",
        &[],
        posted(&stranger.response(&Said { in_response_to: Some(request_id), ..said.clone() }), &relay),
    ))
    .await;
    let page = location(&forged);
    assert!(page.starts_with("http://localhost:3000?") && page.contains("error_code=validation_failed"), "{page}");
    let start = auth(asked(
        "POST",
        "/auth/v1/sso",
        "",
        &anon,
        Bytes::from(json!({ "provider_id": provider_id, "skip_http_redirect": true }).to_string()),
    ))
    .await;
    let (request_id, relay, _) = request_of(json_of(&start)["url"].as_str().unwrap());
    let nameless = Said { in_response_to: Some(request_id), attributes: Vec::new(), ..said.clone() };
    let refused = auth(asked("POST", "/auth/v1/sso/saml/acs", "", &[], posted(&idp.response(&nameless), &relay))).await;
    assert!(location(&refused).contains("error_code=saml_assertion_no_email"), "{}", location(&refused));

    // 4. A response the provider sends unasked signs in too.
    let unasked = Said { in_response_to: None, ..said.clone() };
    let back = auth(asked("POST", "/auth/v1/sso/saml/acs", "", &[], posted(&idp.response(&unasked), ""))).await;
    assert!(location(&back).starts_with("http://localhost:3000#access_token="), "{}", location(&back));

    // 5. Unknown domains and providers ; the provider changed and removed.
    let unknown =
        auth(asked("POST", "/auth/v1/sso", "", &anon, Bytes::from(json!({ "domain": "nobody.test" }).to_string())))
            .await;
    assert_eq!(
        (unknown.status, json_of(&unknown)["msg"].clone()),
        (404, json!("No SSO provider assigned for this domain"))
    );
    let both = auth(asked(
        "POST",
        "/auth/v1/sso",
        "",
        &anon,
        Bytes::from(json!({ "domain": "a.test", "provider_id": provider_id }).to_string()),
    ))
    .await;
    assert_eq!(both.status, 400);
    let changed = auth(asked(
        "PUT",
        &format!("/auth/v1/admin/sso/providers/{provider_id}"),
        "",
        &admin,
        Bytes::from(json!({ "domains": [domain, format!("second-{tag}.test")] }).to_string()),
    ))
    .await;
    assert_eq!(json_of(&changed)["domains"].as_array().map(Vec::len), Some(2));
    let mismatch = auth(asked(
        "PUT",
        &format!("/auth/v1/admin/sso/providers/{provider_id}"),
        "",
        &admin,
        Bytes::from(json!({ "metadata_xml": other.metadata() }).to_string()),
    ))
    .await;
    assert_eq!(json_of(&mismatch)["error_code"], json!("saml_entity_id_mismatch"));
    let removed =
        auth(asked("DELETE", &format!("/auth/v1/admin/sso/providers/{provider_id}"), "", &admin, Bytes::new())).await;
    assert_eq!(json_of(&removed)["id"], json!(provider_id));
    let gone =
        auth(asked("GET", &format!("/auth/v1/admin/sso/providers/{provider_id}"), "", &admin, Bytes::new())).await;
    assert_eq!(json_of(&gone)["error_code"], json!("sso_provider_not_found"));
    auth(asked("DELETE", &format!("/auth/v1/admin/users/{user_id}"), "", &admin, Bytes::new())).await;

    // SAML off : nothing of it answers.
    let off_folder = tempfile::tempdir().unwrap();
    let off_own = off_folder.path().join("api_maker");
    std::fs::create_dir_all(&off_own).unwrap();
    std::fs::write(off_own.join("config.toml"), format!("[project]\nname = \"sso-off\"\n\n[db]\nurl = \"{url}\"\n"))
        .unwrap();
    let off = Context::of_folder(&off_own, &|_| None).unwrap();
    let refused = super::super::handle(
        &off,
        &asked(
            "POST",
            "/auth/v1/sso",
            "",
            &[("apikey", off.keys.anon_key.clone())],
            Bytes::from("{\"domain\":\"x.test\"}"),
        ),
        chrono::Utc::now().timestamp(),
    )
    .await;
    assert_eq!((refused.status, json_of(&refused)["error_code"].clone()), (404, json!("saml_provider_disabled")));
    let metadata = super::super::handle(
        &off,
        &asked("GET", "/auth/v1/sso/saml/metadata", "", &[], Bytes::new()),
        chrono::Utc::now().timestamp(),
    )
    .await;
    assert_eq!(metadata.status, 404);
}
