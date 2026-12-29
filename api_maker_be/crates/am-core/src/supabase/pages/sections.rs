//! The pages of the Supabase section which read what the project has : Auth (how people sign in, the users), Storage
//! (the buckets, the S3 protocol), Edge Functions, Realtime, Policies, Webhooks, the import report, Shadow mode. Each
//! is read from the project's own context, its database and its files ; secrets are never shown whole.

use bson::Document;
use serde_json::{Value, json};

use crate::app::App;
use crate::error::Thrown;
use crate::supabase::{Context, auth, functions, s3, shadow};

/// The most users a page of the Auth page lists.
const MOST_USERS: i64 = 100;

fn database_error(error: impl std::fmt::Display) -> Thrown {
    Thrown::bad_request(format!("The project's database did not answer : {error}"))
}

fn api_of(app: &App) -> String {
    format!("http://127.0.0.1:{}", app.settings.am.port)
}

/// The page Auth : how people sign in, and a page of the users (`search` in their email or phone, `page` from 0).
///
/// # Errors
///
/// A database which does not answer.
pub async fn auth_page(context: &Context, body: &Document) -> Result<Value, Thrown> {
    let settings = auth::Settings::of(context);
    let mut providers: Vec<&String> = settings.providers.keys().collect();
    providers.sort();
    let search = body.get_str("search").map(str::trim).unwrap_or_default();
    let page = body.get_i64("page").or_else(|_| body.get_i32("page").map(i64::from)).unwrap_or(0).max(0);
    let pattern = format!("%{}%", search.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
    let users = context
        .sql_json(
            "SELECT json_build_object('total', (SELECT count(*) FROM auth.users u WHERE coalesce(u.email, '') ILIKE $1 OR coalesce(u.phone, '') ILIKE $1), \
             'users', coalesce((SELECT json_agg(row ORDER BY created DESC) FROM (SELECT json_build_object('id', u.id, 'email', coalesce(u.email, ''), \
               'phone', coalesce(u.phone, ''), 'providers', coalesce(u.raw_app_meta_data->'providers', '[]'::jsonb), \
               'createdAt', u.created_at, 'lastSignInAt', u.last_sign_in_at, \
               'confirmed', (u.email_confirmed_at IS NOT NULL OR u.phone_confirmed_at IS NOT NULL), \
               'banned', coalesce(u.banned_until > now(), false), 'anonymous', coalesce(u.is_anonymous, false), \
               'sso', coalesce(u.is_sso_user, false)) AS row, u.created_at AS created \
             FROM auth.users u WHERE coalesce(u.email, '') ILIKE $1 OR coalesce(u.phone, '') ILIKE $1 \
             ORDER BY u.created_at DESC LIMIT $2::bigint OFFSET $3::bigint) listed), '[]'::json))::text",
            &[Some(pattern), Some(MOST_USERS.to_string()), Some((page * MOST_USERS).to_string())],
        )
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!({ "total": 0, "users": [] }));
    let sso = context
        .sql_json(
            "SELECT coalesce(json_agg(json_build_object('id', p.id, 'entityId', s.entity_id, \
             'domains', (SELECT coalesce(json_agg(d.domain ORDER BY d.domain), '[]') FROM auth.sso_domains d WHERE d.sso_provider_id = p.id)) \
             ORDER BY s.entity_id), '[]')::text FROM auth.sso_providers p JOIN auth.saml_providers s ON s.sso_provider_id = p.id",
            &[],
        )
        .await
        .unwrap_or_default()
        .unwrap_or_else(|| json!([]));
    Ok(json!({
        "signIn": {
            "email": settings.email,
            "phone": settings.phone(),
            "anonymous": settings.anonymous,
            "signup": settings.signup,
            "emailConfirmations": settings.email_confirmations,
            "providers": providers,
            "manualLinking": settings.manual_linking,
            "passkeys": settings.passkeys,
            "saml": settings.saml.enabled,
            "totp": settings.totp_enroll,
            "webauthn": settings.webauthn_enroll,
            "siteUrl": settings.site_url,
            "redirectUrls": settings.redirect_urls,
            "jwtExpiry": settings.jwt_expiry,
        },
        "users": users["users"],
        "total": users["total"],
        "page": page,
        "pageSize": MOST_USERS,
        "sso": sso,
    }))
}

/// Removes a user of the project, and what is theirs in Auth (identities, sessions, factors, passkeys).
///
/// # Errors
///
/// An id which is no user's, a database which does not answer.
pub async fn delete_user(context: &Context, body: &Document) -> Result<Value, Thrown> {
    let id = body.get_str("id").map(str::trim).unwrap_or_default();
    if uuid::Uuid::parse_str(id).is_err() {
        return Err(Thrown::bad_request("Choose a user."));
    }
    let gone = context
        .sql("DELETE FROM auth.users WHERE id = $1::uuid RETURNING id", &[Some(id.to_owned())])
        .await
        .map_err(database_error)?;
    if gone.rows.is_empty() {
        return Err(Thrown::not_found("This user is not there any more."));
    }
    Ok(json!({ "deleted": id }))
}

