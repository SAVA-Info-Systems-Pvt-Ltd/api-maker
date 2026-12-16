//! The project's own provider of mails and SMS, in one command : `npx api-maker hook new send-sms --provider=twilio` writes
//! the Edge Function which hands each code to the provider, switches its hook on (`[auth.hook.send_sms]` of `config.toml`)
//! and makes the secret its calls are signed with. The function is the project's from then on : it is read, changed and
//! deployed as any other one.

use std::path::{Path, PathBuf};

use base64::Engine as _;

use super::hooks::Name;
use crate::supabase::config_file::{self, Toml};
use crate::supabase::{Context, functions};

/// What the functions share : the signature checked, the answer of the hook.
const SHARED: &str = include_str!("providers_ts/auth-hook.ts");

/// A provider a function can be written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    /// Its name in the command.
    pub name: &'static str,
    /// The hook it is for.
    pub hook: Name,
    /// The function.
    code: &'static str,
    /// What the function reads from the secrets of the functions.
    pub needs: &'static [&'static str],
}

/// The providers, the first one of each hook the one written when none is named.
pub const PROVIDERS: &[Provider] = &[
    Provider {
        name: "twilio",
        hook: Name::SendSms,
        code: include_str!("providers_ts/send-sms.twilio.ts"),
        needs: &["TWILIO_ACCOUNT_SID", "TWILIO_AUTH_TOKEN", "TWILIO_FROM"],
    },
    Provider {
        name: "messagebird",
        hook: Name::SendSms,
        code: include_str!("providers_ts/send-sms.messagebird.ts"),
        needs: &["MESSAGEBIRD_ACCESS_KEY", "MESSAGEBIRD_ORIGINATOR"],
    },
    Provider {
        name: "vonage",
        hook: Name::SendSms,
        code: include_str!("providers_ts/send-sms.vonage.ts"),
        needs: &["VONAGE_API_KEY", "VONAGE_API_SECRET", "VONAGE_FROM"],
    },
    Provider {
        name: "textlocal",
        hook: Name::SendSms,
        code: include_str!("providers_ts/send-sms.textlocal.ts"),
        needs: &["TEXTLOCAL_API_KEY", "TEXTLOCAL_SENDER"],
    },
    Provider {
        name: "http",
        hook: Name::SendSms,
        code: include_str!("providers_ts/send-sms.http.ts"),
        needs: &["SMS_API_URL", "SMS_API_KEY"],
    },
    Provider {
        name: "resend",
        hook: Name::SendEmail,
        code: include_str!("providers_ts/send-email.resend.ts"),
        needs: &["RESEND_API_KEY", "MAIL_FROM"],
    },
    Provider {
        name: "sendgrid",
        hook: Name::SendEmail,
        code: include_str!("providers_ts/send-email.sendgrid.ts"),
        needs: &["SENDGRID_API_KEY", "MAIL_FROM"],
    },
    Provider {
        name: "postmark",
        hook: Name::SendEmail,
        code: include_str!("providers_ts/send-email.postmark.ts"),
        needs: &["POSTMARK_SERVER_TOKEN", "MAIL_FROM"],
    },
    Provider {
        name: "smtp",
        hook: Name::SendEmail,
        code: include_str!("providers_ts/send-email.smtp.ts"),
        needs: &["SMTP_HOST", "SMTP_PORT", "SMTP_USER", "SMTP_PASS", "MAIL_FROM"],
    },
    Provider {
        name: "http",
        hook: Name::SendEmail,
        code: include_str!("providers_ts/send-email.http.ts"),
        needs: &["MAIL_API_URL", "MAIL_API_KEY", "MAIL_FROM"],
    },
];

/// The names of the providers of a hook.
#[must_use]
pub fn names_of(hook: Name) -> Vec<&'static str> {
    PROVIDERS.iter().filter(|provider| provider.hook == hook).map(|provider| provider.name).collect()
}

/// The hook of a name of the command (`send-sms`, `send_email`) : one of the two which send.
#[must_use]
pub fn hook_of(name: &str) -> Option<Name> {
    match name.replace('_', "-").as_str() {
        "send-sms" | "sms" => Some(Name::SendSms),
        "send-email" | "email" | "mail" => Some(Name::SendEmail),
        _ => None,
    }
}

/// What was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The function.
    pub function: PathBuf,
    /// The function came with the code of the project : what stays on each machine was made, nothing else.
    pub was_there: bool,
    /// The name of its secret, in `.env.secrets`.
    pub secret: &'static str,
    /// What it still needs : the names which have no value yet.
    pub missing: Vec<&'static str>,
}

