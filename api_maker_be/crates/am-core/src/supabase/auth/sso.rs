//! SSO with SAML 2.0, as GoTrue does it (`[auth.saml] enabled`, a setting of API Maker : Supabase's CLI runs no SAML
//! locally). The service role adds identity providers (`/admin/sso/providers` : their metadata, the email domains which
//! sign in with them, how their attributes become claims) ; `POST /sso` (a provider's id, or the domain of an email)
//! sends the browser to the provider ; `POST /sso/saml/acs` takes the response it posts back ; `GET
//! /sso/saml/metadata` says who this service provider is. A provider may have a scope of its own (`dedicated_scope`) :
//! the service has another name for it then, and another door (`/sso/{id}/saml/…`).
//!
//! Users of a provider are users of `sso:<provider id>` (`is_sso_user`) : the same email at another provider is another
//! user. Who somebody is there is what GoTrue takes for it, so that the users of a project which moves stay who they are.
//! The requests are signed when `[auth.saml] private_key` holds a key of RSA (DER in Base64, PKCS#1 or PKCS#8, as
//! `GOTRUE_SAML_PRIVATE_KEY`) ; its certificate, the one GoTrue makes of the same key, is in the metadata then.

use std::collections::BTreeMap;

use am_crypto::saml_key::SamlKey;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::external::{self, go_encode};
use super::providers::{Claims, Email, UserData};
use super::users::{self, ts};
use super::{AuthError, Result, Settings, ok, params, text};
use crate::saml;
use crate::supabase::{Asked, Context, Reply};

/// How long a request to a provider may wait for its response.
const RELAY_SECONDS: f64 = 300.0;
/// The attribute which names a user for good (`SAMLSubjectIDAttributeName`).
const SUBJECT_ID: &str = "urn:oasis:names:tc:SAML:attribute:subject-id";
/// The attributes GoTrue reads an email from, in order (`SAMLAssertion.Email`).
const EMAIL_ATTRIBUTES: [&str; 5] = [
    "urn:oid:0.9.2342.19200300.100.1.3",
    "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress",
    "http://schemas.xmlsoap.org/claims/EmailAddress",
    "mail",
    "email",
];

/// `[auth.saml]`, read once.
#[derive(Debug, Default)]
pub struct Saml {
    /// `enabled`.
    pub enabled: bool,
    /// `private_key` : what the requests are signed with, and encrypted assertions opened.
    key: Option<ServiceKey>,
    /// `private_key_next` : the key which takes its place soon. The metadata names both meanwhile.
    pub next: Option<ServiceKey>,
    /// `allow_encrypted_assertions`.
    decrypts: bool,
    /// `request_signature = "rsa-sha1"` : the requests are signed as Supabase signs them, for a provider which is set to that.
    sha1_requests: bool,
    /// `allow_sha1` : a response signed with SHA-1 is taken.
    sha1_responses: bool,
    /// What is wrong with a key.
    fault: Option<String>,
}

/// A key of this service provider, and its certificate.
pub struct ServiceKey {
    pair: ring::signature::RsaKeyPair,
    key: SamlKey,
    certificate: Vec<u8>,
}

impl std::fmt::Debug for ServiceKey {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ServiceKey")
    }
}

impl Saml {
    /// Of a project.
    #[must_use]
    pub fn of(project: &am_supabase::config::Project) -> Self {
        let flag = |name: &str| project.flag(&format!("auth.saml.{name}")).unwrap_or(false);
        let decrypts = flag("allow_encrypted_assertions");
        let host = url::Url::parse(&project.external_url).ok().and_then(|url| url.host_str().map(str::to_owned));
        let host = host.unwrap_or_default();
        let mut fault = None;
        let mut key = |name: &str| {
            let text = project.text(&format!("auth.saml.{name}")).filter(|text| !text.trim().is_empty())?;
            ServiceKey::of(text, &host, decrypts).map_err(|why| fault = Some(format!("[auth.saml] {name} {why}"))).ok()
        };
        Self {
            key: key("private_key"),
            next: key("private_key_next"),
            enabled: flag("enabled"),
            decrypts,
            sha1_requests: project.text("auth.saml.request_signature") == Some("rsa-sha1"),
            sha1_responses: flag("allow_sha1"),
            fault,
        }
    }

    /// Whether SAML is on, with keys which can be used.
    fn check(&self) -> Result<()> {
        if !self.enabled {
            return Err(AuthError::new(404, "saml_provider_disabled", "SAML 2.0 is disabled"));
        }
        match &self.fault {
            Some(fault) => Err(AuthError::unexpected(fault)),
            None => Ok(()),
        }
    }

    /// The keys an encrypted assertion may be written for.
    fn opening(&self) -> Vec<&SamlKey> {
        let all = [&self.key, &self.next].into_iter().flatten().map(|key| &key.key);
        if self.decrypts { all.collect() } else { Vec::new() }
    }
}

/// A length of DER.
fn der_length(length: usize, out: &mut Vec<u8>) {
    if length < 0x80 {
        out.push(u8::try_from(length).unwrap_or(0));
    } else {
        let bytes: Vec<u8> = length.to_be_bytes().into_iter().skip_while(|byte| *byte == 0).collect();
        out.push(0x80 | u8::try_from(bytes.len()).unwrap_or(0));
        out.extend(bytes);
    }
}

fn der(tag: u8, contents: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    der_length(contents.len(), &mut out);
    out.extend_from_slice(contents);
    out
}

/// A sequence of DER.
fn sequence(parts: &[Vec<u8>]) -> Vec<u8> {
    der(0x30, &parts.concat())
}

/// A key of RSA in PKCS#1 wrapped as PKCS#8.
fn pkcs8_of_pkcs1(pkcs1: &[u8]) -> Vec<u8> {
    let algorithm = sequence(&[der(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]), der(0x05, &[])]);
    sequence(&[der(0x02, &[0]), algorithm, der(0x04, pkcs1)])
}

