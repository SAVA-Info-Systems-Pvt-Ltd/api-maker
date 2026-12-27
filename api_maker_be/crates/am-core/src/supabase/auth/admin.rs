//! The admin API of Auth (the secret key, or a token of the service role) : `/admin/users`, `/admin/users/{id}`,
//! `/admin/generate_link`, `/admin/users/{id}/factors`, and `/invite`.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::hooks;
use super::mail::{self, Kind as MailKind};
use super::users::{self, NewUser, field, present};
use super::{AuthError, Result, Settings, ok, redirect_of, text, with_headers};
use crate::supabase::{Context, Reply};

/// The longest page of users.
const MOST_PER_PAGE: i64 = 1000;

/// A metadata object of a body.
fn object(body: &Map<String, Value>, name: &str) -> Map<String, Value> {
    match body.get(name) {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}

/// Seconds of a ban : `none` lifts it, else a duration of Go (`24h`, `10m30s`, `876000h`).
fn ban_seconds(text: &str) -> std::result::Result<Option<i64>, AuthError> {
    if text == "none" {
        return Ok(None);
    }
    let mut total = 0_f64;
    let mut number = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character.is_ascii_digit() || character == '.' {
            number.push(character);
            continue;
        }
        let mut unit = character.to_string();
        if character == 'm' && chars.peek() == Some(&'s') {
            unit.push('s');
            chars.next();
        }
        let value: f64 = number.parse().map_err(|_| AuthError::validation("invalid format for ban duration"))?;
        number.clear();
        total += value
            * match unit.as_str() {
                "h" => 3600.0,
                "m" => 60.0,
                "s" => 1.0,
                "ms" => 0.001,
                _ => return Err(AuthError::validation("invalid format for ban duration")),
            };
    }
    if !number.is_empty() {
        return Err(AuthError::validation("invalid format for ban duration"));
    }
    Ok(Some(total as i64))
}

/// `/admin/…`.
#[am_boxed::boxed]
pub(super) async fn route(
    context: &Context,
    settings: &Settings,
    method: &str,
    rest: &str,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
) -> Result<Reply> {
    let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
    match (method, parts.as_slice()) {
        ("GET", ["users"]) => list(context, query).await,
        ("POST", ["users"]) => create(context, settings, body).await,
        ("GET", ["users", id]) => {
            let user = users::raw_user(context, id).await?.ok_or_else(not_found)?;
            Ok(ok(&present(&user, false)))
        }
        ("PUT", ["users", id]) => update(context, id, body).await,
        ("DELETE", ["users", id]) => delete(context, id, body).await,
        ("GET", ["users", id, "factors"]) => {
            let user = users::raw_user(context, id).await?.ok_or_else(not_found)?;
            let shown = present(&user, false);
            Ok(ok(&shown.get("factors").cloned().unwrap_or_else(|| json!([]))))
        }
        ("DELETE", ["users", id, "factors", factor]) => {
            let deleted = context
                .sql_json(
                    "DELETE FROM auth.mfa_factors WHERE id = $1::uuid AND user_id = $2::uuid RETURNING json_build_object('id', id, \
                     'status', status, 'friendly_name', coalesce(friendly_name, ''), 'factor_type', factor_type)::text",
                    &[Some((*factor).to_owned()), Some((*id).to_owned())],
                )
                .await
                .map_err(|error| AuthError::database("Database error deleting factor", &error))?
                .ok_or_else(|| AuthError::new(404, "mfa_factor_not_found", "Factor not found"))?;
            Ok(ok(&deleted))
        }
        ("POST", ["generate_link"]) => generate_link(context, settings, body, query).await,
        _ => Err(AuthError::new(404, "not_found", "Not Found")),
    }
}

fn not_found() -> AuthError {
    AuthError::new(404, "user_not_found", "User not found")
}