/// The page Storage : the buckets (their files and bytes), where the files are kept (a folder, a bucket of S3 : never
/// its keys), the S3 protocol (its address and its access key id, the secret masked), image transforms, resumable
/// uploads.
///
/// # Errors
///
/// A database which does not answer.
pub async fn storage_page(app: &App, context: &Context) -> Result<Value, Thrown> {
    let buckets = context
        .sql_json(
            "SELECT coalesce(json_agg(json_build_object('id', b.id, 'name', b.name, 'public', coalesce(b.public, false), \
             'fileSizeLimit', b.file_size_limit, 'allowedMimeTypes', b.allowed_mime_types, 'createdAt', b.created_at, \
             'files', (SELECT count(*) FROM storage.objects o WHERE o.bucket_id = b.id), \
             'bytes', (SELECT coalesce(sum((o.metadata->>'size')::bigint), 0) FROM storage.objects o WHERE o.bucket_id = b.id)) \
             ORDER BY b.name), '[]')::text FROM storage.buckets b",
            &[],
        )
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!([]));
    let api = api_of(app);
    let keys = s3::keys(context);
    let project = &context.project;
    Ok(json!({
        "buckets": buckets,
        "url": format!("{api}/storage/v1"),
        "s3": {
            "url": format!("{api}/storage/v1/s3"),
            "region": s3::REGION,
            "accessKeyId": keys.access_key_id,
            "secretAccessKey": super::masked(&keys.secret_access_key),
        },
        "transforms": project.flag("storage.image_transformation.enabled").unwrap_or(false),
        "resumable": format!("{api}/storage/v1/upload/resumable"),
        "fileSizeLimit": project.text("storage.file_size_limit").unwrap_or("50MiB"),
        "backend": context.storage.describe(),
    }))
}

/// The lines of the functions the page shows.
const LINES_SHOWN: usize = 300;

/// The page Edge Functions : each function, its address, whether it needs a user's JWT, its entry, whether it runs or why
/// it does not start ; where they run (`home` : a sandbox of the account of the project, or processes of this machine) and
/// the Deno they run in ; the last lines they wrote.
pub async fn functions_page(app: &App, context: &Context) -> Value {
    let api = api_of(app);
    let listed: Vec<Value> = functions::names(context)
        .into_iter()
        .map(|name| {
            let settings = context.project.functions.get(&name);
            let entry = functions::entry_of(context, &name).map(|path| {
                path.strip_prefix(&context.folder)
                    .map_or_else(|_| path.display().to_string(), |relative| relative.display().to_string())
            });
            let (running, problem) = context.functions.state(&name);
            json!({
                "name": name,
                "url": format!("{api}/functions/v1/{name}"),
                "verifyJwt": settings.is_none_or(|settings| settings.verify_jwt),
                "entry": entry,
                "running": running,
                "problem": problem,
            })
        })
        .collect();
    let home = context.functions.homes.describe(context).await;
    let runtime = if home["in"] == "sandbox" {
        json!({ "version": home["version"], "program": null, "from": "sandbox", "missing": false })
    } else {
        match functions::deno::find(&context.folder).await {
            Ok(found) => found.describe(),
            Err(why) => json!({ "problem": why }),
        }
    };
    let mut lines = context.functions.lines(None);
    lines.drain(..lines.len().saturating_sub(LINES_SHOWN));
    json!({ "functions": listed, "folder": functions::FOLDER, "home": home, "runtime": runtime, "lines": lines })
}

/// The tables of the publication, each with the name of its WebSocket event as the engine sends it
/// (`supabase/realtime/public/tasks` : [`crate::supabase::realtime::event_name`]).
fn with_event_names(mut tables: Value) -> Value {
    for table in tables.as_array_mut().into_iter().flatten() {
        let event = crate::supabase::realtime::event_name(
            table["schema"].as_str().unwrap_or_default(),
            table["table"].as_str().unwrap_or_default(),
        );
        table["event"] = json!(event);
    }
    tables
}

