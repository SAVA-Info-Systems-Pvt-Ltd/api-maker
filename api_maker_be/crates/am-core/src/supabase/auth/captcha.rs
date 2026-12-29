//! Proof that a person asks (`[auth.captcha]`) : where it is on, who signs up, signs in with a password or asks for a mail or
//! an SMS sends the token of hCaptcha or of Cloudflare Turnstile (`gotrue_meta_security.captcha_token`, the `captchaToken` of
//! supabase-js), which is checked with the secret of the settings before anything else happens. The server of the project
//! (the secret key) needs none.
//!
//! A project without that secret can check no token. Supabase does not start with such settings ; API Maker did, and its people
//! signed in. They still do : nobody is asked, and it is said wherever somebody looks ([`unchecked`]).

use std::time::Duration;

use am_supabase::config::Project;
use serde_json::Value;

use super::{AuthError, Result, admin_only, params};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context};

/// How long the service may take to answer.
const PATIENCE: Duration = Duration::from_secs(10);

/// The services, by their name in the settings, and where each one checks a token.
const SERVICES: [(&str, &str); 2] = [
    ("hcaptcha", "https://hcaptcha.com/siteverify"),
    ("turnstile", "https://challenges.cloudflare.com/turnstile/v0/siteverify"),
];

/// The service of the settings : where a token is checked, and the secret which asks.
///
/// # Errors
///
/// What is missing in them.
fn service(project: &Project) -> std::result::Result<(&str, &str), String> {
    let name = project.text("auth.captcha.provider").unwrap_or_default();
    let (_, address) = SERVICES
        .iter()
        .find(|(known, _)| *known == name)
        .ok_or_else(|| format!("its provider is \"{name}\", not \"hcaptcha\" or \"turnstile\""))?;
    let secret = project.text("auth.captcha.secret").map(str::trim).filter(|secret| !secret.is_empty());
    let secret = secret.ok_or("its secret is not set on this machine")?;
    Ok((project.text("auth.captcha.verify_url").unwrap_or(address), secret))
}

/// Why nobody is asked for a proof, where the settings ask for one.
#[must_use]
pub fn unchecked(project: &Project) -> Option<String> {
    let is_on = project.flag("auth.captcha.enabled").unwrap_or(false);
    let why = is_on.then(|| service(project).err()).flatten()?;
    Some(format!("CAPTCHA is on, and {why} : nobody is asked to prove that a person signs in, until it is."))
}

/// Whether a request is one which needs the proof, where it is on.
pub(super) fn is_asked(method: &str, path: &str, grant: Option<&str>) -> bool {
    method == "POST"
        && match path {
            "/signup"
            | "/recover"
            | "/resend"
            | "/magiclink"
            | "/otp"
            | "/sso"
            | "/passkeys/authentication/options" => true,
            // Who shows a code of a flow, a refresh token or a token of a provider was asked before.
            "/token" => !matches!(grant, Some("pkce" | "refresh_token" | "id_token")),
            _ => false,
        }
}

/// Checks the proof of a request, where the settings ask for one.
///
/// # Errors
///
/// `captcha_failed` when there is no token, or the service refuses it ; `unexpected_failure` when it could not be asked.
pub(super) async fn check(context: &Context, asked: &Asked, caller: &Caller) -> Result<()> {
    let project = &context.project;
    if !project.flag("auth.captcha.enabled").unwrap_or(false) || admin_only(caller).is_ok() {
        return Ok(());
    }
    let Ok((address, secret)) = service(project) else { return Ok(()) };
    let refused =
        |why: &str| AuthError::new(400, "captcha_failed", format!("captcha protection: request disallowed ({why})"));
    let body = params::some_of(asked, &params::CAPTCHA)?;
    let token = body
        .get("gotrue_meta_security")
        .and_then(|security| security.get("captcha_token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| refused("no captcha_token found"))?;
    let not_asked = |why: &dyn std::fmt::Display| {
        tracing::error!(%why, "[auth.captcha] is on, and nobody could be asked about a token : the request is refused");
        AuthError::unexpected("captcha verification process failed")
    };
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("remoteip", &super::ip_of(asked))
        .append_pair("response", token)
        .append_pair("secret", secret)
        .finish();
    let sent = crate::fetch::Asked {
        method: "POST".to_owned(),
        url: address.to_owned(),
        headers: vec![("content-type".to_owned(), "application/x-www-form-urlencoded".to_owned())],
        body: form.into_bytes(),
    };
    let answered = crate::fetch::once(sent, PATIENCE, 64 * 1024).await.map_err(|error| not_asked(&error))?;
    let answer: Value = serde_json::from_slice(&answered.body).map_err(|error| not_asked(&error))?;
    if answer["success"].as_bool() == Some(true) {
        return Ok(());
    }
    let codes: Vec<&str> = answer["error-codes"]
        .as_array()
        .map(|codes| codes.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    Err(refused(&codes.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_opens_a_door_is_asked() {
        for path in ["/signup", "/otp", "/recover", "/resend", "/magiclink", "/sso", "/passkeys/authentication/options"]
        {
            assert!(is_asked("POST", path, None), "{path}");
        }
        assert!(is_asked("POST", "/token", Some("password")));
        assert!(is_asked("POST", "/token", None));
        for grant in ["pkce", "refresh_token", "id_token"] {
            assert!(!is_asked("POST", "/token", Some(grant)), "{grant}");
        }
        for (method, path) in
            [("GET", "/user"), ("PUT", "/user"), ("POST", "/verify"), ("POST", "/logout"), ("POST", "/factors")]
        {
            assert!(!is_asked(method, path, None), "{method} {path}");
        }
    }
}
