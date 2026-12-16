//! SSO with SAML 2.0, as GoTrue does it (`[auth.saml] enabled`, a setting of API Maker : Supabase's CLI runs no SAML
//! locally). The service role adds identity providers (`/admin/sso/providers` : their metadata, the email domains which
//! sign in with them, how their attributes become claims) ; `POST /sso` (a provider's id, or the domain of an email)
//! sends the browser to the provider ; `POST /sso/saml/acs` takes the response it posts back ; `GET
//! /sso/saml/metadata` says who this service provider is.
//!
//! Users of a provider are users of `sso:<provider id>` (`is_sso_user`) : the same email at another provider is another
//! user. The requests are signed when `[auth.saml] private_key` holds a key of RSA (DER in Base64, PKCS#1 or PKCS#8,
//! as `GOTRUE_SAML_PRIVATE_KEY`) ; its certificate is in the metadata then. Encrypted assertions are not taken.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};

use super::external::{self, go_encode};
use super::providers::{Claims, Email, UserData};
use super::users::ts;
use super::{AuthError, Result, Settings, ok, text};
use crate::saml;
use crate::supabase::{Asked, Context, Reply};

/// How long a request to a provider may wait for its response.
const RELAY_SECONDS: i64 = 300;
/// The attributes GoTrue reads an email from, in order (`SAMLAssertion.Email`).
const EMAIL_ATTRIBUTES: [&str; 5] = [
    "urn:oid:0.9.2342.19200300.100.1.3",
    "http://schemas.xmlsoap.org/claims/EmailAddress",
    "http://schemas.xmlsoap.org/ws/2005/05/identity/claims/emailaddress",
    "Mail",
    "Email",
];
/// The attribute of a user's id (`uid`).
const UID_ATTRIBUTE: &str = "urn:oid:0.9.2342.19200300.100.1.1";

fn disabled() -> AuthError {
    AuthError::new(404, "saml_provider_disabled", "SAML 2.0 is disabled")
}

fn not_found() -> AuthError {
    AuthError::new(404, "sso_provider_not_found", "No such SSO provider")
}

/// The entity id of this service provider.
fn entity_id(settings: &Settings) -> String {
    format!("{}/sso/saml/metadata", settings.issuer)
}

/// Where providers post their responses.
fn acs_url(settings: &Settings) -> String {
    format!("{}/sso/saml/acs", settings.issuer)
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

/// A key of RSA in PKCS#1 wrapped as PKCS#8.
fn pkcs8_of_pkcs1(pkcs1: &[u8]) -> Vec<u8> {
    let mut algorithm = der(0x06, &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]);
    algorithm.extend(der(0x05, &[]));
    let mut info = der(0x02, &[0]);
    info.extend(der(0x30, &algorithm));
    info.extend(der(0x04, pkcs1));
    der(0x30, &info)
}

/// The key this service provider signs its requests with, and its certificate.
struct SigningKey {
    pair: ring::signature::RsaKeyPair,
    certificate: Vec<u8>,
}

/// `[auth.saml] private_key`, read : none when it is not set.
fn signing_key(context: &Context) -> Result<Option<SigningKey>> {
    let Some(text) = context.project.text("auth.saml.private_key") else { return Ok(None) };
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD
        .decode(compact)
        .map_err(|_| AuthError::unexpected("[auth.saml] private_key is not Base64 of a key of RSA"))?;
    let pkcs8 = if ring::signature::RsaKeyPair::from_pkcs8(&bytes).is_ok() { bytes } else { pkcs8_of_pkcs1(&bytes) };
    let pair = ring::signature::RsaKeyPair::from_pkcs8(&pkcs8)
        .map_err(|_| AuthError::unexpected("[auth.saml] private_key is no key of RSA"))?;
    let key = rcgen::KeyPair::from_pkcs8_der_and_sign_algo(
        &rustls::pki_types::PrivatePkcs8KeyDer::from(pkcs8.as_slice()),
        &rcgen::PKCS_RSA_SHA256,
    )
    .map_err(|error| AuthError::unexpected(format!("[auth.saml] private_key : {error}")))?;
    // The same certificate every time : its serial and its times are the key's own.
    let mut parameters = rcgen::CertificateParams::default();
    parameters.distinguished_name.push(rcgen::DnType::CommonName, "SAML signing key");
    use sha2::Digest as _;
    let serial = sha2::Sha256::digest(&pkcs8);
    parameters.serial_number = Some(rcgen::SerialNumber::from_slice(&serial[..16]));
    parameters.not_before = rcgen::date_time_ymd(2024, 1, 1);
    parameters.not_after = rcgen::date_time_ymd(2124, 1, 1);
    let certificate = parameters
        .self_signed(&key)
        .map_err(|error| AuthError::unexpected(format!("[auth.saml] private_key : {error}")))?;
    Ok(Some(SigningKey { pair, certificate: certificate.der().to_vec() }))
}

