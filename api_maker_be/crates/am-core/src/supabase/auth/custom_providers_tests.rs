//! The providers a project makes itself : what an address may be, what is written of one, whose claims a user gets.

use super::*;

#[test]
fn an_address_is_read_as_go_reads_it() {
    let read = |address: &str| scheme_and_host(address);
    let of = |scheme: &str, host: &str| Some((scheme.to_owned(), host.to_owned()));
    assert_eq!(read("https://id.example.com:8443/realms/r?x=%zz#frag"), of("https", "id.example.com"));
    assert_eq!(read("HTTPS://me:secret@[::1]:443/"), of("https", "::1"));
    assert_eq!(read("http://x"), of("http", "x"));
    assert_eq!(read("ftp:x"), of("ftp", ""));
    assert_eq!(read("//only.host/x"), Some(Default::default()), "no scheme");
    assert_eq!(read("just/a/path"), Some(Default::default()));
    for none in ["1x:y", ":x", "https://a b/", "https://a:port/", "https://a/%zz", "https://[::1", "https://a\n"] {
        assert_eq!(read(none), None, "{none:?}");
    }
}

#[tokio::test]
async fn only_public_addresses_over_https_are_taken() {
    let why = async |address: &str| check_address(address).await.err().map(|error| error.message);
    let said = |text: &str| Some(text.to_owned());
    assert_eq!(why("https://1.1.1.1/x").await, None);
    assert_eq!(why("https://[2606:4700:4700::1111]/x").await, None);
    assert_eq!(why("http://1.1.1.1/x").await, said("URL must use HTTPS"));
    assert_eq!(why("https:x").await, said("URL must have a valid hostname"));
    assert_eq!(why("https://a.localhost/").await, said("URL cannot point to localhost or loopback addresses"));
    assert_eq!(why("https://127.0.0.2/").await, said("URL cannot resolve to loopback addresses"));
    for private in ["10.1.2.3", "172.16.0.1", "192.168.1.1", "[fd00::1]"] {
        let answered = why(&format!("https://{private}/")).await;
        assert_eq!(answered, said("URL cannot resolve to private network addresses"), "{private}");
    }
    for near in ["169.254.169.254", "[fe80::1]", "224.0.0.1", "[ff02::1]"] {
        assert_eq!(
            why(&format!("https://{near}/")).await,
            said("URL cannot resolve to link-local addresses"),
            "{near}"
        );
    }
    assert_eq!(why("https://239.1.1.1/").await, said("URL cannot resolve to multicast addresses"));
    assert_eq!(why("https://nobody.invalid/").await, said("Unable to resolve hostname"));
}

fn custom(more: &Value) -> Custom {
    let mut row = json!({ "identifier": "custom:mine", "provider_type": "oauth2", "enabled": true });
    row.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap());
    serde_json::from_value(row).unwrap()
}

#[test]
fn the_secret_of_a_provider_is_never_shown() {
    let own =
        custom(&json!({ "client_id": "c", "client_secret": "hidden", "created_at": "2026-01-02T03:04:05.100000Z",
        "cached_discovery": { "issuer": "i" }, "discovery_cached_at": "2026-01-02T03:04:05Z", "jwks_uri": "" }));
    let shown = shown(&own);
    assert!(!shown.to_string().contains("hidden"));
    assert_eq!(shown["created_at"], "2026-01-02T03:04:05.1Z");
    assert_eq!(shown["discovery_document"], json!({ "issuer": "i" }));
    assert_eq!(shown["jwks_uri"], "", "one which was given empty is shown so");
    assert!(shown.get("discovery_cached_at").is_none() && shown.get("issuer").is_none());
}

#[test]
fn claims_are_mapped_as_the_project_says() {
    let said =
        json!({ "sub": "7", "nickname": "nick", "email": "a@b.test", "email_verified": true, "team": ["x"], "id": 5 });
    let said = said.as_object().unwrap();
    let mapped = |more: &Value| custom(more).mapped(Claims::of_token(said), said).to_map();
    let plain = mapped(&json!({}));
    assert_eq!(plain.get("name"), None);
    assert_eq!(plain.get("custom_claims"), None, "nothing is kept which was not asked for");
    let named = mapped(&json!({ "attribute_mapping": { "name": "nickname", "locale": "de", "picture": "id" },
        "custom_claims_allowlist": ["team", "nothing"] }));
    assert_eq!(named["name"], "nick");
    assert_eq!(named.get("locale"), None, "a text names a claim, it is no value");
    assert_eq!(named.get("picture"), None, "a claim GoTrue does not know is none to map from");
    assert_eq!(named["custom_claims"], json!({ "team": ["x"] }));
    // A value of another kind than the claim is : nothing is mapped.
    let wrong = mapped(&json!({ "attribute_mapping": { "name": 5, "full_name": "nickname" } }));
    assert_eq!(wrong, plain);
}

#[test]
fn what_a_provider_may_not_say_is_refused() {
    let given = |body: Value| Given(body.as_object().cloned().unwrap());
    let why = |body: Value| given(body).check_maps().err().map(|error| error.message).unwrap_or_default();
    assert_eq!(
        why(json!({ "authorization_params": { "prompt": "consent" }, "attribute_mapping": { "name": "x" } })),
        ""
    );
    assert_eq!(
        why(json!({ "authorization_params": { "nonce": "x" } })),
        "Cannot override reserved OAuth parameter: nonce"
    );
    assert_eq!(why(json!({ "authorization_params": { "a": 1 } })), "Authorization parameter \"a\" must be a string");
    assert_eq!(why(json!({ "attribute_mapping": { "role": "x" } })), "Cannot map to protected system field: role");
    assert_eq!(
        why(json!({ "custom_claims_allowlist": [" "] })),
        "custom_claims_allowlist entries must be non-empty strings"
    );
    let client =
        |body: Value, has: bool| given(body).check_client(has).err().map(|error| error.message).unwrap_or_default();
    assert_eq!(client(json!({}), false), "client_secret is required");
    assert_eq!(client(json!({}), true), "");
    assert_eq!(
        client(json!({ "client_auth_method": "private_key_jwt" }), true),
        "private_key_jwt client authentication is not enabled"
    );
}
