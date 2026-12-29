//! The bodies of `/auth/v1`. GoTrue reads each one into a struct of Go : a field of another type is refused in Go's words, the
//! name of a field counts whatever its letters are, `null` says nothing, and what the struct has no field for is left out.

use serde_json::{Map, Value};

use super::{AuthError, Result};
use crate::supabase::{Asked, tokens};

/// The type of a field, as the struct of GoTrue says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// `string`.
    Text,
    /// `bool`.
    Flag,
    /// `map[string]interface{}`.
    Object,
    /// `models.SAMLAttributeMapping`.
    Mapping,
    /// `[]string`.
    Texts,
    /// `uuid.UUID`.
    Id,
    /// `json.RawMessage`, or a struct which is read where it is used.
    Any,
}

impl Kind {
    /// Go's name of the type.
    const fn name(self) -> &'static str {
        match self {
            Self::Text => "string",
            Self::Flag => "bool",
            Self::Object => "map[string]interface {}",
            Self::Mapping => "models.SAMLAttributeMapping",
            Self::Texts => "[]string",
            Self::Id => "uuid.UUID",
            Self::Any => "json.RawMessage",
        }
    }

    fn takes(self, value: &Value) -> bool {
        match self {
            Self::Text | Self::Id => value.is_string(),
            Self::Flag => value.is_boolean(),
            Self::Object | Self::Mapping => value.is_object(),
            Self::Texts => value.is_array(),
            Self::Any => true,
        }
    }
}

/// A struct of GoTrue : its name and its fields.
#[derive(Debug)]
pub(super) struct Shape {
    name: &'static str,
    fields: &'static [(&'static str, Kind)],
}

use Kind::{Any, Flag, Id, Mapping, Object, Text, Texts};

/// `POST /signup`.
pub(super) const SIGNUP: Shape = Shape {
    name: "SignupParams",
    fields: &[
        ("email", Text),
        ("phone", Text),
        ("password", Text),
        ("data", Object),
        ("channel", Text),
        ("code_challenge_method", Text),
        ("code_challenge", Text),
    ],
};
/// `PUT /user`.
pub(super) const USER_UPDATE: Shape = Shape {
    name: "UserUpdateParams",
    fields: &[
        ("email", Text),
        ("password", Text),
        ("current_password", Text),
        ("nonce", Text),
        ("data", Object),
        ("app_metadata", Object),
        ("phone", Text),
        ("channel", Text),
        ("code_challenge", Text),
        ("code_challenge_method", Text),
    ],
};
/// `POST /otp`.
pub(super) const OTP: Shape = Shape {
    name: "OtpParams",
    fields: &[
        ("email", Text),
        ("phone", Text),
        ("create_user", Flag),
        ("data", Object),
        ("channel", Text),
        ("code_challenge_method", Text),
        ("code_challenge", Text),
    ],
};
/// `POST /magiclink`.
pub(super) const MAGIC_LINK: Shape = Shape {
    name: "MagicLinkParams",
    fields: &[("email", Text), ("data", Object), ("code_challenge_method", Text), ("code_challenge", Text)],
};
/// `POST /recover`.
pub(super) const RECOVER: Shape = Shape {
    name: "RecoverParams",
    fields: &[("email", Text), ("code_challenge", Text), ("code_challenge_method", Text)],
};
/// `POST /resend`.
pub(super) const RESEND: Shape = Shape {
    name: "ResendConfirmationParams",
    fields: &[
        ("type", Text),
        ("email", Text),
        ("phone", Text),
        ("code_challenge", Text),
        ("code_challenge_method", Text),
    ],
};
/// What every request which opens a door may hold beside its own fields ([`super::captcha`]).
pub(super) const CAPTCHA: Shape = Shape { name: "captchaRequest", fields: &[("gotrue_meta_security", Any)] };
/// `POST /verify`.
pub(super) const VERIFY: Shape = Shape {
    name: "VerifyParams",
    fields: &[
        ("type", Text),
        ("token", Text),
        ("token_hash", Text),
        ("email", Text),
        ("phone", Text),
        ("redirect_to", Text),
    ],
};
/// `POST /token?grant_type=password`.
pub(super) const PASSWORD_GRANT: Shape =
    Shape { name: "PasswordGrantParams", fields: &[("email", Text), ("phone", Text), ("password", Text)] };