/// `GET /sso/saml/metadata` : who this service provider is (`?download=true` : as a file).
///
/// # Errors
///
/// SAML off, a key which cannot be read.
pub(super) async fn metadata(context: &Context, settings: &Settings, asked: &Asked) -> Result<Reply> {
    if !settings.saml {
        return Err(disabled());
    }
    let key = signing_key(context)?;
    let until = chrono::Utc::now().timestamp() + 48 * 3600;
    let body = saml::service_provider_metadata(
        &entity_id(settings),
        &acs_url(settings),
        key.as_ref().map(|key| key.certificate.as_slice()),
        until,
    );
    let mut headers = vec![("content-type".to_owned(), "application/xml".to_owned())];
    if asked.query.split('&').any(|pair| pair == "download=true") {
        headers.push(("content-disposition".to_owned(), "attachment; filename=\"metadata.xml\"".to_owned()));
    }
    Ok(Reply { status: 200, headers, body: bytes::Bytes::from(body) })
}

/// A provider as GoTrue answers it (`SSOProvider`).
fn provider_json_sql() -> String {
    format!(
        "json_build_object('id', p.id, 'resource_id', p.resource_id, 'disabled', coalesce(p.disabled, false), \
         'saml', json_strip_nulls(json_build_object('id', s.id, 'entity_id', s.entity_id, 'metadata_url', s.metadata_url, \
           'metadata_xml', s.metadata_xml, 'attribute_mapping', coalesce(s.attribute_mapping, '{{}}'::jsonb), \
           'name_id_format', s.name_id_format, 'created_at', {s_created}, 'updated_at', {s_updated})), \
         'domains', coalesce((SELECT json_agg(json_build_object('id', d.id, 'domain', d.domain, 'created_at', {d_created}, \
           'updated_at', {d_updated}) ORDER BY d.domain) FROM auth.sso_domains d WHERE d.sso_provider_id = p.id), '[]'::json), \
         'created_at', {p_created}, 'updated_at', {p_updated})",
        s_created = ts("s.created_at"),
        s_updated = ts("s.updated_at"),
        d_created = ts("d.created_at"),
        d_updated = ts("d.updated_at"),
        p_created = ts("p.created_at"),
        p_updated = ts("p.updated_at"),
    )
}

async fn provider_of(context: &Context, id: &str) -> Result<Value> {
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(not_found());
    }
    context
        .sql_json(
            &format!(
                "SELECT {}::text FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id WHERE p.id = $1::uuid",
                provider_json_sql()
            ),
            &[Some(id.to_owned())],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error finding SSO provider: {error}")))?
        .ok_or_else(not_found)
}

