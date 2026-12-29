//! The Supabase section of the admin panel : `POST /api/sites/supabase/:apiPath/<name>`, for the account of the project
//! a server runs (`[project] admin_path`) and its developers. Any other account is told it has no such section.
//!
//! - `overview` : the project, its URLs and ports, its keys (the publishable ones whole, the secret ones masked), how
//!   policies and webhooks are enforced, what was loaded from `api_maker/src`.
//! - `secrets` : the secrets the project's functions read, and its account with `getSecret` (names, sources, digests).
//! - `mail`, `mail-test`, `mail-message`, `mail-clear` : the page Mail and SMS ([`mail`]).
//! - `auth`, `auth-user-delete`, `storage`, `functions`, `realtime`, `policies`, `webhooks`, `import-report`,
//!   `shadow`, `shadow-clear` : the pages which read what the project has ([`sections`]).
//! - `graphql`, `graphql-on`, `graphql-run` : the page GraphQL ([`graphql`]).
//! - `queues`, `queues-on`, `queues-expose`, `queue-create`, `queue-drop`, `queue-purge`, `queue-messages`,
//!   `queue-send`, `queue-message-delete`, `queue-message-archive` : the page Queues ([`queues`]).
//!
//! The other pages of the section add their routes here as they come : each is answered from the project's own
//! context ([`super::Context`]).

use std::sync::Arc;

use bson::{Bson, Document};
use serde_json::{Value, json};

use am_supabase::config::{Changes, PolicyMode, WebhookMode};

pub mod graphql;
pub mod mail;
pub mod queues;
pub mod sections;

use super::Context;
use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A route of the section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `overview` : the project, its URLs, its keys.
    Overview,
    /// `secrets` : the secrets of the project.
    Secrets,
    /// `mail` : the mails the catcher keeps.
    Mail,
    /// `mail-test` : a test mail, or a test SMS.
    MailTest,
    /// `mail-message` : one mail whole.
    MailMessage,
    /// `mail-clear` : mails taken away.
    MailClear,
    /// `auth` : how people sign in, the users.
    Auth,
    /// `auth-user-delete` : a user removed.
    AuthUserDelete,
    /// `storage` : the buckets, the S3 protocol.
    Storage,
    /// `functions` : the Edge Functions.
    Functions,
    /// `realtime` : the tables and channels of Realtime.
    Realtime,
    /// `policies` : row level security.
    Policies,
    /// `webhooks` : the database webhooks and their deliveries.
    Webhooks,
    /// `import-report` : what the move from Supabase did.
    ImportReport,
    /// `unmet-clear` : what the app asked for and nobody knows here, forgotten.
    UnmetClear,
    /// `shadow` : the differences of shadow mode.
    Shadow,
    /// `shadow-clear` : the differences forgotten.
    ShadowClear,
    /// `graphql` : pg_graphql and the address of `/graphql/v1`.
    Graphql,
    /// `graphql-on` : pg_graphql turned on.
    GraphqlOn,
    /// `graphql-run` : a query run as the anon or the secret key.
    GraphqlRun,
    /// `queues` : pgmq, the API, the queues.
    Queues,
    /// `queues-on` : pgmq turned on.
    QueuesOn,
    /// `queues-expose` : the queues exposed to the API (`pgmq_public`).
    QueuesExpose,
    /// `queue-create` : a queue made.
    QueueCreate,
    /// `queue-drop` : a queue dropped.
    QueueDrop,
    /// `queue-purge` : the messages of a queue removed.
    QueuePurge,
    /// `queue-messages` : the messages of a queue, or of its archive.
    QueueMessages,
    /// `queue-send` : a message sent.
    QueueSend,
    /// `queue-message-delete` : a message deleted.
    QueueMessageDelete,
    /// `queue-message-archive` : a message archived.
    QueueMessageArchive,
}