impl ServiceKey {
    /// The key of a setting.
    fn of(text: &str, host: &str, decrypts: bool) -> std::result::Result<Self, &'static str> {
        let compact: String = text.chars().filter(|letter| !letter.is_whitespace()).collect();
        let bytes = STANDARD.decode(compact).map_err(|_| "is not Base64 of a key of RSA")?;
        let is_pkcs8 = ring::signature::RsaKeyPair::from_pkcs8(&bytes).is_ok();
        let pkcs8 = if is_pkcs8 { bytes } else { pkcs8_of_pkcs1(&bytes) };
        let pair = ring::signature::RsaKeyPair::from_pkcs8(&pkcs8).map_err(|_| "is no key of RSA")?;
        let key = SamlKey::from_der(&pkcs8).ok_or("is no key of RSA")?;
        let certificate = certificate_of(&pair, host, decrypts).ok_or("could not sign its certificate")?;
        Ok(Self { pair, key, certificate })
    }
}

/// The certificate GoTrue makes of a key (`SAMLConfiguration.populateFields`), byte for byte : a provider which knows the one of
/// a project which moved knows this one.
fn certificate_of(pair: &ring::signature::RsaKeyPair, host: &str, decrypts: bool) -> Option<Vec<u8>> {
    use ring::signature::KeyPair as _;
    let sha256_with_rsa =
        sequence(&[der(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b]), der(0x05, &[])]);
    let name = format!("SAML 2.0 Certificate for {host}");
    let name = sequence(&[der(0x31, &sequence(&[der(0x06, &[0x55, 0x04, 0x03]), der(0x13, name.as_bytes())]))]);
    let valid = sequence(&[der(0x17, b"700101000000Z"), der(0x18, b"21700101000000Z")]);
    let rsa = sequence(&[der(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]), der(0x05, &[])]);
    let public = sequence(&[rsa, der(0x03, &[&[0], pair.public_key().as_ref()].concat())]);
    // What it is for : signing, and encrypting.
    let usage: &[u8] = if decrypts { &[4, 0x90] } else { &[7, 0x80] };
    let usage = sequence(&[der(0x06, &[0x55, 0x1d, 0x0f]), der(0x01, &[0xff]), der(0x04, &der(0x03, usage))]);
    let names = sequence(&[der(0x82, format!("_samlsp.{host}").as_bytes())]);
    let names = sequence(&[der(0x06, &[0x55, 0x1d, 0x11]), der(0x04, &names)]);
    let signed = sequence(&[
        der(0xa0, &der(0x02, &[2])),
        der(0x02, &[0]),
        sha256_with_rsa.clone(),
        name.clone(),
        valid,
        name,
        public,
        der(0xa3, &sequence(&[usage, names])),
    ]);
    let mut signature = vec![0_u8; pair.public().modulus_len()];
    pair.sign(&ring::signature::RSA_PKCS1_SHA256, &ring::rand::SystemRandom::new(), &signed, &mut signature).ok()?;
    Some(sequence(&[signed, sha256_with_rsa, der(0x03, &[&[0], &signature[..]].concat())]))
}

/// The addresses of this service provider, for all its providers or for the one with a scope of its own.
struct Service {
    base: String,
}

impl Service {
    fn of(settings: &Settings, scope: Option<&str>) -> Self {
        let scope = scope.map(|scope| format!("{scope}/")).unwrap_or_default();
        Self { base: format!("{}/sso/{scope}saml", settings.issuer) }
    }

    /// Its entity id.
    fn entity_id(&self) -> String {
        format!("{}/metadata", self.base)
    }

    /// Where providers post their responses.
    fn acs(&self) -> String {
        format!("{}/acs", self.base)
    }
}

/// The door of a path without a key : `/sso/saml/metadata`, `/sso/{id}/saml/acs`… with the id of its scope.
#[must_use]
pub(super) fn door(path: &str) -> Option<(Option<&str>, &str)> {
    let rest = path.strip_prefix("/sso/")?;
    match rest.split('/').collect::<Vec<_>>()[..] {
        ["saml", door] => Some((None, door)),
        [scope, "saml", door] => Some((Some(scope), door)),
        _ => None,
    }
}

fn no_such() -> AuthError {
    AuthError::new(404, "sso_provider_not_found", "No such SSO provider")
}

fn not_found() -> AuthError {
    AuthError::new(404, "sso_provider_not_found", "SSO Identity Provider not found")
}

/// `GET /sso/saml/metadata`, `GET /sso/{id}/saml/metadata` : who this service provider is (`?download=true` : as a file).
///
/// # Errors
///
/// SAML off, a key which cannot be read, a provider without a scope of its own.
pub(super) async fn metadata(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    scope: Option<&str>,
) -> Result<Reply> {
    settings.saml.check()?;
    if let Some(scope) = scope {
        let id = params::id(scope).map_err(|_| no_such())?;
        let row = Provider::by(context, "p.id = $1::uuid", &id.to_string()).await?.ok_or_else(no_such)?;
        if !row.has_a_scope() {
            let said = "SSO provider does not use a dedicated scope";
            return Err(AuthError::new(404, "sso_provider_not_found", said));
        }
    }
    let service = Service::of(settings, scope);
    let (now, as_file) = (chrono::Utc::now(), asked.query.split('&').any(|pair| pair == "download=true"));
    let soon = now.timestamp() + 48 * 3600;
    let in_years = now.checked_add_months(chrono::Months::new(60)).map_or(soon, |time| time.timestamp());
    let saml = &settings.saml;
    let body = saml::service_provider_metadata(&saml::ServiceProvider {
        entity_id: &service.entity_id(),
        acs: &service.acs(),
        slo: &format!("{}/slo", service.base),
        certificate: saml.key.as_ref().map(|key| key.certificate.as_slice()),
        next: saml.next.as_ref().map(|key| key.certificate.as_slice()),
        decrypts: saml.decrypts,
        valid_until: (if as_file { in_years } else { soon }, soon),
    });
    let kept = if saml.next.is_some() { "public, max-age=60" } else { "public, max-age=600" };
    let mut headers =
        vec![("content-type".to_owned(), "application/xml".to_owned()), ("cache-control".to_owned(), kept.to_owned())];
    if as_file {
        headers.push(("content-disposition".to_owned(), "attachment; filename=\"metadata.xml\"".to_owned()));
    }
    Ok(Reply { status: 200, headers, body: bytes::Bytes::from(body) })
}

/// An identity provider as the database holds it.
struct Provider(Value);