/// `POST /token?grant_type=refresh_token`.
pub(super) const REFRESH_GRANT: Shape = Shape { name: "RefreshTokenGrantParams", fields: &[("refresh_token", Text)] };
/// `POST /token?grant_type=pkce`.
pub(super) const PKCE_GRANT: Shape =
    Shape { name: "PKCEGrantParams", fields: &[("auth_code", Text), ("code_verifier", Text)] };
/// `POST /token?grant_type=id_token`.
pub(super) const ID_TOKEN_GRANT: Shape = Shape {
    name: "IdTokenGrantParams",
    fields: &[
        ("id_token", Text),
        ("access_token", Text),
        ("nonce", Text),
        ("provider", Text),
        ("client_id", Text),
        ("issuer", Text),
        ("link_identity", Flag),
    ],
};
/// `POST /factors`.
pub(super) const ENROLL: Shape = Shape {
    name: "EnrollFactorParams",
    fields: &[("friendly_name", Text), ("factor_type", Text), ("issuer", Text), ("phone", Text)],
};
/// `POST /factors/{id}/challenge` of a phone or of WebAuthn.
pub(super) const CHALLENGE: Shape =
    Shape { name: "ChallengeFactorParams", fields: &[("channel", Text), ("webauthn", Any)] };
/// `POST /factors/{id}/verify`.
pub(super) const VERIFY_FACTOR: Shape =
    Shape { name: "VerifyFactorParams", fields: &[("challenge_id", Id), ("code", Text), ("webauthn", Any)] };
/// `POST /factors/recovery-codes`.
pub(super) const MAKE_RECOVERY_CODES: Shape =
    Shape { name: "RecoveryCodesGenerateParams", fields: &[("friendly_name", Text)] };
/// `POST /factors/recovery-codes/verify`.
pub(super) const USE_RECOVERY_CODE: Shape = Shape { name: "RecoveryCodesVerifyParams", fields: &[("code", Text)] };
/// `POST /passkeys/registration/verify`.
pub(super) const PASSKEY_REGISTRATION: Shape =
    Shape { name: "PasskeyRegistrationVerifyParams", fields: &[("challenge_id", Text), ("credential", Any)] };
/// `POST /passkeys/authentication/verify`.
pub(super) const PASSKEY_AUTHENTICATION: Shape =
    Shape { name: "PasskeyAuthenticationVerifyParams", fields: &[("challenge_id", Text), ("credential", Any)] };
/// `PATCH /passkeys/{id}`.
pub(super) const PASSKEY_UPDATE: Shape = Shape { name: "PasskeyUpdateParams", fields: &[("friendly_name", Text)] };
/// `POST /invite`.
pub(super) const INVITE: Shape = Shape { name: "InviteParams", fields: &[("email", Text), ("data", Object)] };
/// `POST /admin/users`, `PUT /admin/users/{id}`.
pub(super) const ADMIN_USER: Shape = Shape {
    name: "AdminUserParams",
    fields: &[
        ("id", Text),
        ("aud", Text),
        ("role", Text),
        ("email", Text),
        ("phone", Text),
        ("password", Text),
        ("password_hash", Text),
        ("email_confirm", Flag),
        ("phone_confirm", Flag),
        ("user_metadata", Object),
        ("app_metadata", Object),
        ("ban_duration", Text),
    ],
};
/// `DELETE /admin/users/{id}`.
pub(super) const ADMIN_DELETE: Shape = Shape { name: "adminUserDeleteParams", fields: &[("should_soft_delete", Flag)] };
/// `PUT /admin/users/{id}/factors/{factor}`.
pub(super) const ADMIN_FACTOR: Shape =
    Shape { name: "adminUserUpdateFactorParams", fields: &[("friendly_name", Text), ("phone", Text)] };