/// The values Supabase's settings have for a provider (`[auth.sms.twilio]`, `[auth.email.smtp]`), by the names its function
/// reads.
fn known(project: &am_supabase::config::Project, name: &str) -> Vec<(&'static str, String)> {
    if name == "smtp" {
        let text = |key: &str| project.text(&format!("auth.email.smtp.{key}")).filter(|value| !value.is_empty());
        let port = project.number("auth.email.smtp.port").map(|port| port.to_string());
        let from = text("admin_email").map(|email| match text("sender_name") {
            Some(name) => format!("{name} <{email}>"),
            None => email.to_owned(),
        });
        let named = |key: &str| text(key).map(str::to_owned);
        return [
            ("SMTP_HOST", named("host")),
            ("SMTP_PORT", port),
            ("SMTP_USER", named("user")),
            ("SMTP_PASS", named("pass")),
            ("MAIL_FROM", from),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
    }
    let found: &[(&str, &'static str)] = match name {
        "twilio" => &[
            ("account_sid", "TWILIO_ACCOUNT_SID"),
            ("auth_token", "TWILIO_AUTH_TOKEN"),
            ("message_service_sid", "TWILIO_FROM"),
        ],
        "messagebird" => &[("access_key", "MESSAGEBIRD_ACCESS_KEY"), ("originator", "MESSAGEBIRD_ORIGINATOR")],
        "vonage" => &[("api_key", "VONAGE_API_KEY"), ("api_secret", "VONAGE_API_SECRET"), ("from", "VONAGE_FROM")],
        "textlocal" => &[("api_key", "TEXTLOCAL_API_KEY"), ("sender", "TEXTLOCAL_SENDER")],
        _ => &[],
    };
    found
        .iter()
        .filter_map(|(key, variable)| Some((*variable, project.text(&format!("auth.sms.{name}.{key}"))?.to_owned())))
        .filter(|(_, value)| !value.is_empty())
        .collect()
}

/// The secret of a hook, which the engine signs with and the function checks : one of this machine, kept when there is one,
/// and read by the functions.
fn give_secret(
    folder: &Path,
    project: &am_supabase::config::Project,
    secret: &'static str,
    environment: &dyn Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let said = |path: &Path, error: std::io::Error| format!("{} : {error}", path.display());
    if environment(secret).is_none_or(|value| value.is_empty()) {
        let mut random = [0_u8; 32];
        getrandom::fill(&mut random).map_err(|error| format!("no random bytes : {error}"))?;
        let made = format!("v1,whsec_{}", base64::engine::general_purpose::STANDARD.encode(random));
        config_file::write_secret(folder, secret, &made).map_err(|error| said(&folder.join(".env.secrets"), error))?;
    }
    if !project.env_allowed(secret) {
        let mut seen = project.secrets_env.clone();
        seen.push(secret.to_owned());
        config_file::write_keys(folder, "secrets", &[("env", Some(Toml::Texts(seen)))])
            .map_err(|error| said(&folder.join("config.toml"), error))?;
    }
    Ok(())
}

/// The names of `needs` a function finds no value for.
fn missing(
    folder: &Path,
    project: &am_supabase::config::Project,
    needs: impl IntoIterator<Item = &'static str>,
    environment: &dyn Fn(&str) -> Option<String>,
) -> Vec<&'static str> {
    let there = std::fs::read_to_string(config_file::function_secrets_path(folder)).unwrap_or_default();
    let there = am_supabase::env_file::parse(&there);
    let has = |name: &str| {
        there.get(name).is_some_and(|value| !value.is_empty())
            || project.env_allowed(name) && environment(name).is_some_and(|value| !value.is_empty())
    };
    let mut missing = Vec::new();
    for name in needs {
        if !has(name) && !missing.contains(&name) {
            missing.push(name);
        }
    }
    missing
}

/// What the function which sends with the project's own provider can not do without and finds no value for on this machine
/// (`SMTP_HOST`…) : the names its code asks for with `needed`. Nothing where the messages do not go that way : another
/// function, a hook which can not be called, `sending = "catcher"`.
#[must_use]
pub fn unset(context: &Context, hook: Name) -> Vec<&'static str> {
    let (name, kind) = if hook == Name::SendSms { ("send-sms", "sms") } else { ("send-email", "mail") };
    let project = &context.project;
    let hooks = super::hooks::Hooks::of(project);
    let called = match hooks.get(hook) {
        Ok(Some(hook)) => hook.uri.ends_with(&format!("/functions/v1/{name}")),
        _ => false,
    };
    if !called || project.text(&format!("{kind}.sending")) == Some("catcher") {
        return Vec::new();
    }
    let Some(function) = functions::code_of(context, name) else { return Vec::new() };
    let code = std::fs::read_to_string(&function.entry).unwrap_or_default();
    let values = functions::environment(context);
    let is_set = |name: &str| values.iter().any(|(found, value)| found == name && !value.is_empty());
    // Each with its place in the code : named in the order the function asks for them.
    let mut unset: Vec<(usize, &'static str)> = Vec::new();
    for need in PROVIDERS.iter().filter(|provider| provider.hook == hook).flat_map(|provider| provider.needs).copied() {
        let Some(at) = code.find(&format!("needed('{need}')")) else { continue };
        // A relay without a sign-in has no password.
        let is_for_nothing = need == "SMTP_PASS" && !is_set("SMTP_USER");
        if !is_for_nothing && !is_set(need) {
            unset.push((at, need));
        }
    }
    unset.sort_unstable();
    unset.dedup();
    unset.into_iter().map(|(_, name)| name).collect()
}

/// Writes the function of a provider into a project, its hook on. `provider` : its name, else the one Supabase's settings
/// use, else the first one. Where the function came with the code (a server, the machine of another developer), its secret
/// did not : it is made there, and nothing else is written.
///
/// # Errors
///
/// No such provider, a function of that name which is there already, files which can not be written.
pub fn write(
    folder: &Path,
    project: &am_supabase::config::Project,
    hook: Name,
    provider: Option<&str>,
    environment: &dyn Fn(&str) -> Option<String>,
) -> Result<Written, String> {
    let used = || {
        let mut listed = PROVIDERS.iter().filter(|provider| provider.hook == hook);
        let on = |provider: &&Provider| {
            let (kind, name) = if hook == Name::SendSms { ("sms", provider.name) } else { ("email", provider.name) };
            project.flag(&format!("auth.{kind}.{name}.enabled")).unwrap_or(false)
        };
        listed.clone().find(on).or_else(|| listed.next())
    };
    let chosen = match provider {
        Some(name) => PROVIDERS.iter().find(|provider| provider.hook == hook && provider.name == name),
        None => used(),
    };
    let chosen = chosen.ok_or_else(|| {
        format!("there is no provider `{}` : {}", provider.unwrap_or_default(), names_of(hook).join(", "))
    })?;
    let (name, secret) = match hook {
        Name::SendSms => ("send-sms", "SEND_SMS_HOOK_SECRET"),
        _ => ("send-email", "SEND_EMAIL_HOOK_SECRET"),
    };
    // Beside the other functions of the project : the ones which were imported (the folder may hold their secrets
    // alone), or the ones of `supabase/`.
    let imported = folder.join(functions::FOLDER);
    let holds = |root: &Path| {
        std::fs::read_dir(root)
            .is_ok_and(|mut entries| entries.any(|entry| entry.is_ok_and(|entry| entry.path().is_dir())))
    };
    let supabase = folder.parent().map(|app| app.join("supabase").join("functions")).filter(|root| root.is_dir());
    if let Some(there) =
        [Some(&imported), supabase.as_ref()].into_iter().flatten().map(|root| root.join(name)).find(|own| own.exists())
    {
        let table = format!("auth.hook.{}", hook.setting());
        let its = project.flag(&format!("{table}.enabled")).unwrap_or(false)
            && project.text(&format!("{table}.uri")).is_some_and(|uri| uri.ends_with(&format!("/functions/v1/{name}")));
        if !its || environment(secret).is_some_and(|value| !value.is_empty()) {
            return Err(format!("{} is there already : change it, or remove it first", there.display()));
        }
        give_secret(folder, project, secret, environment)?;
        let function = there.join("index.ts");
        let code = std::fs::read_to_string(&function).unwrap_or_default();
        let listed = PROVIDERS.iter().filter(|provider| provider.hook == hook);
        let reads = listed.flat_map(|provider| provider.needs).copied().filter(|name| code.contains(*name));
        return Ok(Written {
            missing: missing(folder, project, reads, environment),
            function,
            was_there: true,
            secret,
        });
    }
    let root = supabase.filter(|_| !holds(&imported)).unwrap_or(imported);
    let own = root.join(name);
    let said = |path: &Path, error: std::io::Error| format!("{} : {error}", path.display());
    let shared = root.join("_shared");
    for folder in [&own, &shared] {
        std::fs::create_dir_all(folder).map_err(|error| said(folder, error))?;
    }
    let entry = own.join("index.ts");
    std::fs::write(&entry, chosen.code).map_err(|error| said(&entry, error))?;
    let shared = shared.join("auth-hook.ts");
    if !shared.exists() {
        std::fs::write(&shared, SHARED).map_err(|error| said(&shared, error))?;
    }
    give_secret(folder, project, secret, environment)?;
    let config = folder.join("config.toml");
    let uri = format!("http://127.0.0.1:{}/functions/v1/{name}", project.port);
    let table = format!("auth.hook.{}", hook.setting());
    let keys = [
        ("enabled", Some(Toml::Bool(true))),
        ("uri", Some(Toml::Text(uri))),
        ("secrets", Some(Toml::Text(format!("env({secret})")))),
    ];
    config_file::write_keys(folder, &table, &keys).map_err(|error| said(&config, error))?;
    // The signature says who calls : no token of a user comes with it.
    config_file::write_keys(folder, &format!("functions.{name}"), &[("verify_jwt", Some(Toml::Bool(false)))])
        .map_err(|error| said(&config, error))?;
    // What Supabase's settings knew of the provider.
    let known = known(project, chosen.name);
    let values: Vec<(&str, Option<&str>)> = known.iter().map(|(name, value)| (*name, Some(value.as_str()))).collect();
    if !values.is_empty() {
        config_file::write_function_secrets(folder, &values)
            .map_err(|error| said(&config_file::function_secrets_path(folder), error))?;
    }
    let missing = missing(folder, project, chosen.needs.iter().copied(), environment);
    Ok(Written { function: entry, was_there: false, secret, missing })
}