impl Provider {
    /// The JSON of the rows `p` and `s`.
    fn sql() -> String {
        format!(
            "json_build_object('id', p.id, 'resource_id', p.resource_id, 'disabled', p.disabled, \
             'saml', json_build_object('entity_id', s.entity_id, 'metadata_xml', s.metadata_xml, 'metadata_url', s.metadata_url, \
               'attribute_mapping', coalesce(s.attribute_mapping, '{{}}'::jsonb), 'name_id_format', s.name_id_format, \
               'dedicated_scope', s.dedicated_scope), \
             'domains', coalesce((SELECT json_agg(json_build_object('domain', d.domain) ORDER BY d.created_at, d.ctid) \
               FROM auth.sso_domains d WHERE d.sso_provider_id = p.id), '[]'::json), \
             'created_at', {}, 'updated_at', {}, '_written', extract(epoch from s.updated_at))",
            ts("p.created_at"),
            ts("p.updated_at"),
        )
    }

    /// The one of a condition on `p`, `s` and `$1`.
    async fn by(context: &Context, condition: &str, value: &str) -> Result<Option<Self>> {
        let sql = format!(
            "SELECT {}::text FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id WHERE {condition}",
            Self::sql()
        );
        context
            .sql_json(&sql, &[Some(value.to_owned())])
            .await
            .map(|row| row.map(Self))
            .map_err(|error| AuthError::database("Database error finding SSO Identity Provider", &error))
    }

    /// The one of an address of the API : its id, or `resource_` and what the project calls it.
    async fn named(context: &Context, name: &str) -> Result<Self> {
        let found = match name.strip_prefix("resource_") {
            Some(resource) => Self::by(context, "p.resource_id = $1::text", resource).await?,
            None => match params::id(name) {
                Ok(id) => Self::by(context, "p.id = $1::uuid", &id.to_string()).await?,
                Err(_) => None,
            },
        };
        found.ok_or_else(not_found)
    }

    fn id(&self) -> &str {
        self.0["id"].as_str().unwrap_or_default()
    }

    fn entity_id(&self) -> &str {
        self.0["saml"]["entity_id"].as_str().unwrap_or_default()
    }

    fn is_off(&self) -> bool {
        self.0["disabled"] == true
    }

    /// Whether the service has a name and a door for it alone.
    fn has_a_scope(&self) -> bool {
        self.0["saml"]["dedicated_scope"] == true
    }

    fn scope(&self) -> Option<&str> {
        self.has_a_scope().then(|| self.id())
    }

    fn metadata(&self) -> Result<saml::IdentityProvider> {
        saml::identity_provider(self.0["saml"]["metadata_xml"].as_str().unwrap_or_default())
            .map_err(|error| AuthError::unexpected(format!("Error parsing SAML Metadata for SAML provider: {error}")))
    }

    /// As GoTrue answers it. `whole` : with its metadata.
    fn shown(mut self, whole: bool) -> Value {
        if let Some(row) = self.0.as_object_mut() {
            row.retain(|name, value| !name.starts_with('_') && (name != "resource_id" || !value.is_null()));
        }
        if let Some(saml) = self.0["saml"].as_object_mut() {
            saml.retain(|name, value| !value.is_null() && (whole || name != "metadata_xml"));
            // (The claims are a map of Go, each attribute has its fields in GoTrue's order.)
            let keys = saml.get_mut("attribute_mapping").and_then(|mapping| mapping.get_mut("keys"));
            if let Some(Value::Object(keys)) = keys {
                keys.sort_keys();
                keys.values_mut().for_each(|key| super::users::in_order(key, &["name", "names", "default", "array"]));
            }
        }
        users::go_times(&mut self.0);
        self.0
    }
}

/// The metadata a request gives : its XML, or the XML at its HTTPS address, with that address.
async fn metadata_of(body: &Map<String, Value>) -> Result<Option<(String, Option<String>)>> {
    match (given(body, "metadata_xml"), given(body, "metadata_url")) {
        (Some(xml), _) => Ok(Some((xml.to_owned(), None))),
        (None, None) => Ok(None),
        (None, Some(url)) => Ok(Some((fetched(url).await?, Some(url.to_owned())))),
    }
}

/// The metadata at an address.
async fn fetched(url: &str) -> Result<String> {
    let failed = |why: String| AuthError::new(400, "saml_metadata_fetch_failed", why);
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: vec![("accept".to_owned(), "application/xml;charset=UTF-8".to_owned())],
        body: Vec::new(),
    };
    let answered = crate::fetch::request(asked, std::time::Duration::from_secs(20), 8 * 1024 * 1024).await;
    let answered = answered.map_err(|error| failed(format!("Unable to fetch metadata_url: {error}")))?;
    if answered.status != 200 {
        let status = answered.status;
        return Err(failed(format!("HTTP {status} error fetching SAML Metadata from URL '{url}'")));
    }
    String::from_utf8(answered.body).map_err(|_| {
        AuthError::validation(
            "SAML Metadata XML contains invalid UTF-8 characters, which are not supported at this time",
        )
    })
}

/// A text of a body which is there and not empty, as it is.
fn given<'a>(body: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    body.get(name).and_then(Value::as_str).filter(|text| !text.is_empty())
}

/// What is wrong with a request which adds or changes a provider (`CreateSSOProviderParams.validate`).
fn check(body: &Map<String, Value>, for_update: bool) -> Result<()> {
    let wrong = |why: &str| Err(AuthError::validation(why));
    let (xml, url) = (given(body, "metadata_xml"), given(body, "metadata_url"));
    if !for_update && given(body, "type") != Some("saml") {
        return wrong("Only 'saml' supported for SSO provider type");
    }
    if xml.is_some() && url.is_some() {
        return wrong("Only one of metadata_xml or metadata_url needs to be set");
    }
    if !for_update && xml.is_none() && url.is_none() {
        return wrong("Either metadata_xml or metadata_url must be set");
    }
    if let Some(url) = url {
        // (Go takes a path for an address of a request.)
        if !url.starts_with('/') && url::Url::parse(url).is_err() {
            return wrong("metadata_url is not a valid URL");
        }
        if !url.to_ascii_lowercase().starts_with("https:") {
            return wrong("metadata_url is not a HTTPS URL");
        }
    }
    let formats = [saml::PERSISTENT, saml::EMAIL_ADDRESS, saml::TRANSIENT, saml::UNSPECIFIED];
    if given(body, "name_id_format").is_some_and(|format| !formats.contains(&format)) {
        return wrong(&format!("name_id_format must be unspecified or one of {}", formats.join(", ")));
    }
    if for_update && body.contains_key("dedicated_scope") {
        return wrong(
            "dedicated_scope cannot be changed after the SSO provider is created, as doing so changes the entity ID \
             presented to the Identity Provider",
        );
    }
    Ok(())
}