/// The metadata a request gives : its XML, or the XML at its HTTPS address.
async fn metadata_of(body: &Map<String, Value>, for_update: bool) -> Result<Option<(String, Option<String>)>> {
    let xml = text(body, "metadata_xml");
    let url = text(body, "metadata_url");
    match (xml, url) {
        (Some(_), Some(_)) => Err(AuthError::validation("Only one of metadata_xml or metadata_url needs to be set")),
        (None, None) if for_update => Ok(None),
        (None, None) => Err(AuthError::validation("Either metadata_xml or metadata_url must be set")),
        (Some(xml), None) => Ok(Some((xml.to_owned(), None))),
        (None, Some(url)) => {
            let parsed = url::Url::parse(url).map_err(|_| AuthError::validation("metadata_url is not a valid URL"))?;
            if parsed.scheme() != "https" {
                return Err(AuthError::validation("metadata_url is not a HTTPS URL"));
            }
            let fetched = crate::fetch::get(url, std::time::Duration::from_secs(20)).await.map_err(|error| {
                AuthError::new(400, "saml_metadata_fetch_failed", format!("Unable to fetch metadata_url: {error}"))
            })?;
            if fetched.status != 200 {
                return Err(AuthError::new(
                    400,
                    "saml_metadata_fetch_failed",
                    format!("Unable to fetch metadata_url, status {}", fetched.status),
                ));
            }
            Ok(Some((String::from_utf8_lossy(&fetched.body).into_owned(), Some(url.to_owned()))))
        }
    }
}

/// The domains of a request, in small letters.
fn domains_of(body: &Map<String, Value>) -> Result<Option<Vec<String>>> {
    match body.get("domains") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(listed)) => {
            let mut domains = Vec::new();
            for domain in listed {
                let domain = domain.as_str().map(|text| text.trim().to_lowercase()).unwrap_or_default();
                if domain.is_empty() || domain.contains(['@', '/', ' ']) {
                    return Err(AuthError::validation(format!("Domain {domain:?} is invalid")));
                }
                if !domains.contains(&domain) {
                    domains.push(domain);
                }
            }
            Ok(Some(domains))
        }
        Some(_) => Err(AuthError::validation("domains must be a list of domains")),
    }
}

fn name_id_format_of(body: &Map<String, Value>) -> Result<Option<String>> {
    match text(body, "name_id_format") {
        None => Ok(None),
        Some(format @ (saml::PERSISTENT | saml::EMAIL_ADDRESS | saml::TRANSIENT | saml::UNSPECIFIED)) => {
            Ok(Some(format.to_owned()))
        }
        Some(_) => Err(AuthError::validation(format!(
            "name_id_format must be unspecified or one of {}",
            [saml::PERSISTENT, saml::EMAIL_ADDRESS, saml::TRANSIENT, saml::UNSPECIFIED].join(", ")
        ))),
    }
}

/// Writes the domains of a provider : the ones of another provider are refused.
async fn write_domains(context: &Context, provider: &str, domains: &[String]) -> Result<()> {
    for domain in domains {
        let other = context
            .sql(
                "SELECT sso_provider_id::text FROM auth.sso_domains WHERE domain = $1::text AND sso_provider_id <> $2::uuid",
                &[Some(domain.clone()), Some(provider.to_owned())],
            )
            .await
            .map_err(|error| AuthError::unexpected(format!("Database error finding domain: {error}")))?;
        if let Some(owner) = other.rows.first().and_then(|row| row.first().cloned().flatten()) {
            return Err(AuthError::new(
                400,
                "sso_domain_already_exists",
                format!("SSO Domain '{domain}' is already assigned to an SSO identity provider ({owner})"),
            ));
        }
    }
    context
        .sql(
            "WITH gone AS (DELETE FROM auth.sso_domains WHERE sso_provider_id = $1::uuid AND NOT (domain = ANY($2::text[])) RETURNING id) \
             INSERT INTO auth.sso_domains (id, sso_provider_id, domain, created_at, updated_at) \
             SELECT gen_random_uuid(), $1::uuid, listed, now(), now() FROM unnest($2::text[]) AS listed \
             WHERE NOT EXISTS (SELECT 1 FROM auth.sso_domains d WHERE d.sso_provider_id = $1::uuid AND d.domain = listed)",
            &[Some(provider.to_owned()), Some(external::text_array(domains))],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::unexpected(format!("Database error saving domains: {error}")))
}