/// `GET /admin/users?page=&per_page=` : the users, the newest first, with the `Link` and `X-Total-Count` of GoTrue.
async fn list(context: &Context, query: &BTreeMap<String, String>) -> Result<Reply> {
    let page = query.get("page").and_then(|page| page.parse::<i64>().ok()).filter(|page| *page > 0).unwrap_or(1);
    let per_page = query
        .get("per_page")
        .and_then(|per| per.parse::<i64>().ok())
        .filter(|per| *per > 0)
        .unwrap_or(50)
        .min(MOST_PER_PAGE);
    let filter = query.get("filter").map(|filter| format!("%{}%", filter.replace('%', "")));
    let sql = format!(
        "SELECT json_build_object('total', (SELECT count(*) FROM auth.users u2 WHERE ($3::text IS NULL OR u2.email ILIKE $3 OR u2.phone ILIKE $3)), \
         'users', coalesce((SELECT json_agg(x.user ORDER BY x.created DESC, x.id) FROM (SELECT {} AS user, u.created_at AS created, u.id AS id FROM auth.users u \
         WHERE ($3::text IS NULL OR u.email ILIKE $3 OR u.phone ILIKE $3) ORDER BY u.created_at DESC, u.id LIMIT $1::bigint OFFSET $2::bigint) x), '[]'))::text",
        users::user_json_sql()
    );
    let found = context
        .sql_json(&sql, &[Some(per_page.to_string()), Some(((page - 1) * per_page).to_string()), filter])
        .await
        .map_err(|error| AuthError::database("Database error finding users", &error))?
        .unwrap_or_else(|| json!({ "total": 0, "users": [] }));
    let total = found.get("total").and_then(Value::as_i64).unwrap_or(0);
    let shown: Vec<Value> = found
        .get("users")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|user| {
                    let mut shown = present(user, false);
                    // GoTrue lists users without their identities.
                    if let Value::Object(map) = &mut shown {
                        map.insert("identities".to_owned(), Value::Null);
                        map.remove("factors");
                    }
                    shown
                })
                .collect()
        })
        .unwrap_or_default();
    let last = ((total + per_page - 1) / per_page).max(1);
    let mut links = Vec::new();
    if page < last {
        links.push(format!("</admin/users?page={}&per_page={per_page}>; rel=\"next\"", page + 1));
    }
    links.push(format!("</admin/users?page={last}&per_page={per_page}>; rel=\"last\""));
    Ok(with_headers(
        ok(&json!({ "users": shown, "aud": "authenticated" })),
        &[("link", links.join(", ")), ("x-total-count", total.to_string())],
    ))
}