/// How attributes become claims, with what counts of it alone ; `None` where the request says nothing of it.
fn mapping_of(body: &Map<String, Value>) -> Option<Value> {
    let keys = body.get("attribute_mapping")?.get("keys")?.as_object()?;
    let mapper = |said: &Value| {
        let mut kept = Map::new();
        if let Some(name) = said.get("name").filter(|name| name.as_str().is_some_and(|name| !name.is_empty())) {
            kept.insert("name".to_owned(), name.clone());
        }
        if let Some(names) = said.get("names").filter(|names| names.as_array().is_some_and(|names| !names.is_empty())) {
            kept.insert("names".to_owned(), names.clone());
        }
        if let Some(default) = said.get("default").filter(|default| !default.is_null()) {
            kept.insert("default".to_owned(), default.clone());
        }
        if said.get("array") == Some(&Value::Bool(true)) {
            kept.insert("array".to_owned(), Value::Bool(true));
        }
        Value::Object(kept)
    };
    let keys: Map<String, Value> = keys.iter().map(|(key, said)| (key.clone(), mapper(said))).collect();
    Some(if keys.is_empty() { json!({}) } else { json!({ "keys": keys }) })
}

/// The domains of a request, each once.
fn domains_of(body: &Map<String, Value>) -> Result<Option<Vec<String>>> {
    let Some(listed) = body.get("domains").and_then(Value::as_array) else { return Ok(None) };
    let mut domains: Vec<String> = Vec::new();
    for domain in listed.iter().filter_map(Value::as_str).map(str::trim) {
        if domain.is_empty() || domain.contains(['@', '/', ' ']) {
            return Err(AuthError::validation(format!("Domain {domain:?} is invalid")));
        }
        if !domains.iter().any(|known| known.eq_ignore_ascii_case(domain)) {
            domains.push(domain.to_owned());
        }
    }
    Ok(Some(domains))
}

