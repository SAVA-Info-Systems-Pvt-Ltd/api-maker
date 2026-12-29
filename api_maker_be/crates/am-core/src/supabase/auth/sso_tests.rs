//! SSO with SAML against an identity provider of the tests : providers added by the service role, the request signed,
//! the response taken, PKCE, a response sent unasked, and what is refused. The live test needs a database with
//! Supabase's schemas (`AM_TEST_SUPABASE_DB`).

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

/// An assertion of a name id and some attributes.
fn assertion(name_id: &str, name_id_format: &str, attributes: &[(&str, &str, &[&str])]) -> saml::Assertion {
    saml::Assertion {
        issuer: "i".to_owned(),
        name_id: name_id.to_owned(),
        name_id_format: name_id_format.to_owned(),
        attributes: attributes
            .iter()
            .map(|(name, friendly_name, values)| saml::SamlAttribute {
                name: (*name).to_owned(),
                friendly_name: (*friendly_name).to_owned(),
                values: values.iter().map(|value| (*value).to_owned()).collect(),
            })
            .collect(),
        session_index: None,
        session_ends: None,
    }
}

#[test]
fn a_user_is_who_supabase_takes_them_for() {
    let named = |name: &str, format: &str| user_id_of(&assertion(name, format, &[]));
    assert_eq!(named("n-1", saml::PERSISTENT).as_deref(), Some("n-1"));
    assert_eq!(named(" Ann@Corp.test ", saml::EMAIL_ADDRESS).as_deref(), Some("ann@corp.test"), "Okta, Google");
    assert_eq!(named("n-1", saml::UNSPECIFIED).as_deref(), Some("n-1"));
    assert_eq!(named("n-1", "").as_deref(), Some("n-1"));
    assert_eq!(named("n-1", saml::TRANSIENT), None, "a name for a while is no user's id");
    assert_eq!(named("", saml::PERSISTENT), None);
    let with_id =
        assertion("n-1", saml::TRANSIENT, &[("x", "URN:OASIS:names:tc:SAML:attribute:subject-id", &["id-7"])]);
    assert_eq!(user_id_of(&with_id).as_deref(), Some("id-7"));
    assert_eq!(email_of(&with_id), None);
    assert_eq!(email_of(&assertion("a@b.test", saml::EMAIL_ADDRESS, &[])).as_deref(), Some("a@b.test"));
    let mail = assertion("n", saml::PERSISTENT, &[("Mail", "", &["", "a@b.test"])]);
    assert_eq!(email_of(&mail).as_deref(), Some("a@b.test"));
}

#[test]
fn claims_come_from_the_attributes_the_mapping_names() {
    let said = assertion(
        "n-1",
        saml::PERSISTENT,
        &[
            ("http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress", "", &["a@b.test"]),
            ("memberOf", "groups", &["x", "y"]),
            ("cn", "", &["Ann"]),
        ],
    );
    let mapping = json!({ "keys": {
        "groups": { "name": "GROUPS", "array": true },
        "first": { "names": ["missing", "memberOf"] },
        "team": { "name": "team", "default": "none" },
        "name": { "name": "cn" },
        "gone": { "name": "nothing" }
    } });
    assert_eq!(
        Value::Object(claims_of(&said, &mapping)),
        json!({ "groups": ["x", "y"], "first": "x", "team": "none", "name": "Ann" })
    );
    let provider =
        |mapping: Value| Provider(json!({ "saml": { "entity_id": "https://idp.test", "attribute_mapping": mapping } }));
    let data = data_of(&provider(mapping), &said, "n-1".to_owned()).unwrap();
    assert_eq!(
        Value::Object(data.claims.to_map()),
        json!({ "iss": "https://idp.test", "sub": "n-1", "name": "Ann", "email": "a@b.test", "email_verified": true,
            "phone_verified": false, "custom_claims": { "groups": ["x", "y"], "first": "x", "team": "none" } }),
        "the claims there is a name for stand by themselves"
    );
    let wrong = provider(json!({ "keys": { "name": { "name": "cn", "array": true } } }));
    assert!(data_of(&wrong, &said, "n-1".to_owned()).is_err(), "a name is no list");
    assert_eq!(mapping_of(json!({ "attribute_mapping": {} }).as_object().unwrap()), None);
    let given = json!({ "attribute_mapping": { "keys": { "a": { "name": "", "names": [], "array": false, "more": 1, "default": 0 } } } });
    assert_eq!(mapping_of(given.as_object().unwrap()), Some(json!({ "keys": { "a": { "default": 0 } } })));
}

#[test]
fn the_door_of_a_provider_is_told_from_the_one_of_all() {
    assert_eq!(door("/sso/saml/acs"), Some((None, "acs")));
    assert_eq!(door("/sso/an-id/saml/metadata"), Some((Some("an-id"), "metadata")));
    for none in ["/sso", "/sso/saml", "/sso/a/b/acs", "/sso/a/saml/acs/x", "/saml/acs"] {
        assert_eq!(door(none), None, "{none}");
    }
}