/// `/admin/sso/providers…` : the service role lists, adds, reads, changes and removes identity providers.
///
/// # Errors
///
/// SAML off, metadata which cannot be read, an entity id or a domain another provider has.
pub(super) async fn admin(
    context: &Context,
    settings: &Settings,
    method: &str,
    rest: &str,
    body: &Map<String, Value>,
) -> Result<Reply> {
    if !settings.saml {
        return Err(disabled());
    }
    let id = rest.strip_prefix("/sso/providers").unwrap_or_default().trim_matches('/');
    match (method, id) {
        ("GET", "") => {
            let listed = context
                .sql_json(
                    &format!(
                        "SELECT json_build_object('items', coalesce(json_agg({} ORDER BY p.created_at), '[]'::json))::text \
                         FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id",
                        provider_json_sql()
                    ),
                    &[],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error finding SSO providers: {error}")))?
                .unwrap_or_else(|| json!({ "items": [] }));
            Ok(ok(&listed))
        }
        ("POST", "") => {
            if text(body, "type") != Some("saml") {
                return Err(AuthError::validation("Only 'saml' supported for SSO type"));
            }
            let (xml, url) = metadata_of(body, false).await?.unwrap_or_default();
            let read = saml::identity_provider(&xml)
                .map_err(|error| AuthError::validation(format!("SAML Metadata XML is invalid: {error}")))?;
            let name_id_format = name_id_format_of(body)?;
            let domains = domains_of(body)?.unwrap_or_default();
            let mapping = body.get("attribute_mapping").cloned().unwrap_or_else(|| json!({}));
            let taken = context
                .sql("SELECT 1 FROM auth.saml_providers WHERE entity_id = $1::text", &[Some(read.entity_id.clone())])
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error finding SSO provider: {error}")))?;
            if !taken.rows.is_empty() {
                return Err(AuthError::new(
                    422,
                    "saml_idp_already_exists",
                    format!("A SAML Identity Provider with this EntityID ({}) already exists", read.entity_id),
                ));
            }
            let id = uuid::Uuid::new_v4().to_string();
            context
                .sql(
                    "WITH provider AS (INSERT INTO auth.sso_providers (id, resource_id, created_at, updated_at, disabled) \
                     VALUES ($1::uuid, $6::text, now(), now(), false) RETURNING id) \
                     INSERT INTO auth.saml_providers (id, sso_provider_id, entity_id, metadata_xml, metadata_url, attribute_mapping, \
                     name_id_format, created_at, updated_at) SELECT gen_random_uuid(), id, $2::text, $3::text, $4::text, $5::jsonb, \
                     $7::text, now(), now() FROM provider",
                    &[
                        Some(id.clone()),
                        Some(read.entity_id),
                        Some(xml),
                        url,
                        Some(mapping.to_string()),
                        text(body, "resource_id").map(str::to_owned),
                        name_id_format,
                    ],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error saving SSO provider: {error}")))?;
            if let Err(error) = write_domains(context, &id, &domains).await {
                let _ = context.sql("DELETE FROM auth.sso_providers WHERE id = $1::uuid", &[Some(id.clone())]).await;
                return Err(error);
            }
            let mut reply = ok(&provider_of(context, &id).await?);
            reply.status = 201;
            Ok(reply)
        }
        ("GET", id) => Ok(ok(&provider_of(context, id).await?)),
        ("PUT", id) => {
            let before = provider_of(context, id).await?;
            if let Some((xml, url)) = metadata_of(body, true).await? {
                let read = saml::identity_provider(&xml)
                    .map_err(|error| AuthError::validation(format!("SAML Metadata XML is invalid: {error}")))?;
                if before["saml"]["entity_id"].as_str() != Some(read.entity_id.as_str()) {
                    return Err(AuthError::new(
                        422,
                        "saml_entity_id_mismatch",
                        "SAML Metadata can be updated only if the EntityID matches",
                    ));
                }
                context
                    .sql(
                        "UPDATE auth.saml_providers SET metadata_xml = $2::text, metadata_url = $3::text, updated_at = now() \
                         WHERE sso_provider_id = $1::uuid",
                        &[Some(id.to_owned()), Some(xml), url],
                    )
                    .await
                    .map_err(|error| AuthError::unexpected(format!("Database error saving SSO provider: {error}")))?;
            }
            if let Some(mapping) = body.get("attribute_mapping").filter(|mapping| !mapping.is_null()) {
                context
                    .sql(
                        "UPDATE auth.saml_providers SET attribute_mapping = $2::jsonb, updated_at = now() WHERE sso_provider_id = $1::uuid",
                        &[Some(id.to_owned()), Some(mapping.to_string())],
                    )
                    .await
                    .map_err(|error| AuthError::unexpected(format!("Database error saving SSO provider: {error}")))?;
            }
            if let Some(format) = name_id_format_of(body)? {
                context
                    .sql(
                        "UPDATE auth.saml_providers SET name_id_format = $2::text, updated_at = now() WHERE sso_provider_id = $1::uuid",
                        &[Some(id.to_owned()), Some(format)],
                    )
                    .await
                    .map_err(|error| AuthError::unexpected(format!("Database error saving SSO provider: {error}")))?;
            }
            if let Some(domains) = domains_of(body)? {
                write_domains(context, id, &domains).await?;
            }
            context
                .sql("UPDATE auth.sso_providers SET updated_at = now() WHERE id = $1::uuid", &[Some(id.to_owned())])
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error saving SSO provider: {error}")))?;
            Ok(ok(&provider_of(context, id).await?))
        }
        ("DELETE", id) => {
            let before = provider_of(context, id).await?;
            context
                .sql("DELETE FROM auth.sso_providers WHERE id = $1::uuid", &[Some(id.to_owned())])
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error deleting SSO provider: {error}")))?;
            Ok(ok(&before))
        }
        _ => Err(AuthError::new(404, "not_found", "Not Found")),
    }
}

/// `POST /sso` : the browser goes to the identity provider of a provider id, or of the domain of an email.
///
/// # Errors
///
/// SAML off, both or none of `provider_id` and `domain`, a provider nobody added.
pub(super) async fn start(
    context: &Context,
    settings: &Settings,
    body: &Map<String, Value>,
    now: i64,
) -> Result<Reply> {
    if !settings.saml {
        return Err(disabled());
    }
    let provider_id = text(body, "provider_id");
    let domain = text(body, "domain").map(str::to_lowercase);
    let found = match (provider_id, &domain) {
        (None, None) => return Err(AuthError::validation("A provider_id or domain needs to be provided")),
        (Some(_), Some(_)) => return Err(AuthError::validation("Only one of provider_id or domain supported")),
        (Some(id), None) => {
            if uuid::Uuid::parse_str(id).is_err() {
                return Err(not_found());
            }
            context
                .sql_json(
                    "SELECT json_build_object('id', p.id, 'xml', s.metadata_xml, 'format', s.name_id_format)::text \
                     FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id \
                     WHERE p.id = $1::uuid AND NOT coalesce(p.disabled, false)",
                    &[Some(id.to_owned())],
                )
                .await
        }
        (None, Some(domain)) => {
            context
                .sql_json(
                    "SELECT json_build_object('id', p.id, 'xml', s.metadata_xml, 'format', s.name_id_format)::text \
                     FROM auth.sso_domains d JOIN auth.sso_providers p ON p.id = d.sso_provider_id \
                     JOIN auth.saml_providers s ON s.sso_provider_id = p.id WHERE d.domain = $1::text AND NOT coalesce(p.disabled, false)",
                    &[Some(domain.clone())],
                )
                .await
        }
    }
    .map_err(|error| AuthError::unexpected(format!("Database error finding SSO provider: {error}")))?
    .ok_or_else(|| {
        if domain.is_some() {
            AuthError::new(404, "sso_provider_not_found", "No SSO provider assigned for this domain")
        } else {
            not_found()
        }
    })?;
    let provider = saml::identity_provider(found["xml"].as_str().unwrap_or_default())
        .map_err(|error| AuthError::unexpected(format!("Error parsing SAML Metadata: {error}")))?;
    let destination = provider
        .redirect_location
        .clone()
        .ok_or_else(|| AuthError::unexpected("The identity provider takes no request by the HTTP-Redirect binding"))?;
    let mut flow_state_id = None;
    if Settings::pkce(body.get("code_challenge").and_then(Value::as_str).map(str::to_owned).as_ref()) {
        let method = text(body, "code_challenge_method").unwrap_or("s256").to_lowercase();
        if method != "s256" && method != "plain" {
            return Err(AuthError::validation(format!("code challenge method not supported : {method}")));
        }
        let id = uuid::Uuid::new_v4().to_string();
        context
            .sql(
                "INSERT INTO auth.flow_state (id, provider_type, code_challenge, code_challenge_method, authentication_method, \
                 created_at, updated_at) VALUES ($1::uuid, 'sso/saml', $2::text, $3::auth.code_challenge_method, 'sso/saml', now(), now())",
                &[Some(id.clone()), text(body, "code_challenge").map(str::to_owned), Some(method)],
            )
            .await
            .map_err(|error| AuthError::unexpected(format!("Database error saving flow state: {error}")))?;
        flow_state_id = Some(id);
    }
    let request_id = format!("id-{}", uuid::Uuid::new_v4().simple());
    let relay = uuid::Uuid::new_v4().to_string();
    let redirect_to = settings.redirect(text(body, "redirect_to"));
    context
        .sql(
            "INSERT INTO auth.saml_relay_states (id, sso_provider_id, request_id, redirect_to, flow_state_id, created_at, updated_at) \
             VALUES ($1::uuid, $2::uuid, $3::text, $4::text, $5::uuid, now(), now())",
            &[
                Some(relay.clone()),
                found["id"].as_str().map(str::to_owned),
                Some(request_id.clone()),
                Some(redirect_to),
                flow_state_id,
            ],
        )
        .await
        .map_err(|error| AuthError::unexpected(format!("Database error saving relay state: {error}")))?;
    let request = saml::authn_request(
        &entity_id(settings),
        &acs_url(settings),
        &destination,
        &request_id,
        now,
        found["format"].as_str(),
    );
    let key = signing_key(context)?;
    let url = saml::redirect_url(&destination, &request, &relay, key.as_ref().map(|key| &key.pair))
        .map_err(|error| AuthError::unexpected(error.0))?;
    if body.get("skip_http_redirect").and_then(Value::as_bool).unwrap_or(false) {
        return Ok(ok(&json!({ "url": url })));
    }
    let mut reply = super::redirect(&url);
    reply.status = 303;
    Ok(reply)
}

/// The id of the user an assertion is of (`SAMLAssertion.UserID`) : its `uid` attribute, else a persistent name id.
fn user_id_of(assertion: &saml::Assertion) -> Option<String> {
    if let Some(uid) = assertion.values(UID_ATTRIBUTE).and_then(|values| values.first()).filter(|uid| !uid.is_empty()) {
        return Some(uid.clone());
    }
    let format = assertion.name_id_format.as_str();
    (format.is_empty() || format == saml::PERSISTENT)
        .then(|| assertion.name_id.trim().to_owned())
        .filter(|name| !name.is_empty())
}

/// The email of an assertion (`SAMLAssertion.Email`) : an attribute which says it, else a name id which is one.
fn email_of(assertion: &saml::Assertion) -> Option<String> {
    for name in EMAIL_ATTRIBUTES {
        if let Some(found) = assertion.values(name).and_then(|values| values.iter().find(|value| !value.is_empty())) {
            return Some(found.clone());
        }
    }
    (assertion.name_id_format == saml::EMAIL_ADDRESS)
        .then(|| assertion.name_id.trim().to_owned())
        .filter(|email| !email.is_empty())
}

/// The claims of an assertion by the provider's mapping (`attribute_mapping.keys` : a claim from the first attribute
/// named, its values when `array`, else its `default`).
fn claims_of(assertion: &saml::Assertion, mapping: &Value) -> Map<String, Value> {
    let mut claims = Map::new();
    let Some(keys) = mapping.get("keys").and_then(Value::as_object) else { return claims };
    for (key, mapper) in keys {
        let mut names: Vec<&str> = Vec::new();
        if let Some(name) = mapper.get("name").and_then(Value::as_str).filter(|name| !name.is_empty()) {
            names.push(name);
        }
        if let Some(Value::Array(more)) = mapper.get("names") {
            names.extend(more.iter().filter_map(Value::as_str));
        }
        let found = names.iter().find_map(|name| assertion.values(name));
        match found {
            Some(values) if mapper.get("array").and_then(Value::as_bool).unwrap_or(false) => {
                claims.insert(key.clone(), json!(values));
            }
            Some(values) => {
                claims.insert(key.clone(), json!(values[0]));
            }
            None => {
                if let Some(default) = mapper.get("default").filter(|default| !default.is_null()) {
                    claims.insert(key.clone(), default.clone());
                }
            }
        }
    }
    claims
}

/// Where the browser goes when a response was not taken : the site, the error in its query (303).
fn failed(settings: &Settings, error: &AuthError) -> Reply {
    let location = external::failure_location(&settings.site_url, error);
    let query_only = location.split('#').next().unwrap_or(&location).to_owned();
    let mut reply = super::redirect(&query_only);
    reply.status = 303;
    reply
}

/// `POST /sso/saml/acs` : the identity provider posts its response (`SAMLResponse`, `RelayState`) ; the user signs in
/// and the browser goes to its page, with a session (`#access_token=`) or a code (PKCE).
///
/// # Errors
///
/// SAML off ; what fails afterwards sends the browser to the site with the error.
pub(super) async fn acs(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<Reply> {
    if !settings.saml {
        return Err(disabled());
    }
    match take_response(context, settings, asked, now).await {
        Ok(location) => Ok(super::redirect(&location)),
        Err(error) => Ok(failed(settings, &error)),
    }
}

async fn take_response(context: &Context, settings: &Settings, asked: &Asked, now: i64) -> Result<String> {
    let form: BTreeMap<String, String> =
        am_supabase::rest::parse::pairs(&String::from_utf8_lossy(&asked.body)).into_iter().collect();
    let encoded = form
        .get("SAMLResponse")
        .filter(|response| !response.is_empty())
        .ok_or_else(|| AuthError::validation("SAMLResponse is missing"))?;
    let relay = form.get("RelayState").filter(|relay| uuid::Uuid::parse_str(relay).is_ok()).cloned();
    // The request it answers : taken once.
    let state = match &relay {
        Some(relay) => Some(
            context
                .sql_json(
                    "DELETE FROM auth.saml_relay_states WHERE id = $1::uuid RETURNING json_build_object('provider', sso_provider_id, \
                     'request', request_id, 'redirect_to', redirect_to, 'flow', flow_state_id, \
                     'age', extract(epoch from now() - created_at))::text",
                    &[Some(relay.clone())],
                )
                .await
                .map_err(|error| AuthError::unexpected(format!("Database error finding relay state: {error}")))?
                .ok_or_else(|| AuthError::new(404, "saml_relay_state_not_found", "SAML RelayState does not exist, try logging in again?"))?,
        ),
        None => None,
    };
    if state.as_ref().is_some_and(|state| state["age"].as_f64().unwrap_or(f64::MAX) > RELAY_SECONDS as f64) {
        return Err(AuthError::new(
            400,
            "saml_relay_state_expired",
            "SAML RelayState has expired. Try logging in again?",
        ));
    }
    // The provider : the one of the request, else the one the response names (sent unasked).
    let provider = match &state {
        Some(state) => {
            context
                .sql_json(
                    "SELECT json_build_object('id', p.id, 'xml', s.metadata_xml, 'mapping', s.attribute_mapping, 'entity', s.entity_id)::text \
                     FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id WHERE p.id = $1::uuid",
                    &[state["provider"].as_str().map(str::to_owned)],
                )
                .await
        }
        None => {
            let issuer = unasked_issuer(encoded).ok_or_else(|| AuthError::validation("The SAML response names no issuer"))?;
            context
                .sql_json(
                    "SELECT json_build_object('id', p.id, 'xml', s.metadata_xml, 'mapping', s.attribute_mapping, 'entity', s.entity_id)::text \
                     FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id WHERE s.entity_id = $1::text",
                    &[Some(issuer)],
                )
                .await
        }
    }
    .map_err(|error| AuthError::unexpected(format!("Database error finding SSO provider: {error}")))?
    .ok_or_else(|| AuthError::new(404, "saml_idp_not_found", "SAML Identity Provider not found"))?;
    let read = saml::identity_provider(provider["xml"].as_str().unwrap_or_default())
        .map_err(|error| AuthError::unexpected(format!("Error parsing SAML Metadata: {error}")))?;
    let (sp, acs) = (entity_id(settings), acs_url(settings));
    let expected = saml::Expected {
        entity_id: &sp,
        acs: &acs,
        provider: &read,
        request_id: state.as_ref().and_then(|state| state["request"].as_str()),
        now,
    };
    let assertion = saml::read_response(encoded, &expected).map_err(|error| {
        tracing::info!(%error, "a SAML response was refused");
        AuthError::validation(format!("SAML Assertion is not valid: {error}"))
    })?;
    let subject = user_id_of(&assertion).ok_or_else(|| {
        AuthError::new(
            400,
            "saml_assertion_no_user_id",
            "SAML Assertion did not contain a persistent Subject Identifier attribute or Subject NameID uniquely identifying this user",
        )
    })?;
    let mut claims = claims_of(&assertion, &provider["mapping"]);
    let email = claims
        .get("email")
        .and_then(Value::as_str)
        .filter(|email| !email.is_empty())
        .map(str::to_owned)
        .or_else(|| email_of(&assertion))
        .ok_or_else(|| {
            AuthError::new(400, "saml_assertion_no_email", "SAML Assertion does not contain an email address")
        })?;
    claims.insert("email".to_owned(), json!(email));
    let data = UserData {
        emails: vec![Email { email: email.clone(), verified: true, primary: true }],
        claims: Claims {
            iss: provider["entity"].as_str().unwrap_or_default().to_owned(),
            sub: subject,
            email,
            custom_claims: claims,
            ..Claims::default()
        },
    };
    let kind = format!("sso:{}", provider["id"].as_str().unwrap_or_default());
    let user_id = external::account(context, settings, &kind, &data, false, now).await?;
    let target = state
        .as_ref()
        .and_then(|state| state["redirect_to"].as_str())
        .filter(|target| !target.is_empty())
        .map_or_else(|| settings.site_url.clone(), str::to_owned);
    if let Some(flow) = state.as_ref().and_then(|state| state["flow"].as_str()) {
        let code = uuid::Uuid::new_v4().to_string();
        context
            .sql(
                "UPDATE auth.flow_state SET auth_code = $2::text, user_id = $3::uuid, auth_code_issued_at = now(), updated_at = now() \
                 WHERE id = $1::uuid",
                &[Some(flow.to_owned()), Some(code.clone()), Some(user_id)],
            )
            .await
            .map_err(|error| AuthError::unexpected(format!("Database error saving flow state: {error}")))?;
        let address = target.split('#').next().unwrap_or(&target);
        let (base, query) = address.split_once('?').unwrap_or((address, ""));
        let mut values: BTreeMap<String, String> = am_supabase::rest::parse::pairs(query).into_iter().collect();
        values.insert("code".to_owned(), code);
        return Ok(format!("{base}?{}", go_encode(&values)));
    }
    let signed = super::sessions::issue(context, settings, asked, &user_id, "sso/saml", None, now).await?;
    let session: Value = serde_json::from_slice(&signed.body).unwrap_or(Value::Null);
    let mut fragment = BTreeMap::new();
    for name in ["access_token", "token_type", "expires_in", "expires_at", "refresh_token"] {
        let value = match &session[name] {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        fragment.insert(name.to_owned(), value);
    }
    Ok(format!("{target}#{}", go_encode(&fragment)))
}

/// The issuer a response names, read without checking it : the provider of a response sent unasked.
fn unasked_issuer(encoded: &str) -> Option<String> {
    let compact: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let text = String::from_utf8(STANDARD.decode(compact).ok()?).ok()?;
    let response = saml::xml::parse(&text).ok()?;
    let issuer = response.child(saml::ASSERTION, "Issuer").map(|issuer| issuer.text().trim().to_owned());
    issuer.or_else(|| {
        response
            .child(saml::ASSERTION, "Assertion")
            .and_then(|assertion| assertion.child(saml::ASSERTION, "Issuer"))
            .map(|issuer| issuer.text().trim().to_owned())
    })
}

#[cfg(test)]
#[path = "sso_tests.rs"]
mod tests;