/// The provider another one than `own` which has one of these domains : the domain, and its id.
async fn taken(context: &Context, own: Option<&str>, domains: &[String]) -> Result<Option<(String, String)>> {
    let found = context
        .sql(
            "SELECT listed.domain, d.sso_provider_id::text FROM unnest($1::text[]) WITH ORDINALITY AS listed(domain, place) \
             JOIN auth.sso_domains d ON lower(d.domain) = lower(listed.domain) \
             WHERE $2::uuid IS NULL OR d.sso_provider_id <> $2::uuid ORDER BY listed.place LIMIT 1",
            &[Some(external::text_array(domains)), own.map(str::to_owned)],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding domain", &error))?;
    let mut row = found.rows.into_iter().next().unwrap_or_default().into_iter().flatten();
    Ok(row.next().zip(row.next()))
}

/// `/admin/sso/providers…` : the service role lists, adds, reads, changes and removes identity providers.
///
/// # Errors
///
/// Metadata which cannot be read, an entity id or a domain another provider has.
pub(super) async fn admin(context: &Context, asked: &Asked, rest: &str) -> Result<Reply> {
    let name = rest.strip_prefix("/sso/providers").unwrap_or_default().trim_matches('/');
    match (asked.method.as_str(), name) {
        ("GET", "") => list(context, asked).await,
        ("POST", "") => add(context, asked).await,
        (_, "") => Ok(super::no_method()),
        ("GET", name) => Ok(ok(&Provider::named(context, name).await?.shown(true))),
        ("PUT", name) => change(context, asked, Provider::named(context, name).await?).await,
        ("DELETE", name) => {
            let gone = Provider::named(context, name).await?;
            context
                .sql("DELETE FROM auth.sso_providers WHERE id = $1::uuid", &[Some(gone.id().to_owned())])
                .await
                .map_err(|error| AuthError::database("Database error deleting SSO provider", &error))?;
            Ok(ok(&gone.shown(true)))
        }
        _ => Ok(super::no_method()),
    }
}

/// Every provider, or the ones of a resource (`resource_id`, `resource_id_prefix`).
async fn list(context: &Context, asked: &Asked) -> Result<Reply> {
    let query = super::query_of(asked);
    let said = |name: &str| query.get(name).filter(|value| !value.is_empty()).cloned();
    let resource = said("resource_id");
    let start = said("resource_id_prefix").filter(|_| resource.is_none());
    let sql = format!(
        "SELECT coalesce(json_agg({} ORDER BY p.created_at), '[]'::json)::text \
         FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id \
         WHERE ($1::text IS NULL OR p.resource_id = $1::text) AND ($2::text IS NULL OR p.resource_id LIKE $2::text || '%')",
        Provider::sql()
    );
    let listed = context.sql_json(&sql, &[resource, start]).await;
    let listed = listed.map_err(|error| AuthError::database("Database error finding SSO providers", &error))?;
    let listed = listed.and_then(|listed| listed.as_array().cloned()).unwrap_or_default();
    let items: Vec<Value> = listed.into_iter().map(|row| Provider(row).shown(false)).collect();
    Ok(ok(&json!({ "items": items })))
}

async fn add(context: &Context, asked: &Asked) -> Result<Reply> {
    let body = &params::of(asked, &params::SSO_PROVIDER)?;
    check(body, false)?;
    let (xml, url) = metadata_of(body).await?.unwrap_or_default();
    let read = saml::identity_provider(&xml).map_err(|error| AuthError::validation(error.0))?;
    if Provider::by(context, "s.entity_id = $1::text", &read.entity_id).await?.is_some() {
        let said = format!("SAML Identity Provider with this EntityID ({}) already exists", read.entity_id);
        return Err(AuthError::new(422, "saml_idp_already_exists", said));
    }
    let domains = domains_of(body)?.unwrap_or_default();
    if let Some((domain, owner)) = taken(context, None, &domains).await? {
        let said = format!("SSO Domain '{domain}' is already assigned to an SSO identity provider ({owner})");
        return Err(AuthError::new(400, "sso_domain_already_exists", said));
    }
    let flag = |name: &str| body.get(name).and_then(Value::as_bool).map(|flag| flag.to_string());
    let id = uuid::Uuid::new_v4().to_string();
    let values = [
        Some(id.clone()),
        body.get("resource_id").and_then(Value::as_str).map(str::to_owned),
        flag("disabled"),
        Some(read.entity_id),
        Some(xml),
        url,
        Some(mapping_of(body).unwrap_or_else(|| json!({})).to_string()),
        given(body, "name_id_format").map(str::to_owned),
        flag("dedicated_scope"),
        Some(external::text_array(&domains)),
    ];
    let sql = "WITH provider AS (INSERT INTO auth.sso_providers (id, resource_id, disabled, created_at, updated_at) \
                 VALUES ($1::uuid, $2::text, $3::boolean, now(), now()) RETURNING id), \
               own AS (INSERT INTO auth.sso_domains (id, sso_provider_id, domain, created_at, updated_at) \
                 SELECT gen_random_uuid(), provider.id, listed.domain, now(), now() \
                 FROM provider, unnest($10::text[]) WITH ORDINALITY AS listed(domain, place) ORDER BY listed.place) \
               INSERT INTO auth.saml_providers (id, sso_provider_id, entity_id, metadata_xml, metadata_url, attribute_mapping, \
                 name_id_format, dedicated_scope, created_at, updated_at) SELECT gen_random_uuid(), id, $4::text, $5::text, \
                 $6::text, $7::jsonb, $8::text, $9::boolean, now(), now() FROM provider";
    let made = context.sql(sql, &values).await;
    made.map_err(|error| AuthError::database("Database error saving SSO provider", &error))?;
    let made = Provider::named(context, &id).await?;
    Ok(Reply { status: 201, ..ok(&made.shown(true)) })
}

/// What a request leaves out stays, but for the format of the names : none said is none.
async fn change(context: &Context, asked: &Asked, provider: Provider) -> Result<Reply> {
    let body = &params::of(asked, &params::SSO_PROVIDER)?;
    check(body, true)?;
    let metadata = metadata_of(body).await?;
    if let Some((xml, _)) = &metadata {
        let read = saml::identity_provider(xml).map_err(|error| AuthError::validation(error.0))?;
        if read.entity_id != provider.entity_id() {
            let said = format!(
                "SAML Metadata can be updated only if the EntityID matches for the provider; expected '{}' but got '{}'",
                provider.entity_id(),
                read.entity_id
            );
            return Err(AuthError::new(400, "saml_entity_id_mismatch", said));
        }
    }
    let domains = domains_of(body)?;
    if let Some((domain, owner)) = taken(context, Some(provider.id()), domains.as_deref().unwrap_or_default()).await? {
        let said = format!("SSO domain '{domain}' already assigned to another provider ({owner})");
        return Err(AuthError::new(400, "sso_domain_already_exists", said));
    }
    let (xml, url) = metadata.unzip();
    let resource = body.get("resource_id").and_then(Value::as_str).map(str::to_owned);
    let values = [
        Some(provider.id().to_owned()),
        xml,
        url.flatten(),
        mapping_of(body).map(|mapping| mapping.to_string()),
        given(body, "name_id_format").map(str::to_owned),
        resource,
        body.get("disabled").and_then(Value::as_bool).map(|flag| flag.to_string()),
        domains.map(|domains| external::text_array(&domains)),
    ];
    let sql = "WITH saml AS (UPDATE auth.saml_providers SET metadata_xml = coalesce($2::text, metadata_xml), \
                 metadata_url = coalesce($3::text, metadata_url), attribute_mapping = coalesce($4::jsonb, attribute_mapping), \
                 name_id_format = $5::text, updated_at = CASE WHEN $2::text IS NULL THEN updated_at ELSE now() END \
                 WHERE sso_provider_id = $1::uuid), \
               gone AS (DELETE FROM auth.sso_domains WHERE sso_provider_id = $1::uuid AND $8::text[] IS NOT NULL \
                 AND NOT EXISTS (SELECT 1 FROM unnest($8::text[]) AS listed(domain) WHERE lower(listed.domain) = lower(sso_domains.domain))), \
               come AS (INSERT INTO auth.sso_domains (id, sso_provider_id, domain, created_at, updated_at) \
                 SELECT gen_random_uuid(), $1::uuid, listed.domain, now(), now() \
                 FROM unnest($8::text[]) WITH ORDINALITY AS listed(domain, place) WHERE NOT EXISTS (SELECT 1 FROM auth.sso_domains d \
                 WHERE d.sso_provider_id = $1::uuid AND lower(d.domain) = lower(listed.domain)) ORDER BY listed.place) \
               UPDATE auth.sso_providers SET resource_id = CASE WHEN $6::text IS NULL THEN resource_id ELSE nullif($6::text, '') END, \
                 disabled = coalesce($7::boolean, disabled), updated_at = now() WHERE id = $1::uuid";
    context.sql(sql, &values).await.map_err(|error| {
        tracing::error!(%error, "an SSO provider could not be changed");
        AuthError::new(422, "conflict", "Updating SSO provider failed, likely due to a conflict. Try again?")
    })?;
    Ok(ok(&Provider::named(context, provider.id()).await?.shown(true)))
}

/// `POST /sso` : the browser goes to the identity provider of a provider id, or of the domain of an email.
///
/// # Errors
///
/// SAML off, both or none of `provider_id` and `domain`, a provider nobody added.
pub(super) async fn start(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    settings.saml.check()?;
    let body = &params::of(asked, &params::SSO)?;
    let provider_id = text(body, "provider_id").and_then(|id| params::id(id).ok()).filter(|id| !id.is_nil());
    let provider = match (provider_id, given(body, "domain")) {
        (None, None) => return Err(AuthError::validation("A provider_id or domain needs to be provided")),
        (Some(_), Some(_)) => return Err(AuthError::validation("Only one of provider_id or domain supported")),
        (Some(id), None) => Provider::by(context, "p.id = $1::uuid", &id.to_string()).await?.ok_or_else(no_such)?,
        // (A domain is one whatever the size of its letters : somebody types it with their address.)
        (None, Some(domain)) => {
            let owner = "p.id = (SELECT d.sso_provider_id FROM auth.sso_domains d WHERE lower(d.domain) = lower($1::text) LIMIT 1)";
            Provider::by(context, owner, domain).await?.ok_or_else(|| {
                AuthError::new(404, "sso_provider_not_found", "No SSO provider assigned for this domain")
            })?
        }
    };
    if provider.is_off() {
        return Err(AuthError::new(404, "sso_provider_disabled", "SSO Provider is currently disabled"));
    }
    let flow = users::pkce_of(text(body, "code_challenge"), text(body, "code_challenge_method"))?;
    if let Some((_, method)) = &flow {
        users::known_method(method)?;
    }
    let destination = provider.metadata()?.redirect_location;
    let destination = destination
        .ok_or_else(|| AuthError::unexpected("The identity provider takes no request by the HTTP-Redirect binding"))?;
    let service = Service::of(settings, provider.scope());
    let mut random = [0_u8; 20];
    getrandom::fill(&mut random).map_err(|error| AuthError::unexpected(format!("no random bytes : {error}")))?;
    let (request_id, relay) = (format!("id-{}", hex::encode(random)), uuid::Uuid::new_v4().to_string());
    let redirect_to = given(body, "redirect_to").unwrap_or_default().to_owned();
    let code = flow.is_some().then(|| uuid::Uuid::new_v4().to_string());
    let (challenge, method) = flow.unzip();
    context
        .sql(
            &format!(
                "{}, flow AS (INSERT INTO auth.flow_state (id, provider_type, code_challenge, code_challenge_method, auth_code, \
                 authentication_method, referrer, created_at, updated_at) VALUES (gen_random_uuid(), 'sso/saml', $5::text, \
                 $6::auth.code_challenge_method, $7::text, 'sso/saml', nullif($4::text, ''), now(), now()) RETURNING id) \
                 INSERT INTO auth.saml_relay_states (id, sso_provider_id, request_id, redirect_to, flow_state_id, created_at, updated_at) \
                 SELECT $1::uuid, $2::uuid, $3::text, $4::text, flow.id, now(), now() FROM flow",
                super::without_old("saml_relay_states", super::A_DAY_OLD)
            ),
            &[
                Some(relay.clone()),
                Some(provider.id().to_owned()),
                Some(request_id.clone()),
                Some(redirect_to),
                challenge,
                method,
                code,
            ],
        )
        .await
        .map_err(|error| AuthError::database("Error creating flow state", &error))?;
    let request = saml::authn_request(
        &service.entity_id(),
        &service.acs(),
        &destination,
        &request_id,
        now,
        provider.0["saml"]["name_id_format"].as_str(),
    );
    let signer = settings.saml.key.as_ref().map(|key| {
        if settings.saml.sha1_requests { saml::Signer::Sha1(&key.key) } else { saml::Signer::Sha256(&key.pair) }
    });
    let url =
        saml::redirect_url(&destination, &request, &relay, signer).map_err(|error| AuthError::unexpected(error.0))?;
    if body.get("skip_http_redirect").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(ok(&json!({ "url": url })));
    }
    Ok(Reply { status: 303, ..super::redirect(&url) })
}

