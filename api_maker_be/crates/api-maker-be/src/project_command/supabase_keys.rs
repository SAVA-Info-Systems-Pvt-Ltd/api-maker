//! `supabase gen signing-key` and `supabase gen bearer-jwt` : the keys user tokens are signed with, and a token to try the API with.

use am_core::supabase::cli::{self, BearerToken};
use am_core::supabase::{keys, machine};
use serde_json::Value;

use super::{Failure, Options, absolute, confirmed, context_of, err, out};

/// `supabase gen signing-key [--algorithm ES256|RS256] [--append]` : into the file `[auth] signing_keys_path` names, or printed when the
/// settings name none.
pub(super) fn signing_key(options: &Options) -> Result<(), Failure> {
    let algorithm = options.get("algorithm").unwrap_or("ES256").to_uppercase();
    let made = keys::new_signing_key(&algorithm)?;
    let folder = absolute(&options.folder())?;
    let project = machine::project_of(&folder)?;
    let Some(path) = project.text("auth.signing_keys_path").filter(|path| !path.is_empty()) else {
        out(&format!("{made}\n"));
        err(&format!(
            "\nTo sign the tokens of this project with a key of yours :\n\
             1. signing_keys_path = \"./signing_keys.json\" in [auth] of {}\n\
             2. npx api-maker supabase gen signing-key --algorithm {algorithm} --append\n\
             (Or keep the key above in that file, between [ and ].)\n",
            if project.from_supabase { "supabase/config.toml (or config.jsonc)" } else { "api_maker/config.toml" }
        ));
        return Ok(());
    };
    let file = keys::signing_keys_file(&folder, path, project.from_supabase);
    let mut all: Vec<Value> = match std::fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("{} : {error}", file.display()))?,
        Err(_) => Vec::new(),
    };
    if !options.flag("append") && !all.is_empty() {
        let asks = format!("{} holds {} key(s). Write one new key in their place?", file.display(), all.len());
        if !confirmed(options, &asks, false) {
            return Err(Failure::Check(format!(
                "{} holds keys already : --append adds one, --yes writes one new key in their place (a token they signed is refused then).",
                file.display()
            )));
        }
        all.clear();
    }
    all.push(made);
    let text = serde_json::to_string_pretty(&all).unwrap_or_default();
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
    }
    keys::write_private(&file, &format!("{text}\n")).map_err(|error| format!("{} : {error}", file.display()))?;
    out(&format!("JWT signing key appended to: {} (now contains {} keys)\n", file.display(), all.len()));
    // The first one which may sign is the one that does ; the file is read at a start.
    if all.len() > 1 {
        err("The first key of the file signs, the others are taken : put the new one first to change the key.\n");
    }
    // (Where there is no repository, git says so to nobody.)
    let mut asked = std::process::Command::new("git");
    let ignored =
        asked.args(["check-ignore", "-q"]).arg(&file).current_dir(&folder).stderr(std::process::Stdio::null()).status();
    if ignored.is_ok_and(|status| status.code() == Some(1)) {
        err(&format!("It holds private keys : name {} in .gitignore, so that nobody commits it.\n", file.display()));
    }
    Ok(())
}

/// `supabase gen bearer-jwt --role <role> [--sub <id>] [--exp <time>] [--valid-for 30m] [--payload <json>]`.
pub(super) fn bearer_token(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    let asked = BearerToken {
        role: options.get("role"),
        sub: options.get("sub"),
        exp: options.get("exp"),
        valid_for: options.get("valid-for"),
        payload: options.get("payload"),
    };
    out(&format!("{}\n", cli::bearer_token(&context, asked, chrono::Utc::now().timestamp())?));
    Ok(())
}