/// `POST /admin/generate_link`.
pub(super) const GENERATE_LINK: Shape = Shape {
    name: "GenerateLinkParams",
    fields: &[
        ("type", Text),
        ("email", Text),
        ("new_email", Text),
        ("password", Text),
        ("data", Object),
        ("redirect_to", Text),
    ],
};
/// `POST /sso`.
pub(super) const SSO: Shape = Shape {
    name: "SingleSignOnParams",
    fields: &[
        ("provider_id", Id),
        ("domain", Text),
        ("redirect_to", Text),
        ("skip_http_redirect", Flag),
        ("code_challenge", Text),
        ("code_challenge_method", Text),
    ],
};
/// `POST /admin/sso/providers`, `PUT /admin/sso/providers/{id}`.
pub(super) const SSO_PROVIDER: Shape = Shape {
    name: "CreateSSOProviderParams",
    fields: &[
        ("type", Text),
        ("metadata_url", Text),
        ("metadata_xml", Text),
        ("domains", Texts),
        ("attribute_mapping", Mapping),
        ("name_id_format", Text),
        ("resource_id", Text),
        ("disabled", Flag),
        ("dedicated_scope", Flag),
    ],
};
/// `POST /admin/custom-providers`, `PUT /admin/custom-providers/{identifier}`.
pub(super) const CUSTOM_PROVIDER: Shape = Shape {
    name: "AdminCustomOAuthProviderParams",
    fields: &[
        ("provider_type", Text),
        ("identifier", Text),
        ("name", Text),
        ("client_id", Text),
        ("client_secret", Text),
        ("acceptable_client_ids", Texts),
        ("scopes", Texts),
        ("pkce_enabled", Flag),
        ("attribute_mapping", Object),
        ("authorization_params", Object),
        ("enabled", Flag),
        ("email_optional", Flag),
        ("custom_claims_allowlist", Texts),
        ("client_auth_method", Text),
        ("client_assertion_audience", Text),
        ("issuer", Text),
        ("discovery_url", Text),
        ("skip_nonce_check", Flag),
        ("authorization_url", Text),
        ("token_url", Text),
        ("userinfo_url", Text),
        ("jwks_uri", Text),
    ],
};

fn unread(why: &str) -> AuthError {
    AuthError::new(400, "bad_json", format!("Could not parse request body as JSON: {why}"))
}

/// The body of a request, read into a struct : its fields under their own names.
///
/// # Errors
///
/// `bad_json` for what is no JSON, no object, or holds a field of another type.
pub(super) fn of(asked: &Asked, shape: &Shape) -> Result<Map<String, Value>> {
    read(&asked.body, shape, &mut |field| {
        // (The proof of a person is a field of every request, read by itself.)
        if field != "gotrue_meta_security" {
            crate::supabase::unmet::note_field(field);
        }
    })
}

/// [`of`] for some fields of a body whose others are read elsewhere.
///
/// # Errors
///
/// The ones of [`of`].
pub(super) fn some_of(asked: &Asked, shape: &Shape) -> Result<Map<String, Value>> {
    read(&asked.body, shape, &mut |_| {})
}

/// [`of`] where a body need not be there.
pub(super) fn of_any(asked: &Asked, shape: &Shape) -> Result<Map<String, Value>> {
    if asked.body.is_empty() { Ok(Map::new()) } else { of(asked, shape) }
}

fn read(body: &[u8], shape: &Shape, unknown: &mut dyn FnMut(&str)) -> Result<Map<String, Value>> {
    let given = tokens::go_unmarshal(body, &format!("api.{}", shape.name)).map_err(|why| unread(&why))?;
    let mut read = Map::new();
    let mut fault = None;
    for (key, value) in given {
        let field = shape
            .fields
            .iter()
            .find(|(name, _)| *name == key)
            .or_else(|| shape.fields.iter().find(|(name, _)| name.eq_ignore_ascii_case(&key)));
        let Some((name, kind)) = field else {
            unknown(&key);
            continue;
        };
        if value.is_null() {
            continue;
        }
        if !kind.takes(&value) {
            // (Go reads on, and tells the first one at the end.)
            fault.get_or_insert_with(|| mismatch(tokens::go_kind(&value), shape.name, name, *kind));
            continue;
        }
        if *kind == Texts
            && let Some((place, other)) = value
                .as_array()
                .and_then(|texts| texts.iter().enumerate().find(|(_, text)| !text.is_string() && !text.is_null()))
        {
            let (given, shape) = (tokens::go_kind(other), shape.name);
            fault.get_or_insert_with(|| {
                format!("json: cannot unmarshal {given} into {shape}.{name}.{place} of type string")
            });
            continue;
        }
        if let (Id, Some(text)) = (*kind, value.as_str())
            && let Err(why) = id(text)
        {
            return Err(unread(&why));
        }
        read.insert((*name).to_owned(), if *kind == Texts { without_nulls(value) } else { value });
    }
    match fault {
        Some(fault) => Err(unread(&fault)),
        None => Ok(read),
    }
}