/// The id of the user an assertion is of (`SAMLAssertion.UserID`) : the attribute made for it, else the name id, unless that
/// one is for a while only. An address is written in small letters.
fn user_id_of(assertion: &saml::Assertion) -> Option<String> {
    if let Some(id) = assertion.values(SUBJECT_ID).next() {
        return Some(id.to_owned()).filter(|id| !id.is_empty());
    }
    let name = match assertion.name_id_format.as_str() {
        saml::TRANSIENT => return None,
        saml::EMAIL_ADDRESS => assertion.name_id.trim().to_lowercase(),
        _ => assertion.name_id.clone(),
    };
    Some(name).filter(|name| !name.is_empty())
}

/// The email of an assertion (`SAMLAssertion.Email`) : an attribute which says it, else a name id which is one.
fn email_of(assertion: &saml::Assertion) -> Option<String> {
    let said = EMAIL_ATTRIBUTES.iter().find_map(|name| assertion.values(name).find(|value| !value.is_empty()));
    let named = (assertion.name_id_format == saml::EMAIL_ADDRESS).then_some(assertion.name_id.as_str());
    said.or(named).filter(|email| !email.is_empty()).map(str::to_owned)
}

/// The claims of an assertion by the provider's mapping (`attribute_mapping.keys` : a claim from the first attribute
/// named, its values when `array`, else its `default`).
fn claims_of(assertion: &saml::Assertion, mapping: &Value) -> Map<String, Value> {
    let mut claims = Map::new();
    for (key, mapper) in mapping.get("keys").and_then(Value::as_object).into_iter().flatten() {
        let first = mapper.get("name").and_then(Value::as_str).filter(|name| !name.is_empty());
        let more = mapper.get("names").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let found = first.into_iter().chain(more).find_map(|name| {
            let values: Vec<&str> = assertion.values(name).filter(|value| !value.is_empty()).collect();
            (!values.is_empty()).then_some(values)
        });
        let claim = match found {
            Some(values) if mapper.get("array") == Some(&Value::Bool(true)) => json!(values),
            Some(values) => json!(values[0]),
            None => match mapper.get("default").filter(|default| !default.is_null()) {
                Some(default) => default.clone(),
                None => continue,
            },
        };
        claims.insert(key.clone(), claim);
    }
    claims
}

/// `POST /sso/saml/acs`, `POST /sso/{id}/saml/acs` : the identity provider posts its response (`SAMLResponse`, `RelayState`) ;
/// the user signs in and the browser goes to its page, with a session (`#access_token=`) or a code (PKCE).
///
/// # Errors
///
/// SAML off ; what fails afterwards sends the browser to the site with the error.
pub(super) async fn acs(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    scope: Option<&str>,
    now: i64,
) -> Result<Reply> {
    settings.saml.check()?;
    match take_response(context, settings, asked, scope, now).await {
        Ok(location) => Ok(super::redirect(&location)),
        Err(error) => {
            let location = external::failure_location(&settings.site_url, &error);
            let query_only = location.split('#').next().unwrap_or(&location);
            Ok(Reply { status: 303, ..super::redirect(query_only) })
        }
    }
}

