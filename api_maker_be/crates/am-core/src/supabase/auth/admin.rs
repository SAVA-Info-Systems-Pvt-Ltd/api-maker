//! The admin API of Auth (the secret key, or a token of the service role) : `/admin/users`, `/admin/users/{id}`,
//! `/admin/users/{id}/factors`, `/admin/generate_link`, `/admin/audit`, and `/invite`.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::audit::{self, Actor, Entry, whom};
use super::hooks;
use super::mail::{self, Kind as MailKind};
use super::users::{self, NewUser, field, present};
use super::{
    AuthError, Result, Settings, go_duration, no_method, nowhere, ok, params, passwords, redirect_of, with_headers,
};
use crate::supabase::keys::Caller;
use crate::supabase::{Asked, Context, Reply};

/// The longest page of users.
const MOST_PER_PAGE: u64 = 1000;

/// A text of a body which says something.
fn given<'a>(body: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    body.get(name).and_then(Value::as_str).filter(|value| !value.is_empty())
}

fn flag(body: &Map<String, Value>, name: &str) -> bool {
    body.get(name).and_then(Value::as_bool).unwrap_or(false)
}

/// A metadata object of a body.
fn object(body: &Map<String, Value>, name: &str) -> Map<String, Value> {
    body.get(name).and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Seconds of a ban : `none` lifts it, else a duration of Go (`24h`, `10m30s`, `876000h`).
fn ban_seconds(text: &str) -> Result<f64> {
    if text == "none" {
        return Ok(0.0);
    }
    go_duration(text).map_err(|why| AuthError::validation(format!("invalid format for ban duration: {why}")))
}

/// `/admin/…`.
#[am_boxed::boxed]
pub(super) async fn route(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    rest: &str,
    query: &BTreeMap<String, String>,
) -> Result<Reply> {
    let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
    match (asked.method.as_str(), parts.as_slice()) {
        ("GET", ["audit"]) => audit(context, query).await,
        ("GET", ["users"]) => list(context, asked, query).await,
        ("POST", ["users"]) => create(context, settings, asked, caller).await,
        ("GET", ["users", id]) => Ok(ok(&present(&user_of(context, id).await?, false))),
        ("PUT", ["users", id]) => update(context, settings, asked, caller, id).await,
        ("DELETE", ["users", id]) => delete(context, settings, asked, caller, id).await,
        ("GET", ["users", id, "factors"]) => {
            let user = user_of(context, id).await?;
            Ok(ok(&present(&user, false).get("factors").cloned().unwrap_or_else(|| json!([]))))
        }
        ("DELETE" | "PUT", ["users", id, "factors", factor]) => {
            factor_of_user(context, settings, asked, caller, id, factor).await
        }
        ("POST", ["generate_link"]) => generate_link(context, settings, asked, caller, query).await,
        (
            _,
            ["audit" | "users" | "generate_link"] | ["users", _] | ["users", _, "factors"] | ["users", _, "factors", _],
        ) => Ok(no_method()),
        _ => Ok(nowhere(&asked.path)),
    }
}

fn not_found() -> AuthError {
    AuthError::new(404, "user_not_found", "User not found")
}

/// The user of an id in a path.
///
/// # Errors
///
/// An id which is none, a user who is not there.
pub(super) async fn user_of(context: &Context, id: &str) -> Result<Value> {
    if params::id(id).is_err() {
        return Err(AuthError::new(404, "validation_failed", "user_id must be an UUID"));
    }
    users::raw_user(context, id).await?.ok_or_else(not_found)
}

/// `PUT` and `DELETE /admin/users/{id}/factors/{factor}` : a factor gets another name or number, or goes. The answer is the
/// factor.
async fn factor_of_user(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    id: &str,
    factor: &str,
) -> Result<Reply> {
    let user = user_of(context, id).await?;
    let found = super::mfa::factor_of(context, id, factor).await?;
    let shown = |user: &Value| {
        let factors = present(user, false).get("factors").and_then(Value::as_array).cloned().unwrap_or_default();
        factors.into_iter().find(|had| had["id"] == found["id"]).unwrap_or(Value::Null)
    };
    if asked.method == "DELETE" {
        let codes = super::mfa::remove(context, id, &found).await?;
        // (Supabase notes the user as the one who did it.)
        let about = json!({ "factor_id": found["id"], "user_id": user["id"] });
        let noted = Entry::of(&Actor::user(&user), audit::FACTOR_DELETED, about).from(asked);
        let noted: Vec<Entry> = [noted].into_iter().chain(super::mfa::codes_gone(&user, asked, codes)).collect();
        audit::note(context, settings, &noted).await;
        return Ok(ok(&shown(&user)));
    }
    let body = params::of(asked, &params::ADMIN_FACTOR)?;
    let phone =
        given(&body, "phone").filter(|_| found["factor_type"] == "phone").map(users::valid_phone).transpose()?;
    context
        .sql(
            "UPDATE auth.mfa_factors SET friendly_name = coalesce($2::text, friendly_name), phone = coalesce($3::text, phone), \
             updated_at = now() WHERE id = $1::uuid",
            &[Some(factor.to_owned()), given(&body, "friendly_name").map(str::to_owned), phone],
        )
        .await
        .map_err(|error| AuthError::database("Database error updating factor", &error))?;
    let about = json!({ "factor_id": found["id"], "factor_type": found["factor_type"], "user_id": user["id"] });
    audit::note(context, settings, &[Entry::of(&Actor::server(caller), audit::FACTOR_UPDATED, about)]).await;
    Ok(ok(&shown(&user_of(context, id).await?)))
}

/// `page` and `per_page` of a query.
fn page_of(query: &BTreeMap<String, String>) -> Result<(u64, u64)> {
    let number = |name: &str, default: u64| {
        let Some(text) = query.get(name).filter(|text| !text.is_empty()) else { return Ok(default) };
        if text.bytes().all(|byte| byte.is_ascii_digit())
            && let Ok(number) = text.parse::<u64>()
        {
            return Ok(number);
        }
        let quoted = crate::supabase::tokens::go_quote(text);
        let why = if text.bytes().all(|byte| byte.is_ascii_digit()) { "value out of range" } else { "invalid syntax" };
        let said = format!("Bad Pagination Parameters: strconv.ParseUint: parsing {quoted}: {why}");
        Err(AuthError::validation(said))
    };
    let (page, per_page) = (number("page", 1)?.max(1), number("per_page", 50)?);
    Ok((page, if per_page == 0 { 50 } else { per_page.min(MOST_PER_PAGE) }))
}

/// The `Link` and the `X-Total-Count` of a page, as GoTrue writes them : the address which was asked, with another page.
fn with_pages(
    reply: Reply,
    path: &str,
    query: &BTreeMap<String, String>,
    page: u64,
    per_page: u64,
    total: u64,
) -> Reply {
    let last = total.div_ceil(per_page);
    let of = |page: u64| {
        let mut query = query.clone();
        query.insert("page".to_owned(), page.to_string());
        format!("<{path}?{}>", super::external::go_encode(&query))
    };
    let next = if last > page { format!("{}; rel=\"next\", ", of(page + 1)) } else { String::new() };
    let link = format!("{next}{}; rel=\"last\"", of(last));
    with_headers(reply, &[("link", link), ("x-total-count", total.to_string())])
}

/// The order of the users a query asks for : `created_at desc`, whose fields come one after the other.
fn order_of(asked: &Asked) -> Result<String> {
    let mut order = Vec::new();
    for (_, sort) in am_supabase::rest::parse::pairs(&asked.query).into_iter().filter(|(name, _)| name == "sort") {
        let (field, direction) = sort.split_once(' ').unwrap_or((&sort, "DESC"));
        let bad = |why: String| AuthError::validation(format!("Bad Sort Parameters: {why}"));
        if field != "created_at" {
            return Err(bad(format!("bad field for sort '{field}'")));
        }
        match direction.to_uppercase().as_str() {
            "ASC" => order.push("ASC"),
            "DESC" => order.push("DESC"),
            _ => {
                let why = format!("bad direction for sort '{direction}', only 'asc' and 'desc' allowed");
                return Err(bad(why));
            }
        }
    }
    Ok(order.first().copied().unwrap_or("DESC").to_owned())
}

/// `GET /admin/users?page=&per_page=&sort=&filter=` : the users, the newest first.
async fn list(context: &Context, asked: &Asked, query: &BTreeMap<String, String>) -> Result<Reply> {
    let order = order_of(asked)?;
    let (page, per_page) = page_of(query)?;
    let filter = query.get("filter").filter(|filter| !filter.is_empty()).map(|filter| format!("%{filter}%"));
    let condition = "($3::text IS NULL OR u.email LIKE $3 OR u.raw_user_meta_data->>'full_name' ILIKE $3)";
    let sql = format!(
        "SELECT json_build_object('total', (SELECT count(*) FROM auth.users u WHERE {condition}), \
         'users', coalesce((SELECT json_agg(x.user ORDER BY x.created {order}, x.id) FROM (SELECT {} AS user, u.created_at AS created, \
         u.id AS id FROM auth.users u WHERE {condition} ORDER BY u.created_at {order}, u.id LIMIT $1::bigint OFFSET $2::bigint) x), \
         '[]'))::text",
        users::user_json_sql()
    );
    let found = context
        .sql_json(&sql, &[Some(per_page.to_string()), Some(((page - 1) * per_page).to_string()), filter])
        .await
        .map_err(|error| AuthError::database("Database error finding users", &error))?
        .unwrap_or_else(|| json!({ "total": 0, "users": [] }));
    let shown: Vec<Value> = found["users"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|user| {
            let mut shown = present(user, false);
            // GoTrue lists users without their identities.
            if let Value::Object(map) = &mut shown {
                map.insert("identities".to_owned(), Value::Null);
                map.shift_remove("factors");
            }
            shown
        })
        .collect();
    let reply = ok(&json!({ "users": shown, "aud": "authenticated" }));
    Ok(with_pages(reply, "/admin/users", query, page, per_page, found["total"].as_u64().unwrap_or(0)))
}

/// `GET /admin/audit?page=&per_page=&query=<scope>:<text>` : what `auth.audit_log_entries` holds, the newest first.
async fn audit(context: &Context, query: &BTreeMap<String, String>) -> Result<Reply> {
    let (page, per_page) = page_of(query)?;
    let mut columns: &[&str] = &[];
    let mut wanted = None;
    if let Some(asked) = query.get("query").filter(|asked| !asked.is_empty()) {
        let unknown = || AuthError::validation(format!("Invalid query scope: {asked}"));
        let (scope, text) = asked.split_once(':').ok_or_else(unknown)?;
        columns = match scope {
            "author" => &["actor_username", "actor_name"],
            "action" => &["action"],
            "type" => &["log_type"],
            _ => return Err(unknown()),
        };
        wanted = (!text.is_empty()).then(|| format!("%{text}%"));
    }
    let named: Vec<String> = columns.iter().map(|column| format!("e.payload->>'{column}' ILIKE $3::text")).collect();
    let named = if named.is_empty() { "true".to_owned() } else { named.join(" OR ") };
    let condition = format!("($3::text IS NULL OR {named})");
    let sql = format!(
        "SELECT json_build_object('total', (SELECT count(*) FROM auth.audit_log_entries e WHERE {condition}), \
         'entries', coalesce((SELECT json_agg(json_build_object('id', x.id, 'payload', x.payload, 'created_at', {}, \
         'ip_address', x.ip_address) ORDER BY x.created_at DESC) FROM (SELECT * FROM auth.audit_log_entries e WHERE {condition} \
         ORDER BY e.created_at DESC LIMIT $1::bigint OFFSET $2::bigint) x), '[]'))::text",
        users::ts("x.created_at")
    );
    let mut found = context
        .sql_json(&sql, &[Some(per_page.to_string()), Some(((page - 1) * per_page).to_string()), wanted])
        .await
        .map_err(|error| AuthError::database("Error searching for audit logs", &error))?
        .unwrap_or_default();
    let total = found["total"].as_u64().unwrap_or(0);
    let mut entries = found["entries"].take();
    users::go_times(&mut entries);
    Ok(with_pages(ok(&entries), "/admin/audit", query, page, per_page, total))
}

/// The email, the phone and the ban of a user in a body, each read before anything is written.
type Contact = (Option<String>, Option<String>, Option<f64>);

fn contact_of(body: &Map<String, Value>) -> Result<Contact> {
    Ok((
        given(body, "email").map(users::valid_email).transpose()?,
        given(body, "phone").map(users::valid_phone).transpose()?,
        given(body, "ban_duration").map(ban_seconds).transpose()?,
    ))
}

/// A password nobody knows.
fn unknown_password() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

/// Bans a user for so many seconds, or lifts a ban.
async fn ban(context: &Context, id: &str, seconds: f64) -> Result<()> {
    let sql = "UPDATE auth.users SET banned_until = CASE WHEN $2::float8 = 0 THEN NULL ELSE now() + make_interval(secs => $2::float8) \
               END, updated_at = now() WHERE id = $1::uuid";
    context
        .sql(sql, &[Some(id.to_owned()), Some(seconds.to_string())])
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Error updating user", &error))
}

/// `POST /admin/users`.
async fn create(context: &Context, settings: &Settings, asked: &Asked, caller: &Caller) -> Result<Reply> {
    let body = params::of(asked, &params::ADMIN_USER)?;
    if given(&body, "email").is_none() && given(&body, "phone").is_none() {
        return Err(AuthError::validation("Cannot create a user without either an email or phone"));
    }
    let email = given(&body, "email").map(users::valid_email).transpose()?;
    if let Some(email) = &email
        && users::raw_user_by_email(context, email).await?.is_some()
    {
        return Err(email_exists());
    }
    let phone = given(&body, "phone").map(users::valid_phone).transpose()?;
    if let Some(phone) = &phone
        && users::raw_user_by_phone(context, phone).await?.is_some()
    {
        return Err(AuthError::new(422, "phone_exists", "Phone number already registered by another user"));
    }
    let hashed = given(&body, "password_hash").map(str::to_owned);
    if hashed.is_some() && body.contains_key("password") {
        return Err(AuthError::validation("Only a password or a password hash should be provided"));
    }
    let password = given(&body, "password").map(str::to_owned);
    if let Some(password) = &password {
        users::check_password(settings, password)?;
    }
    if hashed.as_deref().is_some_and(|hashed| !passwords::is_hash(hashed)) {
        return Err(AuthError::unexpected("Error creating user"));
    }
    let password = if hashed.is_some() { None } else { Some(password.unwrap_or_else(unknown_password)) };
    let id = match given(&body, "id") {
        Some(id) => {
            let id = params::id(id).map_err(|_| AuthError::validation("ID must conform to the uuid v4 format"))?;
            if id.is_nil() {
                return Err(AuthError::validation("ID cannot be a nil uuid"));
            }
            id.to_string()
        }
        None => uuid::Uuid::new_v4().to_string(),
    };
    let banned = given(&body, "ban_duration").map(ban_seconds).transpose()?;
    let provider = if email.is_some() { "email" } else { "phone" };
    let providers: Vec<&str> =
        [email.as_ref().map(|_| "email"), phone.as_ref().map(|_| "phone")].into_iter().flatten().collect();
    let identity = |provider: &str, address: &str| {
        let mut data = json!({ "email_verified": false, "phone_verified": false, "sub": id });
        data[provider] = json!(address);
        data.as_object().cloned().unwrap_or_default()
    };
    let mut app_metadata = Map::new();
    app_metadata.insert("provider".to_owned(), json!(provider));
    app_metadata.insert("providers".to_owned(), json!(providers));
    for (key, value) in object(&body, "app_metadata") {
        if value.is_null() {
            app_metadata.remove(&key);
        } else {
            app_metadata.insert(key, value);
        }
    }
    let mut user_metadata = object(&body, "user_metadata");
    let confirmed = (flag(&body, "email_confirm"), flag(&body, "phone_confirm"));
    if confirmed.0 {
        user_metadata.insert("email_verified".to_owned(), Value::Bool(true));
    }
    let new = NewUser {
        id: Some(id.clone()),
        email: email.clone(),
        phone: phone.clone(),
        password,
        hashed,
        app_metadata,
        user_metadata,
        provider: Some(provider.to_owned()),
        identity_data: identity(provider, email.as_deref().or(phone.as_deref()).unwrap_or_default()),
        role: given(&body, "role").unwrap_or("authenticated").to_owned(),
        ..NewUser::default()
    };
    users::insert(context, &new, "Database error creating new user").await?;
    // Somebody with an email and a phone signs in with both : an identity of each.
    if let (Some(_), Some(phone)) = (&email, &phone) {
        super::external::add_identity(context, &id, "phone", &id, &identity("phone", phone)).await?;
    }
    if confirmed != (false, false) {
        context
            .sql(
                "UPDATE auth.users SET email_confirmed_at = CASE WHEN $2::boolean THEN now() ELSE email_confirmed_at END, \
                 phone_confirmed_at = CASE WHEN $3::boolean THEN now() ELSE phone_confirmed_at END WHERE id = $1::uuid",
                &[Some(id.clone()), Some(confirmed.0.to_string()), Some(confirmed.1.to_string())],
            )
            .await
            .map_err(|error| AuthError::database("Database error creating new user", &error))?;
    }
    if let Some(seconds) = banned {
        ban(context, &id, seconds).await?;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    let mut about = Map::new();
    about.insert("provider".to_owned(), json!(provider));
    about.extend(whom(&user).as_object().cloned().unwrap_or_default());
    let noted = Entry::of(&Actor::server(caller), audit::SIGNED_UP, Value::Object(about));
    audit::note(context, settings, &[noted]).await;
    Ok(ok(&present(&user, true)))
}

/// The identity of an email or a phone the server gives a user : the one they have is changed, else one is made. Every code and
/// link which waits for them goes : it was sent to the address they had.
async fn give_address(context: &Context, id: &str, provider: &str, address: &str, confirmed: bool) -> Result<()> {
    let verified = format!("{provider}_verified");
    let changed = json!({ provider: address, &verified: confirmed });
    let mut whole = json!({ "sub": id, "email_verified": false, "phone_verified": false });
    whole[provider] = json!(address);
    whole[&verified] = json!(confirmed);
    let sql = format!(
        "WITH there AS (UPDATE auth.identities SET identity_data = identity_data || $3::jsonb, updated_at = now() \
           WHERE user_id = $1::uuid AND provider = $2::text RETURNING id), \
         made AS (INSERT INTO auth.identities (id, provider_id, user_id, identity_data, provider, last_sign_in_at, created_at, updated_at) \
           SELECT gen_random_uuid(), $1::text, $1::uuid, $4::jsonb, $2::text, now(), now(), now() \
           WHERE NOT EXISTS (SELECT 1 FROM there) RETURNING id), \
         person AS (UPDATE auth.users SET {provider} = $5::text, is_anonymous = is_anonymous AND NOT $6::boolean, \
           confirmation_token = '', confirmation_sent_at = NULL, recovery_token = '', recovery_sent_at = NULL, email_change = '', \
           email_change_token_current = '', email_change_token_new = '', email_change_sent_at = NULL, email_change_confirm_status = 0, \
           phone_change = '', phone_change_token = '', phone_change_sent_at = NULL, reauthentication_token = '', \
           reauthentication_sent_at = NULL, updated_at = now() WHERE id = $1::uuid RETURNING id) \
         DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid"
    );
    let values = [id, provider, &changed.to_string(), &whole.to_string(), address, &confirmed.to_string()]
        .map(|value| Some(value.to_owned()));
    context.sql(&sql, &values).await.map(|_| ()).map_err(|error| AuthError::database("Error updating user", &error))
}

/// `PUT /admin/users/{id}`.
async fn update(context: &Context, settings: &Settings, asked: &Asked, caller: &Caller, id: &str) -> Result<Reply> {
    let user = user_of(context, id).await?;
    let id = field(&user, "id").unwrap_or_default();
    let body = params::of(asked, &params::ADMIN_USER)?;
    let (email, phone, banned) = contact_of(&body)?;
    let password = body.get("password").and_then(Value::as_str);
    if let Some(password) = password {
        users::check_password(settings, password)?;
    }
    // (GoTrue answers `500 Error updating user` here : an address somebody else has is worth its own error.)
    if let Some(email) = email.as_ref().filter(|email| field(&user, "email") != Some(email.as_str()))
        && users::raw_user_by_email(context, email).await?.is_some()
    {
        return Err(email_exists());
    }
    if let Some(phone) = phone.as_ref().filter(|phone| field(&user, "phone") != Some(phone.as_str()))
        && users::raw_user_by_phone(context, phone).await?.is_some()
    {
        return Err(AuthError::new(422, "phone_exists", "Phone number already registered by another user"));
    }
    let (email_confirm, phone_confirm) = (flag(&body, "email_confirm"), flag(&body, "phone_confirm"));
    let role = given(&body, "role").map(str::to_owned);
    if role.is_some() || email_confirm || phone_confirm {
        context
            .sql(
                "WITH done AS (UPDATE auth.users SET role = coalesce($2::text, role), \
                   email_confirmed_at = CASE WHEN $3::boolean THEN now() ELSE email_confirmed_at END, \
                   phone_confirmed_at = CASE WHEN $4::boolean THEN now() ELSE phone_confirmed_at END, \
                   raw_user_meta_data = CASE WHEN $3::boolean THEN coalesce(raw_user_meta_data, '{}'::jsonb) \
                     || '{\"email_verified\": true}'::jsonb ELSE raw_user_meta_data END, \
                   confirmation_token = CASE WHEN $3::boolean OR $4::boolean THEN '' ELSE confirmation_token END, \
                   updated_at = now() WHERE id = $1::uuid RETURNING id) \
                 DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid AND ($3::boolean OR $4::boolean)",
                &[Some(id.to_owned()), role, Some(email_confirm.to_string()), Some(phone_confirm.to_string())],
            )
            .await
            .map_err(|error| AuthError::database("Error updating user", &error))?;
    }
    if let Some(password) = password {
        users::set_password(context, id, password, None).await?;
    }
    for (provider, address, confirmed) in [("email", &email, email_confirm), ("phone", &phone, phone_confirm)] {
        if let Some(address) = address {
            give_address(context, id, provider, address, confirmed).await?;
        }
    }
    for (name, column) in [("app_metadata", "raw_app_meta_data"), ("user_metadata", "raw_user_meta_data")] {
        if let Some(data) = body.get(name) {
            users::merge_metadata(context, id, column, data).await?;
        }
    }
    if let Some(seconds) = banned {
        ban(context, id, seconds).await?;
    }
    let mut updated = users::raw_user(context, id).await?.ok_or_else(not_found)?;
    let noted = Entry::of(&Actor::server(caller), audit::MODIFIED, whom(&updated));
    audit::note(context, settings, &[noted]).await;
    // The identities are answered as they were before, and the new ones, as GoTrue does.
    let before = user["identities"].as_array().cloned().unwrap_or_default();
    if let Some(identities) = updated["identities"].as_array_mut() {
        for identity in identities {
            if let Some(old) = before.iter().find(|old| old["identity_id"] == identity["identity_id"]) {
                identity.clone_from(old);
            }
        }
    }
    Ok(ok(&users::present_changed(&updated, &user)))
}

/// What stays of an address of somebody who was deleted and has to stay in the database : nothing which names them.
fn unreadable(id: &str, value: &str) -> String {
    use base64::Engine as _;
    use sha2::Digest as _;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(format!("{id}{value}").as_bytes()))
}

/// `DELETE /admin/users/{id}` : the user goes (its identities, sessions and factors with it), or stays as a row which names
/// nobody any more (`should_soft_delete`).
async fn delete(context: &Context, settings: &Settings, asked: &Asked, caller: &Caller, id: &str) -> Result<Reply> {
    let user = user_of(context, id).await?;
    let id = field(&user, "id").unwrap_or_default();
    let body = params::of_any(asked, &params::ADMIN_DELETE)?;
    let failed = |error: crate::supabase::SqlError| AuthError::database("Database error deleting user", &error);
    let noted = [Entry::of(&Actor::server(caller), audit::DELETED, whom(&user))];
    if !flag(&body, "should_soft_delete") {
        context.sql("DELETE FROM auth.users WHERE id = $1::uuid", &[Some(id.to_owned())]).await.map_err(failed)?;
        audit::note(context, settings, &noted).await;
        return Ok(ok(&json!({})));
    }
    if field(&user, "deleted_at").is_some() {
        audit::note(context, settings, &noted).await;
        return Ok(ok(&json!({})));
    }
    let hidden = |name: &str| unreadable(id, field(&user, name).unwrap_or_default());
    let phone = |name: &str| hidden(name).chars().take(15).collect::<String>();
    let identities: Vec<Value> = user["identities"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|identity| {
            let provider = identity["provider"].as_str().unwrap_or_default();
            let subject = identity["id"].as_str().unwrap_or_default();
            json!({ "id": identity["identity_id"], "provider_id": unreadable(id, &format!("{provider}:{subject}")) })
        })
        .collect();
    let sql = "WITH person AS (UPDATE auth.users SET email = $2::text, phone = $3::text, email_change = $4::text, phone_change = $5::text, \
                 encrypted_password = NULL, confirmation_token = '', recovery_token = '', email_change_token_current = '', \
                 email_change_token_new = '', phone_change_token = '', deleted_at = now(), raw_user_meta_data = '{}'::jsonb, \
                 raw_app_meta_data = '{}'::jsonb, updated_at = now() WHERE id = $1::uuid RETURNING id), \
               identities AS (UPDATE auth.identities i SET identity_data = '{}'::jsonb, provider_id = hidden.provider_id, updated_at = now() \
                 FROM jsonb_to_recordset($6::jsonb) AS hidden(id uuid, provider_id text) WHERE i.id = hidden.id AND i.user_id = $1::uuid \
                 RETURNING i.id), \
               tokens AS (DELETE FROM auth.one_time_tokens WHERE user_id = $1::uuid RETURNING id), \
               factors AS (DELETE FROM auth.mfa_factors WHERE user_id = $1::uuid RETURNING id) \
               DELETE FROM auth.sessions WHERE user_id = $1::uuid";
    let values = [
        id.to_owned(),
        hidden("email"),
        phone("phone"),
        hidden("new_email"),
        phone("new_phone"),
        Value::Array(identities).to_string(),
    ];
    context.sql(sql, &values.map(Some)).await.map_err(failed)?;
    // (A database of an older Supabase has no table of passkeys.)
    let passkeys = "SELECT 1 FROM pg_catalog.pg_class WHERE oid = to_regclass('auth.webauthn_credentials')";
    if !context.sql(passkeys, &[]).await.map_err(failed)?.rows.is_empty() {
        let sql = "DELETE FROM auth.webauthn_credentials WHERE user_id = $1::uuid";
        context.sql(sql, &[Some(id.to_owned())]).await.map_err(failed)?;
    }
    audit::note(context, settings, &noted).await;
    Ok(ok(&json!({})))
}

/// `POST /invite` : an invited user, and the invite by mail.
pub(super) async fn invite(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let body = params::of(asked, &params::INVITE)?;
    let email = users::valid_email(given(&body, "email").unwrap_or_default())?;
    let redirect = redirect_of(settings, asked, query);
    let existing = users::raw_user_by_email(context, &email).await?;
    let is_new = existing.is_none();
    let id = match existing {
        Some(user) if field(&user, "email_confirmed_at").is_some() => return Err(email_exists()),
        Some(user) => field(&user, "id").unwrap_or_default().to_owned(),
        None => {
            let new = unconfirmed(&email, object(&body, "data"), None);
            users::create(context, settings, new).await?
        }
    };
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    if let Err(error) = users::send_confirmation(context, settings, &user, MailKind::Invite, &redirect, now, None).await
    {
        if is_new {
            users::forget(context, &id).await;
        }
        return Err(error);
    }
    note_invited(context, &id).await?;
    audit::note(context, settings, &[invited(caller, &user)]).await;
    if is_new {
        hooks::after_user(context, settings, &id).await?;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    Ok(ok(&present(&user, true)))
}

/// The entry of an invitation.
fn invited(caller: &Caller, user: &Value) -> Entry {
    let about = json!({ "user_email": user["email"], "user_id": user["id"] });
    Entry::of(&Actor::server(caller), audit::INVITED, about)
}

fn email_exists() -> AuthError {
    AuthError::new(422, "email_exists", "A user with this email address has already been registered")
}

/// Notes when somebody was invited : the first time counts.
async fn note_invited(context: &Context, id: &str) -> Result<()> {
    context
        .sql(
            "UPDATE auth.users SET invited_at = coalesce(invited_at, now()) WHERE id = $1::uuid",
            &[Some(id.to_owned())],
        )
        .await
        .map(|_| ())
        .map_err(|error| AuthError::database("Error updating user", &error))
}

/// Somebody an admin invites or makes a link for : an email identity, nothing confirmed ; the metadata is what the admin
/// says of them, no more.
fn unconfirmed(email: &str, data: Map<String, Value>, password: Option<&str>) -> NewUser {
    let new = users::signing_up("email", email, Map::new());
    NewUser { password: password.map(str::to_owned), user_metadata: data, given: None, ..new }
}

/// `POST /admin/generate_link` : the link (and code) of a sign-up, an invite, a magic link, a recovery or a change of
/// email, for a project which sends its mails itself : nothing is sent here. A user who is not there is made. Gives the
/// user's fields and `action_link`, `email_otp`, `hashed_token`, `verification_type`, `redirect_to`.
async fn generate_link(
    context: &Context,
    settings: &Settings,
    asked: &Asked,
    caller: &Caller,
    query: &BTreeMap<String, String>,
) -> Result<Reply> {
    let body = params::of(asked, &params::GENERATE_LINK)?;
    let email = users::valid_email(given(&body, "email").unwrap_or_default())?;
    let redirect = match given(&body, "redirect_to") {
        Some(address) if super::redirects::allowed(&settings.site_url, &settings.redirect_urls, address) => {
            address.to_owned()
        }
        _ => redirect_of(settings, asked, query),
    };
    let existing = users::raw_user_by_email(context, &email).await?;
    let is_new = existing.is_none();
    let asked_for = given(&body, "type").unwrap_or_default();
    // Somebody nobody knows yet signs up with their magic link.
    let kind = if is_new && asked_for == "magiclink" { "signup" } else { asked_for };
    if !matches!(kind, "signup" | "invite" | "magiclink" | "recovery" | "email_change_current" | "email_change_new") {
        return Err(AuthError::validation(format!("Invalid email action link type requested: {kind}")));
    }
    let confirmed = existing.as_ref().is_some_and(|user| field(user, "email_confirmed_at").is_some());
    if confirmed && matches!(kind, "signup" | "invite") {
        return Err(email_exists());
    }
    let id = match &existing {
        Some(user) => {
            let id = field(user, "id").unwrap_or_default().to_owned();
            if let Some(data) = body.get("data").filter(|_| kind == "signup") {
                users::merge_metadata(context, &id, "raw_user_meta_data", data).await?;
            }
            id
        }
        None => {
            let unknown = unknown_password();
            let password = match (kind, asked_for) {
                ("invite", _) => None,
                ("signup", "magiclink") => Some(unknown.as_str()),
                ("signup", _) => {
                    let password = given(&body, "password")
                        .ok_or_else(|| AuthError::validation("Signup requires a valid password"))?;
                    users::check_password(settings, password)?;
                    Some(password)
                }
                _ => return Err(AuthError::new(404, "user_not_found", "User with this email not found")),
            };
            users::create(context, settings, unconfirmed(&email, object(&body, "data"), password)).await?
        }
    };
    let (code, hash) = match kind {
        "magiclink" | "recovery" => users::make_recovery(context, settings, &id, &email).await?,
        "signup" => users::make_confirmation(context, settings, &id, &email).await?,
        "invite" => {
            let made = users::make_confirmation(context, settings, &id, &email).await?;
            note_invited(context, &id).await?;
            made
        }
        _ => {
            let new = given(&body, "new_email").unwrap_or_default();
            let user = existing.as_ref().unwrap_or(&Value::Null);
            users::make_email_change(context, settings, user, new, kind == "email_change_new").await?
        }
    };
    if is_new {
        hooks::after_user(context, settings, &id).await?;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    let noted = match kind {
        "magiclink" | "recovery" => Some(Entry::of(&Actor::user(&user), audit::RECOVERY_REQUESTED, Value::Null)),
        "invite" => Some(invited(caller, &user)),
        _ => None,
    };
    audit::note(context, settings, noted.as_slice()).await;
    let mut shown = present(&user, false);
    let link_kind = match kind {
        "magiclink" => MailKind::MagicLink,
        "recovery" => MailKind::Recovery,
        "invite" => MailKind::Invite,
        "email_change_current" | "email_change_new" => MailKind::EmailChange,
        _ => MailKind::Confirmation,
    };
    if let Value::Object(map) = &mut shown {
        map.insert("action_link".to_owned(), json!(mail::link(settings, link_kind, &hash, &redirect)));
        map.insert("email_otp".to_owned(), json!(code));
        map.insert("hashed_token".to_owned(), json!(hash));
        map.insert("verification_type".to_owned(), json!(kind));
        map.insert("redirect_to".to_owned(), json!(redirect));
    }
    Ok(ok(&shown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bans_are_read_as_go_durations() {
        assert_eq!(ban_seconds("none"), Ok(0.0));
        assert_eq!(ban_seconds("24h"), Ok(86_400.0));
        assert_eq!(ban_seconds("1h30m"), Ok(5_400.0));
        assert_eq!(ban_seconds("90s"), Ok(90.0));
        assert_eq!(ban_seconds("-1h"), Ok(-3_600.0));
        let said = |text: &str| ban_seconds(text).expect_err("it is refused").message;
        assert_eq!(said("forever"), "invalid format for ban duration: time: invalid duration \"forever\"");
        assert_eq!(said("12"), "invalid format for ban duration: time: missing unit in duration \"12\"");
        assert_eq!(said("3d"), "invalid format for ban duration: time: unknown unit \"d\" in duration \"3d\"");
    }

    #[test]
    fn pages_are_read_as_go_numbers() {
        let query = |pairs: &[(&str, &str)]| {
            pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<BTreeMap<_, _>>()
        };
        assert_eq!(page_of(&query(&[])), Ok((1, 50)));
        assert_eq!(page_of(&query(&[("page", "3"), ("per_page", "20")])), Ok((3, 20)));
        assert_eq!(page_of(&query(&[("page", "0"), ("per_page", "0")])), Ok((1, 50)));
        assert_eq!(
            page_of(&query(&[("page", "x")])).expect_err("it is refused").message,
            "Bad Pagination Parameters: strconv.ParseUint: parsing \"x\": invalid syntax"
        );
    }

    /// As GoTrue 2.200.0 hid them.
    #[test]
    fn what_stays_of_a_deleted_user_names_nobody() {
        let id = "11111111-1111-4111-8111-111111111111";
        assert_eq!(unreadable(id, "a@b.co").len(), 43);
        assert_ne!(unreadable(id, "a@b.co"), unreadable(id, "b@b.co"));
    }
}