/// `POST /admin/users`.
async fn create(context: &Context, settings: &Settings, body: &Map<String, Value>) -> Result<Reply> {
    let email = match text(body, "email") {
        Some(email) => Some(
            users::email_of(email)
                .ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?,
        ),
        None => None,
    };
    let phone = match text(body, "phone") {
        Some(phone) => Some(
            users::phone_of(phone)
                .ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?,
        ),
        None => None,
    };
    if email.is_none() && phone.is_none() {
        return Err(AuthError::validation("Unable to validate email address: invalid format"));
    }
    if let Some(email) = &email
        && users::raw_user_by_email(context, email).await?.is_some()
    {
        return Err(AuthError::new(422, "email_exists", "A user with this email address has already been registered"));
    }
    if let Some(phone) = &phone
        && users::raw_user_by_phone(context, phone).await?.is_some()
    {
        return Err(AuthError::new(422, "phone_exists", "A user with this phone number has already been registered"));
    }
    let password = body.get("password").and_then(Value::as_str).map(str::to_owned);
    if let Some(password) = &password {
        users::check_password(settings, password)?;
    }
    let provider = if email.is_some() { "email" } else { "phone" };
    let providers: Vec<&str> =
        [email.as_ref().map(|_| "email"), phone.as_ref().map(|_| "phone")].into_iter().flatten().collect();
    let id = text(body, "id").map(str::to_owned).unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let email_confirm = body.get("email_confirm").and_then(Value::as_bool).unwrap_or(false);
    let phone_confirm = body.get("phone_confirm").and_then(Value::as_bool).unwrap_or(false);
    let mut identity_data = Map::new();
    if let Some(address) = email.as_ref().or(phone.as_ref()) {
        identity_data.insert(provider.to_owned(), Value::String(address.clone()));
    }
    identity_data.insert("email_verified".to_owned(), Value::Bool(false));
    identity_data.insert("phone_verified".to_owned(), Value::Bool(false));
    identity_data.insert("sub".to_owned(), Value::String(id.clone()));
    let mut app_metadata = Map::new();
    app_metadata.insert("provider".to_owned(), json!(provider));
    app_metadata.insert("providers".to_owned(), json!(providers));
    for (key, value) in object(body, "app_metadata") {
        app_metadata.insert(key, value);
    }
    let mut user_metadata = object(body, "user_metadata");
    if email_confirm && email.is_some() {
        user_metadata.insert("email_verified".to_owned(), Value::Bool(true));
    }
    if phone_confirm && phone.is_some() {
        user_metadata.insert("phone_verified".to_owned(), Value::Bool(true));
    }
    let banned_for = match text(body, "ban_duration") {
        Some(duration) => ban_seconds(duration)?,
        None => None,
    };
    let new = NewUser {
        id: Some(id.clone()),
        email: email.clone(),
        phone: phone.clone(),
        password,
        app_metadata,
        user_metadata,
        provider: Some(provider.to_owned()),
        identity_data,
        confirmed: (provider == "email" && email_confirm) || (provider == "phone" && phone_confirm),
        role: text(body, "role").unwrap_or("authenticated").to_owned(),
        banned_for,
        ..NewUser::default()
    };
    users::insert(context, &new, "Database error creating new user").await?;
    // Somebody with an email and a phone signs in with both : an identity of each.
    if let (Some(_), Some(phone)) = (&email, &phone) {
        let data = json!({ "email_verified": false, "phone": phone, "phone_verified": false, "sub": id });
        super::external::add_identity(context, &id, "phone", &id, data.as_object().unwrap_or(&Map::new())).await?;
    }
    if provider == "email" && phone_confirm && phone.is_some() {
        let _ = context
            .sql("UPDATE auth.users SET phone_confirmed_at = now() WHERE id = $1::uuid", &[Some(id.clone())])
            .await;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    Ok(ok(&present(&user, true)))
}

/// `PUT /admin/users/{id}`.
async fn update(context: &Context, id: &str, body: &Map<String, Value>) -> Result<Reply> {
    let user = users::raw_user(context, id).await?.ok_or_else(not_found)?;
    let sql_error = |error: crate::supabase::SqlError| AuthError::database("Error updating user", &error);
    if let Some(Value::Object(data)) = body.get("app_metadata") {
        context
            .sql(
                "UPDATE auth.users SET raw_app_meta_data = jsonb_strip_nulls(coalesce(raw_app_meta_data, '{}'::jsonb) || $2::jsonb), updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), Some(Value::Object(data.clone()).to_string())],
            )
            .await
            .map_err(sql_error)?;
    }
    if let Some(Value::Object(data)) = body.get("user_metadata") {
        context
            .sql(
                "UPDATE auth.users SET raw_user_meta_data = jsonb_strip_nulls(coalesce(raw_user_meta_data, '{}'::jsonb) || $2::jsonb), updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), Some(Value::Object(data.clone()).to_string())],
            )
            .await
            .map_err(sql_error)?;
    }
    if let Some(password) = body.get("password").and_then(Value::as_str) {
        users::set_password(context, id, password, None).await?;
    }
    if let Some(email) = text(body, "email") {
        let email = users::email_of(email)
            .ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?;
        if Some(email.as_str()) != field(&user, "email") {
            if users::raw_user_by_email(context, &email).await?.is_some() {
                return Err(AuthError::new(
                    422,
                    "email_exists",
                    "A user with this email address has already been registered",
                ));
            }
            context
                .sql(
                    "WITH done AS (UPDATE auth.users SET email = $2, updated_at = now() WHERE id = $1::uuid RETURNING id) \
                     UPDATE auth.identities SET identity_data = identity_data || jsonb_build_object('email', $2::text), updated_at = now() \
                     WHERE user_id = $1::uuid AND provider = 'email'",
                    &[Some(id.to_owned()), Some(email)],
                )
                .await
                .map_err(sql_error)?;
        }
    }
    if let Some(phone) = text(body, "phone") {
        let phone = users::phone_of(phone)
            .ok_or_else(|| AuthError::validation("Invalid phone number format (E.164 required)"))?;
        context
            .sql(
                "UPDATE auth.users SET phone = $2, updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), Some(phone)],
            )
            .await
            .map_err(sql_error)?;
    }
    if body.get("email_confirm").and_then(Value::as_bool) == Some(true) && field(&user, "email_confirmed_at").is_none()
    {
        users::confirm_email(context, id).await?;
    }
    if body.get("phone_confirm").and_then(Value::as_bool) == Some(true) {
        context
            .sql("UPDATE auth.users SET phone_confirmed_at = coalesce(phone_confirmed_at, now()), updated_at = now() WHERE id = $1::uuid", &[Some(id.to_owned())])
            .await
            .map_err(sql_error)?;
    }
    if let Some(role) = text(body, "role") {
        context
            .sql(
                "UPDATE auth.users SET role = $2, updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), Some(role.to_owned())],
            )
            .await
            .map_err(sql_error)?;
    }
    if let Some(duration) = text(body, "ban_duration") {
        let seconds = ban_seconds(duration)?;
        context
            .sql(
                "UPDATE auth.users SET banned_until = CASE WHEN $2::bigint IS NULL THEN NULL ELSE now() + make_interval(secs => $2::bigint) END, \
                 updated_at = now() WHERE id = $1::uuid",
                &[Some(id.to_owned()), seconds.map(|seconds| seconds.to_string())],
            )
            .await
            .map_err(sql_error)?;
    }
    let updated = users::raw_user(context, id).await?.ok_or_else(not_found)?;
    Ok(ok(&present(&updated, false)))
}

/// `DELETE /admin/users/{id}` : the user goes (its identities, sessions and factors with it), or is marked deleted.
async fn delete(context: &Context, id: &str, body: &Map<String, Value>) -> Result<Reply> {
    let _user = users::raw_user(context, id).await?.ok_or_else(not_found)?;
    let soft = body.get("should_soft_delete").and_then(Value::as_bool).unwrap_or(false);
    let sql = if soft {
        "WITH done AS (UPDATE auth.users SET deleted_at = now(), email = NULL, phone = NULL, encrypted_password = '', \
         raw_user_meta_data = '{}'::jsonb, raw_app_meta_data = '{}'::jsonb, updated_at = now() WHERE id = $1::uuid RETURNING id), \
         identities AS (DELETE FROM auth.identities WHERE user_id = $1::uuid RETURNING id) \
         DELETE FROM auth.sessions WHERE user_id = $1::uuid"
    } else {
        "DELETE FROM auth.users WHERE id = $1::uuid"
    };
    context
        .sql(sql, &[Some(id.to_owned())])
        .await
        .map_err(|error| AuthError::database("Database error deleting user", &error))?;
    Ok(ok(&json!({})))
}

/// `POST /invite` : an invited user, and the invite by mail.
pub(super) async fn invite(
    context: &Context,
    settings: &Settings,
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
    now: i64,
) -> Result<Reply> {
    let email = text(body, "email")
        .and_then(users::email_of)
        .ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))?;
    let redirect = redirect_of(settings, query, body);
    let existing = users::raw_user_by_email(context, &email).await?;
    let is_new = existing.is_none();
    let id = match existing {
        Some(user) if field(&user, "email_confirmed_at").is_some() => return Err(email_exists()),
        Some(user) => field(&user, "id").unwrap_or_default().to_owned(),
        None => {
            let new = unconfirmed(&email, object(body, "data"), None);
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
    if is_new {
        hooks::after_user(context, settings, &id).await?;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
    Ok(ok(&present(&user, true)))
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
    body: &Map<String, Value>,
    query: &BTreeMap<String, String>,
) -> Result<Reply> {
    let kind = text(body, "type").unwrap_or_default();
    let address = |name: &str| {
        text(body, name)
            .and_then(users::email_of)
            .ok_or_else(|| AuthError::validation("Unable to validate email address: invalid format"))
    };
    let email = address("email")?;
    let redirect = redirect_of(settings, query, body);
    let existing = users::raw_user_by_email(context, &email).await?;
    let is_new = existing.is_none();
    let confirmed = existing.as_ref().is_some_and(|user| field(user, "email_confirmed_at").is_some());
    if confirmed && matches!(kind, "signup" | "invite") {
        return Err(email_exists());
    }
    let id = match &existing {
        Some(user) => field(user, "id").unwrap_or_default().to_owned(),
        None => {
            let password = match kind {
                "invite" | "magiclink" => None,
                "signup" => {
                    let password = body.get("password").and_then(Value::as_str);
                    let password = password.ok_or_else(|| AuthError::validation("Signup requires a valid password"))?;
                    users::check_password(settings, password)?;
                    Some(password)
                }
                _ => return Err(AuthError::new(404, "user_not_found", "User with this email not found")),
            };
            users::create(context, settings, unconfirmed(&email, object(body, "data"), password)).await?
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
        "email_change_current" | "email_change_new" => {
            let new = address("new_email")?;
            let user = existing.as_ref().unwrap_or(&Value::Null);
            users::make_email_change(context, settings, user, &new, kind == "email_change_new").await?
        }
        _ => return Err(AuthError::validation(format!("Invalid email action link type requested: {kind}"))),
    };
    if is_new {
        hooks::after_user(context, settings, &id).await?;
    }
    let user = users::raw_user(context, &id).await?.ok_or_else(not_found)?;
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
        assert_eq!(ban_seconds("none"), Ok(None));
        assert_eq!(ban_seconds("24h"), Ok(Some(86_400)));
        assert_eq!(ban_seconds("1h30m"), Ok(Some(5_400)));
        assert_eq!(ban_seconds("90s"), Ok(Some(90)));
        assert!(ban_seconds("forever").is_err());
        assert!(ban_seconds("12").is_err());
    }
}