/// Every route with its name.
const ROUTES: &[(&str, Route)] = &[
    ("overview", Route::Overview),
    ("secrets", Route::Secrets),
    ("mail", Route::Mail),
    ("mail-test", Route::MailTest),
    ("mail-message", Route::MailMessage),
    ("mail-clear", Route::MailClear),
    ("auth", Route::Auth),
    ("auth-user-delete", Route::AuthUserDelete),
    ("storage", Route::Storage),
    ("functions", Route::Functions),
    ("realtime", Route::Realtime),
    ("policies", Route::Policies),
    ("webhooks", Route::Webhooks),
    ("import-report", Route::ImportReport),
    ("unmet-clear", Route::UnmetClear),
    ("shadow", Route::Shadow),
    ("shadow-clear", Route::ShadowClear),
    ("graphql", Route::Graphql),
    ("graphql-on", Route::GraphqlOn),
    ("graphql-run", Route::GraphqlRun),
    ("queues", Route::Queues),
    ("queues-on", Route::QueuesOn),
    ("queues-expose", Route::QueuesExpose),
    ("queue-create", Route::QueueCreate),
    ("queue-drop", Route::QueueDrop),
    ("queue-purge", Route::QueuePurge),
    ("queue-messages", Route::QueueMessages),
    ("queue-send", Route::QueueSend),
    ("queue-message-delete", Route::QueueMessageDelete),
    ("queue-message-archive", Route::QueueMessageArchive),
];

impl Route {
    /// The route of a request : `POST /api/sites/supabase/:apiPath/<name>`, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/supabase/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let route = ROUTES.iter().find(|(known, _)| *known == name)?.1;
        Some((route, api_path.to_owned()))
    }

    /// The name of the route.
    #[must_use]
    pub fn name(self) -> &'static str {
        ROUTES.iter().find(|(_, route)| *route == self).map_or("", |(name, _)| name)
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Overview => "POST /api/sites/supabase/:apiPath/overview",
            Self::Secrets => "POST /api/sites/supabase/:apiPath/secrets",
            Self::Mail => "POST /api/sites/supabase/:apiPath/mail",
            Self::MailTest => "POST /api/sites/supabase/:apiPath/mail-test",
            Self::MailMessage => "POST /api/sites/supabase/:apiPath/mail-message",
            Self::MailClear => "POST /api/sites/supabase/:apiPath/mail-clear",
            Self::Auth => "POST /api/sites/supabase/:apiPath/auth",
            Self::AuthUserDelete => "POST /api/sites/supabase/:apiPath/auth-user-delete",
            Self::Storage => "POST /api/sites/supabase/:apiPath/storage",
            Self::Functions => "POST /api/sites/supabase/:apiPath/functions",
            Self::Realtime => "POST /api/sites/supabase/:apiPath/realtime",
            Self::Policies => "POST /api/sites/supabase/:apiPath/policies",
            Self::Webhooks => "POST /api/sites/supabase/:apiPath/webhooks",
            Self::ImportReport => "POST /api/sites/supabase/:apiPath/import-report",
            Self::Shadow => "POST /api/sites/supabase/:apiPath/shadow",
            Self::ShadowClear => "POST /api/sites/supabase/:apiPath/shadow-clear",
            Self::UnmetClear => "POST /api/sites/supabase/:apiPath/unmet-clear",
            Self::Graphql => "POST /api/sites/supabase/:apiPath/graphql",
            Self::GraphqlOn => "POST /api/sites/supabase/:apiPath/graphql-on",
            Self::GraphqlRun => "POST /api/sites/supabase/:apiPath/graphql-run",
            Self::Queues => "POST /api/sites/supabase/:apiPath/queues",
            Self::QueuesOn => "POST /api/sites/supabase/:apiPath/queues-on",
            Self::QueuesExpose => "POST /api/sites/supabase/:apiPath/queues-expose",
            Self::QueueCreate => "POST /api/sites/supabase/:apiPath/queue-create",
            Self::QueueDrop => "POST /api/sites/supabase/:apiPath/queue-drop",
            Self::QueuePurge => "POST /api/sites/supabase/:apiPath/queue-purge",
            Self::QueueMessages => "POST /api/sites/supabase/:apiPath/queue-messages",
            Self::QueueSend => "POST /api/sites/supabase/:apiPath/queue-send",
            Self::QueueMessageDelete => "POST /api/sites/supabase/:apiPath/queue-message-delete",
            Self::QueueMessageArchive => "POST /api/sites/supabase/:apiPath/queue-message-archive",
        }
    }
}

