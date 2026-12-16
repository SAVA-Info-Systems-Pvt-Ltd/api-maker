//! Secrets from the environment : variables of the environment of the server which the code of an account reads as
//! secrets, after its default secret (`g.sys.system.getSecret('NAME')`).
//!
//! - **The server's** : the variables of its environment (its `.env` file under the environment of the process) whose
//!   names the setting `secretsFromEnvironment` lists : names, or prefixes ending with `*` (`STRIPE_*,OPENAI_API_KEY`).
//!   Empty by default : no variable is read until who runs the server says which. The panel never changes the list :
//!   the code of an account must not read the passwords the server itself runs with.
//! - **The project's** : the account of the project a server runs (`[project] admin_path`) reads the values its Edge
//!   Functions get too : the names Supabase gives them (`SUPABASE_URL`, the keys…), the names `[secrets] env` of its
//!   `config.toml` lists, read from the process and the project's `.env` files, `edge_functions/.env`,
//!   `supabase/functions/.env` and `[edge_runtime.secrets]` ([`crate::supabase::functions::secrets`]).
//!
//! The admin panel shows them read-only : their names, where each comes from, and a digest of the value
//! (SHA-256, as Supabase's dashboard shows the secrets of its functions) ; never a value.

use std::sync::Arc;

use bson::{Bson, Document};
use sha2::{Digest as _, Sha256};

use crate::app::App;

/// A variable code of an account reads as a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvSecret {
    /// Its name.
    pub name: String,
    /// Its value.
    pub value: String,
    /// Where it comes from, in the words of the panel.
    pub source: String,
}

impl EnvSecret {
    /// What the panel shows of it : its name, its source and the digest of its value.
    #[must_use]
    pub fn shown(&self) -> serde_json::Value {
        serde_json::json!({ "name": self.name, "source": self.source, "digest": digest(&self.value) })
    }
}

/// Where a variable of the server's environment comes from, in the words of the panel.
pub const FROM_SERVER: &str = "Environment of the server";

/// The names and prefixes of a list : `STRIPE_*, OPENAI_API_KEY` (commas, spaces and lines between them).
#[must_use]
pub fn patterns(list: &str) -> Vec<String> {
    list.split(|letter: char| letter == ',' || letter.is_whitespace())
        .map(str::trim)
        .filter(|pattern| !pattern.is_empty() && *pattern != "*")
        .map(str::to_owned)
        .collect()
}

/// Whether a name is one the patterns allow : the same name, or one which starts with the prefix of a pattern ending
/// with `*`. A lone `*` allows nothing : every variable of a server is never what is meant.
#[must_use]
pub fn allowed(name: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|pattern| match pattern.strip_suffix('*') {
        Some(prefix) => !prefix.is_empty() && name.starts_with(prefix),
        None => pattern == name,
    })
}