/// The request a response answers : who was asked, where the browser wanted to go, and its flow.
struct Relay {
    provider: String,
    request: String,
    redirect_to: String,
    /// The id of a flow of PKCE, and the code of it.
    flow: Option<(String, String)>,
}

/// The request of a relay state, which is good once.
async fn relay_of(context: &Context, id: &str) -> Result<Relay> {
    let row = context
        .sql_json(
            "WITH gone AS (DELETE FROM auth.saml_relay_states WHERE id = $1::uuid RETURNING *) \
             SELECT json_build_object('provider', g.sso_provider_id, 'request', g.request_id, 'redirect_to', g.redirect_to, \
             'flow', CASE WHEN coalesce(f.code_challenge, '') <> '' THEN f.id END, 'code', f.auth_code, \
             'age', extract(epoch from now() - g.created_at))::text FROM gone g LEFT JOIN auth.flow_state f ON f.id = g.flow_state_id",
            &[Some(id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::database("Database error finding relay state", &error))?;
    let row = row.ok_or_else(|| {
        AuthError::new(404, "saml_relay_state_not_found", "SAML RelayState does not exist, try logging in again?")
    })?;
    if row["age"].as_f64().unwrap_or(f64::MAX) > RELAY_SECONDS {
        let said = "SAML RelayState has expired. Try logging in again?";
        return Err(AuthError::new(422, "saml_relay_state_expired", said));
    }
    let text = |name: &str| row[name].as_str().unwrap_or_default().to_owned();
    // (A flow which was begun before a server knew the code of it at its start.)
    let code = Some(text("code")).filter(|code| !code.is_empty()).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    Ok(Relay {
        provider: text("provider"),
        request: text("request"),
        redirect_to: text("redirect_to"),
        flow: row["flow"].as_str().map(|flow| (flow.to_owned(), code)),
    })
}

/// The issuer and the destination a response names, read without checking it : one which was sent unasked.
fn peeked(encoded: &str) -> Result<(String, Option<String>)> {
    let compact: String = encoded.chars().filter(|letter| !matches!(letter, '\r' | '\n')).collect();
    let bytes = STANDARD.decode(compact);
    let bytes = bytes.map_err(|_| AuthError::validation("SAMLResponse is not a valid Base64 string"))?;
    let read = String::from_utf8(bytes).ok().and_then(|text| saml::xml::parse(&text).ok());
    let response = read.filter(|response| response.is(saml::PROTOCOL, "Response"));
    let response = response.ok_or_else(|| AuthError::validation("SAMLResponse is not a valid XML SAML assertion"))?;
    let issuer = response.child(saml::ASSERTION, "Issuer").map(|issuer| issuer.text().trim().to_owned());
    let destination = response.attribute("Destination").filter(|to| !to.is_empty()).map(str::to_owned);
    Ok((issuer.unwrap_or_default(), destination))
}

/// Whether the metadata of a provider is to be read again (`IsSAMLMetadataStale`) : it is past its time, or a day old when it
/// names none.
fn is_stale(metadata: &saml::IdentityProvider, written: i64, now: i64) -> bool {
    match (metadata.valid_until, metadata.kept_for) {
        (None, None) => now > written + 24 * 3600,
        (until, kept) => until.is_some_and(|until| now > until) || kept.is_some_and(|kept| now > written + kept),
    }
}

async fn take_response(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    scope: Option<&str>,
    now: i64,
) -> Result<String> {
    let form: BTreeMap<String, String> =
        am_supabase::rest::parse::pairs(&String::from_utf8_lossy(&asked.body)).into_iter().collect();
    let said = |name: &str| form.get(name).map(String::as_str).unwrap_or_default();
    let (encoded, state) = (said("SAMLResponse"), said("RelayState"));
    let unknown = "A SAML connection has not been established with this Identity Provider";
    let off = || {
        let why = "SSO Provider assigned for this domain is currently disabled";
        AuthError::new(404, "sso_provider_disabled", why)
    };
    let nowhere = || {
        let why = "SSO Provider does not have a SAML connection at this ACS URL";
        AuthError::new(404, "saml_idp_not_found", why)
    };
    // A state which is an id is the one of a request ; the provider sends any other response by itself, and the state may be the
    // page it wants the browser on.
    let (relay, destination, provider) =
        if let Ok(id) = params::id(state).map_err(|_| ()).and_then(|id| if id.is_nil() { Err(()) } else { Ok(id) }) {
            let relay = relay_of(context, &id.to_string()).await?;
            let provider = Provider::by(context, "p.id = $1::uuid", &relay.provider).await?;
            let provider =
                provider.ok_or_else(|| AuthError::unexpected("Unable to find SSO Provider from SAML RelayState"))?;
            (Some(relay), None, provider)
        } else if state.is_empty() || state.starts_with('/') || url::Url::parse(state).is_ok() {
            if !said("SAMLart").is_empty() {
                let why = "SAML Artifact response can only be used with SP initiated flow";
                return Err(AuthError::validation(why));
            }
            if encoded.is_empty() {
                return Err(AuthError::validation("SAMLResponse is missing"));
            }
            let (issuer, destination) = peeked(encoded)?;
            let provider = Provider::by(context, "s.entity_id = $1::text", &issuer).await?;
            (None, destination, provider.ok_or_else(|| AuthError::new(404, "saml_idp_not_found", unknown))?)
        } else {
            return Err(AuthError::validation("SAML RelayState is not a valid UUID or URL"));
        };
    if provider.is_off() {
        return Err(off());
    }
    let metadata = provider.metadata()?;
    let scope = scope.map(|scope| params::id(scope).map_err(|_| nowhere())).transpose()?.map(|id| id.to_string());
    let renewed = renewed(&provider, &metadata, now).await;
    let service = Service::of(settings, scope.as_deref());
    let (sp, acs) = (service.entity_id(), service.acs());
    if relay.is_none() && destination.is_some_and(|destination| destination != acs) {
        let why = "SAML Response Destination does not match this SSO Provider's ACS URL";
        return Err(AuthError::validation(why));
    }
    let expected = saml::Expected {
        entity_id: &sp,
        acs: &acs,
        provider: &metadata,
        request_id: relay.as_ref().map(|relay| relay.request.as_str()),
        keys: &settings.saml.opening(),
        takes_sha1: settings.saml.sha1_responses,
        now,
    };
    let assertion = saml::read_response(encoded, &expected).map_err(|error| {
        tracing::info!(%error, provider = provider.entity_id(), "a SAML response was refused");
        AuthError::validation(format!("SAML Assertion is not valid: {error}"))
    })?;
    // (Only now is it sure whose response it is.)
    if provider.scope() != scope.as_deref() {
        return Err(nowhere());
    }
    let subject = user_id_of(&assertion).ok_or_else(|| {
        AuthError::new(
            400,
            "saml_assertion_no_user_id",
            "SAML Assertion did not contain a persistent Subject Identifier attribute or Subject NameID uniquely identifying this user",
        )
    })?;
    let data = data_of(&provider, &assertion, subject)?;
    if let Some(xml) = renewed {
        let sql = "UPDATE auth.saml_providers SET metadata_xml = $2::text, updated_at = now() WHERE sso_provider_id = $1::uuid";
        let written = context.sql(sql, &[Some(provider.id().to_owned()), Some(xml)]).await;
        written.map_err(|error| AuthError::database("Database error saving SSO provider", &error))?;
    }
    let kind = format!("sso:{}", provider.id());
    known_as(context, &kind, &assertion, &data.claims.sub).await?;
    let account = external::account(context, settings, asked, &kind, &data, false, now).await?;
    let user_id = account.id.clone();
    let wanted = relay.as_ref().map_or(state, |relay| relay.redirect_to.as_str());
    let target = settings.redirect(Some(wanted));
    if let Some((flow, code)) = relay.and_then(|relay| relay.flow) {
        let ended = context
            .sql(
                "UPDATE auth.flow_state SET auth_code = $2::text, user_id = $3::uuid, auth_code_issued_at = now(), updated_at = now() \
                 WHERE id = $1::uuid AND user_id IS NULL RETURNING id::text",
                &[Some(flow), Some(code.clone()), Some(user_id)],
            )
            .await
            .map_err(|error| AuthError::database("Database error saving flow state", &error))?;
        if ended.rows.is_empty() {
            return Err(AuthError::new(400, "flow_state_already_used", "State has already been used"));
        }
        account.note(context, settings).await;
        return Ok(external::with_query(&target, "code", &code));
    }
    let signed =
        super::sessions::issue_until(context, settings, asked, &user_id, "sso/saml", assertion.session_ends, now);
    let session: Value = serde_json::from_slice(&signed.await?.body).unwrap_or(Value::Null);
    account.note(context, settings).await;
    let mut fragment = BTreeMap::from([("sb".to_owned(), String::new())]);
    for name in ["access_token", "token_type", "expires_in", "expires_at", "refresh_token"] {
        let value = match &session[name] {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        fragment.insert(name.to_owned(), value);
    }
    Ok(format!("{target}#{}", go_encode(&fragment)))
}

/// The metadata of a provider read again at its address, when it is time : it counts from the next sign-in on. One which can
/// not be read changes nothing.
async fn renewed(provider: &Provider, metadata: &saml::IdentityProvider, now: i64) -> Option<String> {
    let url = provider.0["saml"]["metadata_url"].as_str().filter(|url| !url.is_empty())?;
    let written = provider.0["_written"].as_f64().unwrap_or_default() as i64;
    if !is_stale(metadata, written, now) {
        return None;
    }
    let read = fetched(url).await.and_then(|xml| {
        let again = saml::identity_provider(&xml).map_err(|error| AuthError::unexpected(error.0))?;
        Ok((again.entity_id == metadata.entity_id).then_some(xml))
    });
    match read {
        Ok(xml) => xml,
        Err(error) => {
            tracing::warn!(
                provider = provider.entity_id(),
                why = error.message,
                "SAML metadata could not be read again"
            );
            None
        }
    }
}

/// Up to 4.8.1 this engine took the `uid` of a directory for the id of a user. Somebody who signed in then is the same user
/// under the id they have now. (Their claims say which engine wrote them : it put the email among the others.)
async fn known_as(context: &Context, kind: &str, assertion: &saml::Assertion, subject: &str) -> Result<()> {
    let mut before = assertion.values("urn:oid:0.9.2342.19200300.100.1.1");
    let Some(before) = before.find(|uid| !uid.is_empty() && *uid != subject) else { return Ok(()) };
    let sql = "UPDATE auth.identities i SET provider_id = $3::text, updated_at = now(), \
               identity_data = i.identity_data || jsonb_build_object('sub', $3::text) \
               WHERE i.provider = $1::text AND i.provider_id = $2::text AND i.identity_data->'custom_claims' ? 'email' \
               AND NOT EXISTS (SELECT 1 FROM auth.identities now WHERE now.provider = $1::text AND now.provider_id = $3::text)";
    let values = [Some(kind.to_owned()), Some(before.to_owned()), Some(subject.to_owned())];
    let renamed = context.sql(sql, &values).await;
    renamed.map(|_| ()).map_err(|error| AuthError::database("Database error finding identity", &error))
}

/// What an assertion says of a user : the claims GoTrue knows under their own names, any other one in `custom_claims`.
fn data_of(provider: &Provider, assertion: &saml::Assertion, subject: String) -> Result<UserData> {
    let mut claims = claims_of(assertion, &provider.0["saml"]["attribute_mapping"]);
    let mapped = claims.get("email").and_then(Value::as_str).filter(|email| !email.is_empty()).map(str::to_owned);
    let email = mapped.or_else(|| email_of(assertion));
    let email = email.ok_or_else(|| {
        AuthError::new(400, "saml_assertion_no_email", "SAML Assertion does not contain an email address")
    })?;
    claims.insert("email".to_owned(), json!(email));
    if !Claims::fits(&claims) {
        return Err(AuthError::unexpected("Mapped claims from provider could not be deserialized from JSON"));
    }
    let mut known = Claims {
        sub: subject,
        iss: provider.entity_id().to_owned(),
        email: email.clone(),
        email_verified: true,
        ..Claims::of_token(&claims)
    };
    let named = known.to_map();
    claims.retain(|name, _| !named.contains_key(name));
    known.custom_claims = Some(claims);
    Ok(UserData { emails: vec![Email { email, verified: true, primary: true }], claims: known })
}

#[cfg(test)]
#[path = "sso_tests.rs"]
mod tests;