/// What an account which is not a project's is told.
pub const NOT_A_PROJECT: &str =
    "This account has no Supabase section : it is shown for the account of a project moved from Supabase.";

/// The project of an account, when the account of the path is the account of the project this server runs.
///
/// # Errors
///
/// When the account is not found, or is not the project's.
pub async fn project_of_path(app: &App, api_path: &str) -> Result<(Arc<Document>, Arc<Context>), Thrown> {
    let user = app
        .account_of_path(api_path)
        .await?
        .ok_or_else(|| Thrown::not_found(format!("Invalid user path '{api_path}' provided.")))?;
    let id = user.get_object_id("_id").map_err(|_| Thrown::bad_request("The account has no id."))?;
    let context = crate::env_secrets::project_of(app, &id).ok_or_else(|| Thrown::bad_request(NOT_A_PROJECT))?;
    Ok((user, context))
}

/// Answers a route of the section.
///
/// # Errors
///
/// When the account is not the project's, or what the route asks for can not be done.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    route: Route,
    api_path: &str,
    _person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let (_user, context) = project_of_path(app, api_path).await?;
    let body = request.body.as_document().cloned().unwrap_or_default();
    let answer = |value: Value| crate::sites::owner::answer(value);
    match route {
        Route::Overview => Ok(answer(overview(app, &context))),
        Route::Secrets => {
            let items: Vec<Value> = context.secrets().iter().map(crate::env_secrets::EnvSecret::shown).collect();
            Ok(answer(json!({
                "patterns": context.project.secrets_env,
                "items": items,
                "files": [
                    super::functions::source::SUPABASE_ENV,
                    super::functions::source::FUNCTIONS_ENV,
                    ".env.secrets",
                ],
            })))
        }
        Route::Mail => Ok(answer(mail::state(&context))),
        Route::MailTest => Ok(answer(mail::test(&context, &body).await?)),
        Route::MailMessage => Ok(answer(mail::message(&context, &body)?)),
        Route::MailClear => Ok(answer(mail::clear(&context, &body))),
        Route::Auth => Ok(answer(sections::auth_page(&context, &body).await?)),
        Route::AuthUserDelete => Ok(answer(sections::delete_user(&context, &body).await?)),
        Route::Storage => Ok(answer(sections::storage_page(app, &context).await?)),
        Route::Functions => Ok(answer(sections::functions_page(app, &context).await)),
        Route::Realtime => Ok(answer(sections::realtime_page(app, &context).await?)),
        Route::Policies => Ok(answer(sections::policies_page(&context).await?)),
        Route::Webhooks => Ok(answer(sections::webhooks_page(&context))),
        Route::ImportReport => Ok(answer(sections::import_report(&context))),
        Route::Shadow => Ok(answer(sections::shadow_page(app, &context))),
        Route::UnmetClear => {
            context.unmet.forget();
            Ok(answer(sections::import_report(&context)))
        }
        Route::ShadowClear => {
            super::shadow::clear(&context)
                .map_err(|error| Thrown::error(500, format!("The differences could not be forgotten : {error}")))?;
            Ok(answer(sections::shadow_page(app, &context)))
        }
        Route::Graphql => Ok(answer(graphql::page(app, &context).await?)),
        Route::GraphqlOn => Ok(answer(graphql::turn_on(app, &context).await?)),
        Route::GraphqlRun => Ok(answer(graphql::run(&context, &body).await?)),
        Route::Queues => Ok(answer(queues::page(&context).await?)),
        Route::QueuesOn
        | Route::QueuesExpose
        | Route::QueueCreate
        | Route::QueueDrop
        | Route::QueuePurge
        | Route::QueueMessages
        | Route::QueueSend
        | Route::QueueMessageDelete
        | Route::QueueMessageArchive => Ok(answer(queues::act(&context, route.name(), &body).await?)),
    }
}