/// A list of texts, whose `null` is an empty text : Go leaves a text as it was made where it reads `null`.
fn without_nulls(texts: Value) -> Value {
    match texts {
        Value::Array(texts) => texts.into_iter().map(|text| if text.is_null() { "".into() } else { text }).collect(),
        other => other,
    }
}

fn mismatch(given: &str, shape: &str, field: &str, kind: Kind) -> String {
    format!("json: cannot unmarshal {given} into Go struct field {shape}.{field} of type {}", kind.name())
}

/// An id as `gofrs/uuid` reads it, and its words for a text which is none.
///
/// # Errors
///
/// Why it is none.
pub(super) fn id(text: &str) -> std::result::Result<uuid::Uuid, String> {
    if ![32, 34, 36, 38, 41, 45].contains(&text.len()) {
        return Err(format!("uuid: incorrect UUID length {} in string {}", text.len(), tokens::go_quote(text)));
    }
    let digits = |letter: &char| letter.is_ascii_hexdigit();
    uuid::Uuid::parse_str(text).map_err(|_| {
        let written = text.trim_start_matches("urn:uuid:");
        match written.chars().find(|letter| !digits(letter) && !matches!(letter, '-' | '{' | '}')) {
            Some(letter) => format!("encoding/hex: invalid byte: U+{:04X} '{letter}'", u32::from(letter)),
            None => format!("uuid: incorrect UUID format in string {}", tokens::go_quote(text)),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(body: &str, shape: &Shape) -> String {
        read(body.as_bytes(), shape, &mut |_| {}).expect_err("it is refused").message
    }

    #[test]
    fn a_body_is_read_as_go_reads_it() {
        let mut unknown = Vec::new();
        let body = br#"{"Email":"a@b.co","data":{"a":1},"nope":1,"phone":null}"#;
        let read = read(body, &SIGNUP, &mut |name| unknown.push(name.to_owned())).expect("it is read");
        assert_eq!(unknown, ["nope"], "a field nobody reads is told");
        assert_eq!(Value::Object(read), serde_json::json!({ "email": "a@b.co", "data": { "a": 1 } }));
    }

    #[test]
    fn nothing_in_a_list_of_texts_is_an_empty_text() {
        let provider = read(br#"{"domains":["a",null]}"#, &SSO_PROVIDER, &mut |_| ()).expect("it is read");
        assert_eq!(provider["domains"], serde_json::json!(["a", ""]));
    }

    /// As GoTrue 2.200.0 said them.
    #[test]
    fn what_does_not_fit_is_told_in_the_words_of_go() {
        assert_eq!(said("", &SIGNUP), "Could not parse request body as JSON: unexpected end of JSON input");
        assert_eq!(said("{", &SIGNUP), "Could not parse request body as JSON: unexpected end of JSON input");
        assert_eq!(
            said(r#"{"data":"x"}"#, &USER_UPDATE),
            "Could not parse request body as JSON: json: cannot unmarshal string into Go struct field \
             UserUpdateParams.data of type map[string]interface {}"
        );
        assert_eq!(
            said(r#"{"email":1,"password":true}"#, &SIGNUP),
            "Could not parse request body as JSON: json: cannot unmarshal number into Go struct field SignupParams.email \
             of type string"
        );
        assert_eq!(
            said("[1]", &SIGNUP),
            "Could not parse request body as JSON: json: cannot unmarshal array into Go value of type api.SignupParams"
        );
        assert_eq!(
            said(r#"{"challenge_id":"abc"}"#, &VERIFY_FACTOR),
            "Could not parse request body as JSON: uuid: incorrect UUID length 3 in string \"abc\""
        );
        assert_eq!(
            said(r#"{"provider_id":"11111111-1111-4111-8111-11111111111g"}"#, &SSO),
            "Could not parse request body as JSON: encoding/hex: invalid byte: U+0067 'g'"
        );
        assert_eq!(
            said(r#"{"domains":["a",1]}"#, &SSO_PROVIDER),
            "Could not parse request body as JSON: json: cannot unmarshal number into CreateSSOProviderParams.domains.1 \
             of type string"
        );
    }
}