/// The page Realtime : the tables whose changes are sent, the channels clients are on, whether the changes are read
/// for the webhooks even without clients.
///
/// # Errors
///
/// A database which does not answer.
pub async fn realtime_page(app: &App, context: &Context) -> Result<Value, Thrown> {
    let tables = context
        .sql_json(
            "SELECT coalesce(json_agg(json_build_object('schema', schemaname, 'table', tablename) \
             ORDER BY schemaname, tablename), '[]')::text \
             FROM pg_publication_tables WHERE pubname = 'supabase_realtime'",
            &[],
        )
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!([]));
    let tables = with_event_names(tables);
    let channels: Vec<Value> = context
        .realtime
        .topics()
        .into_iter()
        .map(|(topic, clients)| json!({ "topic": topic, "clients": clients }))
        .collect();
    Ok(json!({
        "url": format!("{}/realtime/v1", api_of(app).replacen("http", "ws", 1)),
        "tables": tables,
        "channels": channels,
        "clients": context.realtime.joined(),
        "alwaysOn": crate::supabase::webhooks::delivered_by_engine(context),
        "changes": match context.project.changes {
            am_supabase::config::Changes::LogicalReplication => "logical-replication",
            am_supabase::config::Changes::ApiOnly => "api-only",
        },
    }))
}

/// The page Policies : the row level security of each table of the project's schemas, and its policies.
///
/// # Errors
///
/// A database which does not answer.
pub async fn policies_page(context: &Context) -> Result<Value, Thrown> {
    let schemas = Some(crate::supabase::auth::external::text_array(&context.schemas()));
    let tables = context
        .sql_json(
            "SELECT coalesce(json_agg(json_build_object('schema', n.nspname, 'table', c.relname, 'rls', c.relrowsecurity, \
             'forced', c.relforcerowsecurity) ORDER BY n.nspname, c.relname), '[]')::text FROM pg_class c \
             JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relkind IN ('r', 'p') AND n.nspname = ANY($1::text[])",
            std::slice::from_ref(&schemas),
        )
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!([]));
    let policies = context
        .sql_json(
            "SELECT coalesce(json_agg(json_build_object('schema', schemaname, 'table', tablename, 'name', policyname, \
             'permissive', permissive = 'PERMISSIVE', 'roles', roles, 'command', cmd, 'using', qual, 'check', with_check) \
             ORDER BY schemaname, tablename, policyname), '[]')::text FROM pg_policies WHERE schemaname = ANY($1::text[])",
            std::slice::from_ref(&schemas),
        )
        .await
        .map_err(database_error)?
        .unwrap_or_else(|| json!([]));
    Ok(json!({
        "mode": match context.project.policies {
            am_supabase::config::PolicyMode::Native => "native",
            am_supabase::config::PolicyMode::Hooks => "hooks",
            am_supabase::config::PolicyMode::Both => "both",
        },
        "tables": tables,
        "policies": policies,
    }))
}

/// A header of a webhook as the panel shows it : its name, and its value masked (a key may be in it).
fn masked_headers(headers: &serde_json::Map<String, Value>) -> Value {
    let shown: serde_json::Map<String, Value> = headers
        .iter()
        .map(|(name, value)| {
            let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            (name.clone(), json!(super::masked(&text)))
        })
        .collect();
    Value::Object(shown)
}

/// The page Webhooks : the database webhooks of the project, where each one sends, and the last deliveries.
#[must_use]
pub fn webhooks_page(context: &Context) -> Value {
    let listed: Vec<Value> = context
        .webhooks
        .list()
        .iter()
        .map(|webhook| {
            json!({
                "name": webhook.name,
                "table": webhook.table,
                "events": webhook.events,
                "url": webhook.url,
                "method": webhook.method,
                "headers": masked_headers(&webhook.headers),
                "timeoutMs": webhook.timeout_ms,
                "event": crate::supabase::webhooks::event_name(&webhook.name),
            })
        })
        .collect();
    json!({
        "mode": match context.project.webhooks {
            am_supabase::config::WebhookMode::Events => "events",
            am_supabase::config::WebhookMode::Database => "database",
        },
        "webhooks": listed,
        "deliveries": context.webhooks.log(),
    })
}

/// The page Import report : what the move from Supabase found and did (`reports/import.json`), the settings which are not
/// followed as on Supabase as they are now, and what the app asked for and nobody knows here.
#[must_use]
pub fn import_report(context: &Context) -> Value {
    let path = context.folder.join("reports").join("import.json");
    let settings: Vec<Value> = crate::supabase::missed_settings(&context.folder)
        .into_iter()
        .map(|(file, missed)| json!({ "file": file, "settings": missed.settings, "state": missed.state, "said": missed.said }))
        .collect();
    let mut page = json!({ "settings": settings, "unmet": context.unmet.all() });
    match std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) {
        Some(report) => {
            page["found"] = json!(true);
            page["report"] = report;
        }
        None => {
            page["found"] = json!(false);
            page["command"] = json!("npx api-maker supabase import");
        }
    }
    page
}

/// The page Shadow mode : the differences the clients saw, the newest first.
#[must_use]
pub fn shadow_page(app: &App, context: &Context) -> Value {
    let (entries, total) = shadow::entries(context, 500);
    json!({ "entries": entries, "total": total, "endpoint": format!("{}{}", api_of(app), shadow::PATH) })
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