/// A secret key as the panel shows it : its start and its end.
#[must_use]
pub fn masked(key: &str) -> String {
    let letters: Vec<char> = key.chars().collect();
    if letters.len() <= 12 {
        return "•".repeat(letters.len().max(8));
    }
    let start: String = letters[..8].iter().collect();
    let end: String = letters[letters.len() - 4..].iter().collect();
    format!("{start}…{end}")
}

/// The connection string of a database without its password.
#[must_use]
pub fn without_password(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_owned() };
    let Some((credentials, host)) = rest.rsplit_once('@') else { return url.to_owned() };
    match credentials.split_once(':') {
        Some((user, _)) => format!("{scheme}://{user}:••••@{host}"),
        None => url.to_owned(),
    }
}

/// The page Overview.
fn overview(app: &App, context: &Context) -> Value {
    let project = &context.project;
    let api = format!("http://127.0.0.1:{}", app.settings.am.port);
    let keys = &context.keys;
    json!({
        "name": project.name,
        "folder": context.folder.display().to_string(),
        "adminPath": project.admin_path,
        "fromSupabase": project.from_supabase,
        "urls": {
            "api": api,
            "rest": format!("{api}/rest/v1"),
            "auth": format!("{api}/auth/v1"),
            "storage": format!("{api}/storage/v1"),
            "realtime": format!("{}/realtime/v1", api.replacen("http", "ws", 1)),
            "functions": format!("{api}/functions/v1"),
            "mail": format!("http://127.0.0.1:{}", project.mail_port),
        },
        "ports": { "api": app.settings.am.port, "panel": project.panel_port, "mail": project.mail_port },
        "keys": {
            "anon": keys.anon_key,
            "publishable": keys.publishable,
            "serviceRole": masked(&keys.service_role_key),
            "secret": keys.secret.iter().map(|key| masked(key)).collect::<Vec<_>>(),
        },
        "database": without_password(&context.db_url),
        "schemas": context.schemas().as_ref(),
        "policies": match project.policies {
            PolicyMode::Native => "native",
            PolicyMode::Hooks => "hooks",
            PolicyMode::Both => "both",
        },
        "webhooks": match project.webhooks {
            WebhookMode::Events => "events",
            WebhookMode::Database => "database",
        },
        "changes": match project.changes {
            Changes::LogicalReplication => "logical-replication",
            Changes::ApiOnly => "api-only",
        },
        // What was read from `src/` into the account, and the changes since.
        "files": context.files.report().shown(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_are_found_by_their_paths() {
        assert_eq!(
            Route::of_path("POST", "/api/sites/supabase/admin/overview"),
            Some((Route::Overview, "admin".to_owned()))
        );
        assert_eq!(
            Route::of_path("POST", "/api/sites/supabase/team/secrets"),
            Some((Route::Secrets, "team".to_owned()))
        );
        assert_eq!(Route::of_path("GET", "/api/sites/supabase/admin/overview"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/supabase//overview"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/supabase/admin/nothing"), None);
        for (name, route) in ROUTES.iter().copied() {
            assert_eq!(route.name(), name);
            assert!(route.id().ends_with(name), "{}", route.id());
        }
    }

    #[test]
    fn keys_and_passwords_are_masked() {
        assert_eq!(masked("sb_secret_N7UND0UgjKTVK-Uodkm0Hg_xSvEMPvz"), "sb_secre…MPvz");
        assert_eq!(masked("short"), "••••••••");
        assert_eq!(
            without_password("postgresql://postgres:secret@127.0.0.1:54322/postgres"),
            "postgresql://postgres:••••@127.0.0.1:54322/postgres"
        );
        assert_eq!(without_password("postgresql://127.0.0.1/postgres"), "postgresql://127.0.0.1/postgres");
        assert_eq!(without_password("not a url"), "not a url");
    }
}