/// The SHA-256 of a value, in small hexadecimal letters.
#[must_use]
pub fn digest(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

/// The variables of the server's environment its setting `secretsFromEnvironment` lists, by their names.
#[must_use]
pub fn of_server(settings: &am_settings::Settings) -> Vec<EnvSecret> {
    let listed = patterns(&settings.am.secrets_from_environment);
    if listed.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<EnvSecret> = settings
        .env
        .iter()
        .filter(|(name, _)| allowed(name, &listed))
        .map(|(name, value)| EnvSecret { name: name.clone(), value: value.clone(), source: FROM_SERVER.to_owned() })
        .collect();
    found.sort_by(|left, right| left.name.cmp(&right.name));
    found
}

/// The project a server runs, when the account `user` is its account.
#[must_use]
pub fn project_of(app: &App, user: &bson::oid::ObjectId) -> Option<Arc<crate::supabase::Context>> {
    app.supabase.get().filter(|context| context.account() == Some(*user))
}

/// Whether the project of an account may be one only the server of this agent knows : the server runs a project, and the
/// environment of the project (the secrets of its functions, the address of its database) and its keys are read there
/// alone. What needs one of them is left to the server.
#[must_use]
pub fn is_at_the_server(app: &App) -> bool {
    app.agent.is_some() && !app.settings.am.project.trim().is_empty()
}

/// The variables of the server's environment its setting lists ([`of_server`]), read once a process.
#[must_use]
pub fn server_list(app: &App) -> Arc<Vec<EnvSecret>> {
    Arc::clone(app.env_secrets.get_or_init(|| Arc::new(of_server(&app.settings))))
}

/// The variables code of the account `user` reads as secrets : the project's (when it is the project's account) over
/// the server's, by their names.
#[must_use]
pub fn of_account(app: &App, user: &bson::oid::ObjectId) -> Arc<Vec<EnvSecret>> {
    let server = server_list(app);
    let Some(context) = project_of(app, user) else { return server };
    let project = context.secrets();
    if server.is_empty() {
        return project;
    }
    let mut all = Vec::clone(&server);
    for secret in project.iter() {
        match all.iter_mut().find(|found| found.name == secret.name) {
            Some(found) => *found = secret.clone(),
            None => all.push(secret.clone()),
        }
    }
    all.sort_by(|left, right| left.name.cmp(&right.name));
    Arc::new(all)
}

/// The value of a variable by its name, as `getSecret` answers it.
#[must_use]
pub fn value_of(secrets: &[EnvSecret], name: &str) -> Option<Bson> {
    secrets.iter().find(|secret| secret.name == name).map(|secret| Bson::String(secret.value.clone()))
}

/// What `getSecret` answers once the environment of the account is read too : `answer` is what the secret of the
/// account gave for `paths` (a name, or a list of names), a name it had no value for is read from `secrets`.
/// The environment is read only when a value is missing ([`needs_environment`]).
#[must_use]
pub fn with_environment(answer: Bson, paths: Option<&Bson>, secrets: &[EnvSecret]) -> Bson {
    match (paths, answer) {
        (Some(Bson::String(name)), Bson::Undefined) => value_of(secrets, name).unwrap_or(Bson::Undefined),
        (Some(Bson::Array(names)), Bson::Array(mut values)) => {
            for (name, value) in names.iter().zip(values.iter_mut()) {
                if let (Bson::String(name), Bson::Undefined) = (name, &*value) {
                    *value = value_of(secrets, name).unwrap_or(Bson::Undefined);
                }
            }
            Bson::Array(values)
        }
        (_, answer) => answer,
    }
}

/// Whether an answer of `getSecret` misses a value the environment may have : a name, or a name of a list, without
/// a value.
#[must_use]
pub fn needs_environment(answer: &Bson, paths: Option<&Bson>) -> bool {
    match (paths, answer) {
        (Some(Bson::String(_)), Bson::Undefined) => true,
        (Some(Bson::Array(names)), Bson::Array(values)) => names
            .iter()
            .zip(values.iter())
            .any(|(name, value)| matches!((name, value), (Bson::String(_), Bson::Undefined))),
        _ => false,
    }
}

/// The cards the page Secrets shows beside the secret items, read-only : the server's environment, and the project's
/// secrets for the account of a project.
#[must_use]
pub fn cards(app: &App, user: &bson::oid::ObjectId) -> serde_json::Value {
    let listed = patterns(&app.settings.am.secrets_from_environment);
    let server: Vec<serde_json::Value> = of_server(&app.settings).iter().map(EnvSecret::shown).collect();
    let mut cards = vec![serde_json::json!({
        "key": "environment",
        "name": "Environment",
        "readOnly": true,
        "patterns": listed,
        "setting": "am__secretsFromEnvironment",
        "items": server,
    })];
    if let Some(context) = project_of(app, user) {
        let items: Vec<serde_json::Value> = context.secrets().iter().map(EnvSecret::shown).collect();
        cards.push(serde_json::json!({
            "key": "supabase",
            "name": "Supabase",
            "readOnly": true,
            "patterns": context.project.secrets_env,
            "project": context.project.name,
            "items": items,
        }));
    }
    serde_json::json!({ "cards": cards })
}

/// The variables as a document of their names, for a test.
#[must_use]
pub fn document_of(secrets: &[EnvSecret]) -> Document {
    secrets.iter().map(|secret| (secret.name.clone(), Bson::String(secret.value.clone()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(name: &str, value: &str) -> EnvSecret {
        EnvSecret { name: name.to_owned(), value: value.to_owned(), source: FROM_SERVER.to_owned() }
    }

    #[test]
    fn a_list_names_variables_and_prefixes() {
        assert_eq!(patterns("STRIPE_*, OPENAI_API_KEY\nX"), ["STRIPE_*", "OPENAI_API_KEY", "X"]);
        assert_eq!(patterns(""), Vec::<String>::new());
        assert_eq!(patterns(" , ,"), Vec::<String>::new());
        let listed = patterns("STRIPE_*,OPENAI_API_KEY");
        assert!(allowed("STRIPE_KEY", &listed));
        assert!(allowed("STRIPE_", &listed));
        assert!(allowed("OPENAI_API_KEY", &listed));
        assert!(!allowed("OPENAI_API_KEY_2", &listed));
        assert!(!allowed("PATH", &listed));
        assert!(!allowed("stripe_key", &listed), "names are told apart by their case, as the environment does");
    }

    #[test]
    fn a_lone_star_allows_nothing() {
        assert_eq!(patterns("*"), Vec::<String>::new());
        assert!(!allowed("PATH", &["*".to_owned()]), "every variable of a server is never what is meant");
    }

    #[tokio::test]
    async fn the_server_lists_only_what_its_setting_names() {
        let variables = [("STRIPE_KEY", "sk_1"), ("STRIPE_HOOK", "wh_1"), ("OTHER", "never")];
        let (app, _root) = crate::testing::app_with(&variables).await;
        assert!(of_server(&app.settings).is_empty(), "nothing by default");
        let mut listed = variables.to_vec();
        listed.push(("am__secretsFromEnvironment", "STRIPE_*"));
        let (app, _root) = crate::testing::app_with(&listed).await;
        let found = of_server(&app.settings);
        let names: Vec<&str> = found.iter().map(|secret| secret.name.as_str()).collect();
        assert_eq!(names, ["STRIPE_HOOK", "STRIPE_KEY"]);
        assert!(found.iter().all(|secret| secret.source == FROM_SERVER));
    }

    #[test]
    fn get_secret_reads_the_environment_for_what_the_secret_lacks() {
        let secrets = [secret("STRIPE_KEY", "sk_1"), secret("OTHER", "o")];
        // A name.
        let paths = Bson::String("STRIPE_KEY".to_owned());
        assert!(needs_environment(&Bson::Undefined, Some(&paths)));
        assert_eq!(with_environment(Bson::Undefined, Some(&paths), &secrets), Bson::String("sk_1".to_owned()));
        // The secret of the account wins.
        let own = Bson::String("from the secret".to_owned());
        assert!(!needs_environment(&own, Some(&paths)));
        assert_eq!(with_environment(own.clone(), Some(&paths), &secrets), own);
        // A name the environment does not have either.
        let missing = Bson::String("NOPE".to_owned());
        assert_eq!(with_environment(Bson::Undefined, Some(&missing), &secrets), Bson::Undefined);
        // A list : each name the secret lacks.
        let names = Bson::Array(vec![
            Bson::String("a.b".to_owned()),
            Bson::String("STRIPE_KEY".to_owned()),
            Bson::String("NOPE".to_owned()),
        ]);
        let answer = Bson::Array(vec![Bson::Int32(1), Bson::Undefined, Bson::Undefined]);
        assert!(needs_environment(&answer, Some(&names)));
        assert_eq!(
            with_environment(answer, Some(&names), &secrets),
            Bson::Array(vec![Bson::Int32(1), Bson::String("sk_1".to_owned()), Bson::Undefined])
        );
        // The steps of one path are a list too : not names of the environment.
        let steps = Bson::Array(vec![Bson::Array(vec![Bson::String("STRIPE_KEY".to_owned())])]);
        let answer = Bson::Array(vec![Bson::Undefined]);
        assert!(!needs_environment(&answer, Some(&steps)));
        assert_eq!(with_environment(answer.clone(), Some(&steps), &secrets), answer);
        // Nothing asked.
        assert!(!needs_environment(&Bson::Undefined, None));
    }

    #[test]
    fn the_panel_sees_a_digest_never_a_value() {
        let shown = secret("STRIPE_KEY", "sk_1").shown();
        assert_eq!(shown["name"], "STRIPE_KEY");
        assert_eq!(shown["source"], FROM_SERVER);
        assert_eq!(shown["digest"], "92493e6fad3e4152df1bd7fe5c168d281fd1e0817f9a07c6e51d49d3c88f144a");
        assert!(!shown.to_string().contains("sk_1"), "{shown}");
        assert_eq!(shown.as_object().map(serde_json::Map::len), Some(3));
    }
}

/// The page Secrets asks for the read-only cards : `POST /api/sites/secrets-environment/:apiPath/cards`.
pub mod pages {
    use std::sync::Arc;

    use bson::Bson;

    use crate::app::App;
    use crate::error::Thrown;

    /// The route of a request : the `apiPath` of the account, when the request is for the cards.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<String> {
        if method != "POST" {
            return None;
        }
        let api_path = path.strip_prefix("/api/sites/secrets-environment/")?.strip_suffix("/cards")?;
        (!api_path.is_empty() && !api_path.contains('/')).then(|| api_path.to_owned())
    }

    /// The name the requests are counted under.
    pub const ID: &str = "POST /api/sites/secrets-environment/:apiPath/cards";

    /// The cards of the account of the path ([`super::cards`]).
    ///
    /// # Errors
    ///
    /// When the account is not found.
    pub async fn handle(app: &Arc<App>, api_path: &str) -> Result<Bson, Thrown> {
        let user = app
            .account_of_path(api_path)
            .await?
            .ok_or_else(|| Thrown::not_found(format!("Invalid user path '{api_path}' provided.")))?;
        let id = user.get_object_id("_id").map_err(|_| Thrown::bad_request("The account has no id."))?;
        Ok(crate::sites::owner::answer(super::cards(app, &id)))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_route_is_found_by_its_path() {
            assert_eq!(of_path("POST", "/api/sites/secrets-environment/admin/cards").as_deref(), Some("admin"));
            assert_eq!(of_path("GET", "/api/sites/secrets-environment/admin/cards"), None);
            assert_eq!(of_path("POST", "/api/sites/secrets-environment//cards"), None);
            assert_eq!(of_path("POST", "/api/sites/secrets-environment/a/b/cards"), None);
            assert_eq!(of_path("POST", "/api/sites/secrets-environment/admin/other"), None);
        }
    }
}