#[test]
fn metadata_is_read_again_when_it_is_time() {
    let test = TestProvider::ec("https://idp.test", "https://idp.test/sso");
    let read = |more: &str| {
        saml::identity_provider(&test.metadata().replace("entityID=", &format!("{more} entityID="))).unwrap()
    };
    let day = 24 * 3600;
    assert!(
        !is_stale(&read(""), 1000, 1000 + day) && is_stale(&read(""), 1000, 1001 + day),
        "a day, when it says nothing"
    );
    let hour = read("cacheDuration=\"PT1H\"");
    assert!(!is_stale(&hour, 1000, 4600) && is_stale(&hour, 1000, 4601));
    let until = read("validUntil=\"2024-01-01T00:00:00Z\"");
    assert!(!is_stale(&until, 0, 1_704_067_200) && is_stale(&until, 0, 1_704_067_201));
}

/// The certificate of a key is the one GoTrue makes : its names, what it is for, and that the key signed it. (The comparison
/// with a real Supabase, story `auth_sso`, asks for every byte of it.)
#[test]
fn the_certificate_of_a_key_says_what_gotrue_says() {
    let text: String =
        include_str!("../testdata/idp_key.pem").lines().filter(|line| !line.starts_with("-----")).collect();
    let key = ServiceKey::of(&text, "auth.corp.test", true).unwrap();
    let (rest, read) = x509_parser::parse_x509_certificate(&key.certificate).unwrap();
    assert!(rest.is_empty());
    assert_eq!(read.subject().to_string(), "CN=SAML 2.0 Certificate for auth.corp.test");
    assert_eq!((read.validity().not_before.timestamp(), read.raw_serial()), (0, &[0][..]));
    let usage = read.key_usage().unwrap().unwrap();
    assert!(usage.critical && usage.value.digital_signature() && usage.value.data_encipherment());
    let names = read.subject_alternative_name().unwrap().unwrap().value;
    assert_eq!(names.general_names, [x509_parser::extensions::GeneralName::DNSName("_samlsp.auth.corp.test")]);
    let components: ring::signature::RsaPublicKeyComponents<Vec<u8>> = key.pair.public().into();
    let (signed, signature) = (read.tbs_certificate.as_ref(), &read.signature_value.data);
    assert!(crate::oidc::rsa_verifies(&components.n, &components.e, "RS256", signed, signature), "by its own key");
    let signing = ServiceKey::of(&text, "a.test", false).unwrap();
    let (_, read) = x509_parser::parse_x509_certificate(&signing.certificate).unwrap();
    assert!(!read.key_usage().unwrap().unwrap().value.data_encipherment());
    assert_eq!(format!("{key:?}"), "ServiceKey", "never the key itself");
    assert!(ServiceKey::of("no key", "a.test", false).is_err() && ServiceKey::of("AAAA", "a.test", false).is_err());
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
    let Some(url) = crate::supabase::test_services::supabase_database() else { return };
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
    let again = auth(asked("GET", "/auth/v1/sso/saml/metadata", "download=true", &[], Bytes::new())).await;
    let certificate = |text: &str| text.split("X509Certificate").nth(1).map(str::to_owned).expect("a certificate");
    assert_eq!(certificate(&String::from_utf8_lossy(&again.body)), certificate(&text), "the same certificate");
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
    assert_eq!(provider["domains"], json!([{ "domain": domain.to_uppercase() }]), "as it was given");
    assert!(provider["saml"].get("id").is_none() && provider.get("resource_id").is_none());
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
    // (A legacy key in `apikey` alone is no token for Auth : Supabase's gateway passes it on without `Bearer`.)
    let not_admin = auth(asked("GET", "/auth/v1/admin/sso/providers", "", &anon, Bytes::new())).await;
    assert_eq!((not_admin.status, json_of(&not_admin)["error_code"].clone()), (401, json!("no_authorization")));
    let bearer = [anon[0].clone(), ("authorization", format!("Bearer {}", anon[0].1))];
    let not_admin = auth(asked("GET", "/auth/v1/admin/sso/providers", "", &bearer, Bytes::new())).await;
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

    // Somebody who signed in before 4.8.2, known by the `uid` of their directory, is the same user.
    let sql = "UPDATE auth.identities SET provider_id = $2, identity_data = '{\"sub\": \"old\", \"custom_claims\": {\"email\": \"x\"}}' \
               WHERE user_id = $1::uuid";
    let uid = format!("uid-{tag}");
    context.sql(sql, &[Some(user_id.clone()), Some(uid.clone())]).await.unwrap();
    let mut with_uid = unasked.clone();
    with_uid.attributes.push(("urn:oid:0.9.2342.19200300.100.1.1".to_owned(), vec![uid]));
    let back = auth(asked("POST", "/auth/v1/sso/saml/acs", "", &[], posted(&idp.response(&with_uid), ""))).await;
    let session = pairs(location(&back).split_once('#').unwrap().1);
    let claims = context.keys.verify(&session["access_token"], chrono::Utc::now().timestamp()).unwrap();
    assert_eq!(claims["sub"], json!(user_id), "not a second one");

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
