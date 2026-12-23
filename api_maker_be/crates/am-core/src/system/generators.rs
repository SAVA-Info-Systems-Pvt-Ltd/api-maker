//! Tokens of token generators (`getTokenAMDB`, `getToken_Custom`).
//!
//! An account can keep its own users in a table of one of its databases. A token generator says where
//! (`instance`, `database`, `collection`), which columns hold the name and the password, and optionally the
//! moment the password was changed and the groups. Such a user asks for a token with its name and its password,
//! and for new ones with its refresh token; code of the account can add to what the token says
//! (`fieldsGeneratorFunJS`). The token carries the row of the user : never its password, but a fingerprint of
//! it, or nothing when the table says when the password was changed.
//!
//! A generator can also be code alone (`customTokenGeneratorFunJS`) : what that code returns is the answer.

use std::sync::Arc;

use am_sandbox::Code;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc, oid::ObjectId};
use serde_json::{Map, Value};

use super::plain;
use super::token::{NO_ACCESS_TOKEN, PasswordTry, bson_of, lifetime_of, signed, thrown, verified};
use crate::app::{App, collection};
use crate::code::{self, CodeToRun, Exchange};
use crate::error::{Outcome, Thrown};
use crate::instance::access;
use crate::instance::providers::{self, ACCOUNT_OF_TOKEN, PROVIDER_OF_TOKEN, Read, Source, field};
use crate::request::Common;
use crate::validation;

/// How long the code of a token generator may take (`DEFAULT_UNDICI_TIMEOUT`).
const CODE_TIMEOUT_MS: u64 = 600_000;

/// Answers one request for a token which names its generator.
pub(super) async fn token(app: &Arc<App>, am: &Common, asked: &Document, name: &Bson, address: &str) -> Outcome<Bson> {
    let Some(admin) = am.user_id() else { return Ok(Bson::Null) };
    // A name is a text : anything else would be a condition for the database.
    let Bson::String(name) = name else { return Err(Thrown::NotDone("token generator named by what is no text")) };
    let filter = doc! { "name": name, "user": admin, "active": true };
    let Some(generator) = app.find_one(collection::AUTH_PROVIDERS, filter).await? else {
        return Err(Thrown::bad_request(format!("Unable to find DB token generator with name '{name}'.")));
    };
    let refreshes = asked.get("refresh_token").is_some_and(is_truthy);
    match generator.get_str("generatorType").unwrap_or_default() {
        "DB_TOKEN_GENERATOR" if refreshes => or_nothing(refreshed(app, am, &generator, asked).await),
        "DB_TOKEN_GENERATOR" => logged_in(app, am, &generator, asked, address).await,
        "CUSTOM_TOKEN_GENERATOR" => {
            let made = by_code(app, am, &generator, "customTokenGeneratorFunJS", "CUSTOM_TOKEN_GENERATOR_FUN", asked);
            let made = made.await.map(|made| made.unwrap_or(Bson::Undefined));
            if refreshes { or_nothing(made) } else { made }
        }
        _ => Ok(Bson::Undefined),
    }
}

/// A refresh token which leads to no token is answered nothing, whatever went wrong on the way.
fn or_nothing(made: Outcome<Bson>) -> Outcome<Bson> {
    match made {
        Ok(made) => Ok(made),
        Err(Thrown::NotDone(what)) => Err(Thrown::NotDone(what)),
        Err(thrown) => {
            tracing::debug!(?thrown, "a refresh token led to no token");
            Ok(Bson::Null)
        }
    }
}

/// A user of the table of a generator logs in with its name and its password (`getDatabaseToken`).
async fn logged_in(
    app: &Arc<App>,
    am: &Common,
    generator: &Arc<Document>,
    asked: &Document,
    address: &str,
) -> Outcome<Bson> {
    let given = |name: &str| asked.get(name).filter(|value| is_truthy(value));
    let (Some(username), Some(password)) = (given("u"), given("p")) else {
        return Err(Thrown::bad_request(plain("AM_00090")));
    };
    // A text each : never a condition for the table of the users.
    validation::validate("GetTokenWithAMDB", &Bson::Document(asked.clone()), true).map_err(Thrown::validation)?;
    let Some(secret) = access::jwt_secret(app).await? else {
        return Err(thrown("Error", am_crypto::jwt::SignError::MissingSecret.to_string()));
    };

    let Some(admin) = am.user_id() else { return Ok(Bson::Null) };
    let tried = PasswordTry::begin(app, &admin.to_hex(), &to_text(username), address).await?;
    let login = Login {
        source: Source::NewToken,
        plain: true,
        username: username.clone(),
        password: Some(password.clone()),
        changed: None,
    };
    let found = user_of(app, am, generator, login, Some(&secret)).await?;
    let Some(user) = found else {
        tried.failed().await;
        return Ok(Bson::Null);
    };
    tried.passed().await;
    let mut user = token_user(generator, user, admin, &secret)?;
    let more = by_code(app, am, generator, "fieldsGeneratorFunJS", "TOKEN_GENERATOR_FIELDS_GENERATOR", &user).await?;
    if let Some(more) = more {
        user.insert("tokenData", more);
    }
    let lifetime = lifetime_of(app, generator.get("expiresInSeconds")).await?;
    signed(app, &secret, claims_of(&user), &lifetime)
}

/// A user asks for new tokens with its refresh token (`getDatabaseTokenFromRefreshToken`) : the user is read
/// again where the first token found it, and the new tokens say what the refresh token said.
async fn refreshed(app: &Arc<App>, am: &Common, generator: &Arc<Document>, asked: &Document) -> Outcome<Bson> {
    let Some(secret) = access::jwt_secret(app).await? else { return Ok(Bson::Null) };
    let refresh_token = asked.get("refresh_token").map(to_text).unwrap_or_default();
    let Some(mut claims) = verified(app, &secret, &refresh_token) else { return Ok(Bson::Null) };
    // The generator is the one the request names : the refresh token has to be one of its own. Any refresh token
    // of the server used to be read with the columns of that generator, and the token of an API user or of
    // another generator led to new tokens when the columns it happened to carry matched a row.
    let Some(admin) = am.user_id() else { return Ok(Bson::Null) };
    let of_token: Document = claims.iter().map(|(claim, value)| (claim.clone(), bson_of(value))).collect();
    if !providers::is_token_of(&of_token, generator, admin) {
        return Ok(Bson::Null);
    }
    let said = |column: Option<&str>| column.and_then(|column| claims.get(column)).map(bson_of);

    // Whether the passwords are stored encrypted : a refresh token of such a table carries what a token does.
    let table = field(generator, "collection").or_else(|| field(generator, "table"));
    let password_column = field(generator, "passwordColumn");
    let schema = match (field(generator, "instance"), field(generator, "database"), table, am.user_id()) {
        (Some(instance), Some(database), Some(table), Some(admin)) => {
            let filter = doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": admin, "active": true };
            app.find_one(collection::SCHEMAS, filter).await?
        }
        _ => None,
    };
    let is_encrypted = schema.as_deref().is_some_and(|schema| {
        let property =
            password_column.and_then(|column| schema.get_document("properties").ok()?.get_document(column).ok());
        let conversions = property.and_then(|property| property.get_document("conversions").ok());
        conversions.is_some_and(|conversions| conversions.get("encryption").is_some_and(is_truthy))
    });
    let changed_column = field(generator, "passwordChangedAtColumn");
    let login = Login {
        source: Source::RefreshToken,
        plain: !is_encrypted,
        username: said(field(generator, "usernameColumn")).unwrap_or(Bson::Undefined),
        password: said(password_column).filter(|said| providers::is_token_value(Some(said)) && is_truthy(said)),
        changed: changed_column.map(|column| (column.to_owned(), said(Some(column)).unwrap_or(Bson::Undefined))),
    };
    let found = user_of(app, am, generator, login, Some(&secret)).await?;
    let Some(user) = found else { return Ok(Bson::Null) };
    let user = token_user(generator, user, admin, &secret)?;
    let more = by_code(app, am, generator, "fieldsGeneratorFunJS", "TOKEN_GENERATOR_FIELDS_GENERATOR", &user).await?;

    // The new tokens say what the refresh token said, and live as long as its token did.
    let lifetime = lifetime_of(app, claims.get("expiresIn").map(bson_of).as_ref()).await?;
    if !claims.get("__isRefreshToken").is_some_and(|flag| is_truthy(&bson_of(flag))) {
        return Err(Thrown::bad_request(NO_ACCESS_TOKEN));
    }
    for claim in am_crypto::jwt::WRITTEN_BY_SIGN {
        claims.shift_remove(claim);
    }
    if let Some(more) = more.filter(is_truthy)
        && let Ok(more) = serde_json::from_str::<Value>(&am_value::json::to_string(&more))
    {
        claims.insert("tokenData".to_owned(), more);
    }
    if providers::names_no_provider(&of_token) {
        named_like_a_login(&mut claims, &user);
    }
    signed(app, &secret, claims, &lifetime)
}

/// What the new tokens say for a refresh token made before tokens named their generator and its account : they
/// name them, like the tokens of a login, and `name` (it held the name of the generator) is the column of the
/// user again, or is gone when the row has none.
fn named_like_a_login(claims: &mut Map<String, Value>, user: &Document) {
    let mut of_user = claims_of(user);
    for claim in [PROVIDER_OF_TOKEN, ACCOUNT_OF_TOKEN, "name"] {
        match of_user.shift_remove(claim) {
            Some(said) => claims.insert(claim.to_owned(), said),
            None => claims.shift_remove(claim),
        };
    }
}

/// What a user is found with in the table of a generator.
struct Login {
    source: Source,
    /// The password is the one the user typed, or the hash a refresh token carries : not the encrypted text.
    plain: bool,
    username: Bson,
    password: Option<Bson>,
    /// The column which says when the password was changed, and what the token said about it.
    changed: Option<(String, Bson)>,
}

/// The user of the table of a generator a login is for (`getTokenUsersFromAuthTokenAMDB`) : none when the
/// table has no such user, or the password is another one.
async fn user_of(
    app: &Arc<App>,
    am: &Common,
    generator: &Arc<Document>,
    login: Login,
    jwt_secret: Option<&str>,
) -> Outcome<Option<Bson>> {
    let Some(admin) = am.user_id() else { return Ok(None) };
    if am.secret.is_none() {
        return Err(thrown("Error", "Please provide default secret."));
    }
    let Some(username_column) = field(generator, "usernameColumn") else {
        return Err(Thrown::NotDone("token generator without a column of user names"));
    };
    // The columns the user is found with : what the generator asks of every user, the name, the password.
    let mut columns = generator.get_document("condition").cloned().unwrap_or_default();
    if let Some((column, said)) = login.changed {
        columns.insert(column, said);
    }
    columns.insert(username_column, login.username);
    if let (Some(password), Some(column)) = (login.password, field(generator, "passwordColumn")) {
        columns.insert(column, password);
    }

    // The groups of a user are a column of its table.
    if let Some(groups) = field(generator, "groupsColumn") {
        let table = field(generator, "collection").or_else(|| field(generator, "table")).unwrap_or_default();
        let (instance, database) = (field(generator, "instance").unwrap_or_default(), field(generator, "database"));
        let filter = doc! {
            "instanceName": instance, "databaseName": database.unwrap_or_default(), "collectionName": table, "user": admin,
        };
        let schema = app.find_one(collection::SCHEMAS, filter).await?;
        let has_column = schema.as_deref().is_some_and(|schema| {
            schema.get_document("properties").is_ok_and(|properties| properties.get(groups).is_some_and(is_truthy))
        });
        if !has_column {
            let collection =
                field(generator, "collection").or_else(|| field(generator, "table")).unwrap_or("undefined");
            return Err(Thrown::exception(format!(
                "Unable to find group column name [{groups}] in schema of [{instance} → {} → {collection}].",
                database.unwrap_or("undefined")
            )));
        }
    }

    let asked = Read {
        provider: Arc::clone(generator),
        api_path: am.base_param("apiPath").to_owned(),
        admin,
        login: columns,
        private: false,
        jwt_secret: jwt_secret.map(str::to_owned),
        most: app.settings.am.maximum_test_user_count,
        plain: login.plain,
        source: login.source,
        secret: am.secret.clone(),
        many: false,
    };
    Ok(providers::read(Arc::clone(app), asked).await?.into_iter().next())
}

/// The row of a user as its tokens carry it (`getTokenUserOfDatabaseToken`) : without the id of the row unless
/// that is its name, without its password, and with the generator which made the token and the account of it.
fn token_user(generator: &Document, user: Bson, admin: ObjectId, jwt_secret: &str) -> Outcome<Document> {
    let Bson::Document(mut user) = user else { return Ok(Document::new()) };
    if field(generator, "usernameColumn") != Some("_id") {
        user.insert("_id", Bson::Undefined);
    }
    if let Some(column) = field(generator, "passwordColumn") {
        // A token is read by whoever holds it : it keeps a fingerprint of the password, or nothing when the
        // table says when the password was changed.
        let kept = match field(generator, "passwordChangedAtColumn") {
            Some(_) => Bson::Undefined,
            None => providers::fingerprint(jwt_secret, user.get(column))?.map_or(Bson::Undefined, Bson::String),
        };
        user.insert(column, kept);
    }
    // Only the generator which made a token takes it (`providers::is_token_of`). Two claims of their own, written
    // last, so no column of the table can stand for them. The name of the generator used to be written into
    // `name`, over the `name` column of the user : a generator whose users are named by that column made tokens
    // which never found their user.
    user.insert(PROVIDER_OF_TOKEN, generator.get("name").cloned().unwrap_or(Bson::Undefined));
    user.insert(ACCOUNT_OF_TOKEN, admin.to_hex());
    Ok(user)
}

/// What a token says, as `JSON.stringify` writes the row of its user : an id as its text, a date as its ISO
/// text, and nothing for what is not there.
fn claims_of(user: &Document) -> Map<String, Value> {
    match serde_json::from_str::<Value>(&am_value::json::to_string(&Bson::Document(user.clone()))) {
        Ok(Value::Object(claims)) => claims,
        _ => Map::new(),
    }
}

/// Runs code of a generator (`executeScriptAndFillTokenDataObject`, `executeScriptAndGenerateToken`) on what
/// it is handed as the body of its request. Gives what it returned, or nothing for a generator without that
/// code.
async fn by_code(
    app: &Arc<App>,
    am: &Common,
    generator: &Document,
    code_of: &str,
    category: &str,
    body: &Document,
) -> Outcome<Option<Bson>> {
    let text = generator.get_str(code_of).unwrap_or_default();
    if text.is_empty() && code_of == "fieldsGeneratorFunJS" {
        return Ok(None);
    }
    let run = CodeToRun {
        code: Code {
            api_category: category.to_owned(),
            code: text.to_owned(),
            hash: None,
            source_map: generator.get_str(code_of.replace("JS", "Map")).ok().map(str::to_owned),
            kind: None,
            name: None,
            source_file: None,
            do_not_return_on_output: false,
        },
        native: Bson::Boolean(generator.get("runOnNativeProcess").is_some_and(is_truthy)),
        language: crate::code::language_of(generator),
        runtime: crate::code::runtime_of(generator),
        separate: None,
    };
    let req = doc! { "body": body.clone(), "params": {}, "query": {} };
    let mut exchange = Exchange {
        req,
        res: Document::new(),
        waited_ms: 0,
        as_is: false,
        quiet: false,
        made_of: crate::cache::noted_by_code(am),
        ..Exchange::default()
    };
    code::run(app, category, &am.user, &[run], &mut exchange, CODE_TIMEOUT_MS).await?;
    Ok(Some(exchange.res.get("output").cloned().unwrap_or(Bson::Undefined)))
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    #[test]
    fn a_token_carries_the_row_of_its_user_without_the_password() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let row = bson!({ "_id": bson::oid::ObjectId::new(), "email": "a@b.co", "password": "pw", "changed": bson::DateTime::from_millis(0) });
        // The table says when the password was changed : the token keeps nothing of the password.
        let generator = doc! {
            "name": "users", "usernameColumn": "email", "passwordColumn": "password", "passwordChangedAtColumn": "changed",
        };
        let user = token_user(&generator, row.clone(), admin, "jwt secret").expect("a user");
        assert_eq!(
            Value::Object(claims_of(&user)),
            serde_json::json!({
                "email": "a@b.co", "changed": "1970-01-01T00:00:00.000Z",
                "__amTokenGenerator": "users", "__amAdminUserId": "608ea15e890e0c4d20101a4d",
            })
        );
        // Without that column it keeps a fingerprint, which changes when the password does.
        let generator = doc! { "name": "users", "usernameColumn": "email", "passwordColumn": "password" };
        let user = token_user(&generator, row.clone(), admin, "jwt secret").expect("a user");
        let kept = user.get_str("password").unwrap_or_default();
        assert!(kept.starts_with("amfp1:") && kept.len() == 6 + 64, "{kept}");
        assert_eq!(providers::fingerprint("jwt secret", Some(&bson!("pw"))).ok().flatten().as_deref(), Some(kept));
        // A table whose users are named by the id of their row keeps it.
        let generator = doc! { "name": "users", "usernameColumn": "_id" };
        let user = token_user(&generator, row, admin, "jwt secret").expect("a user");
        assert!(claims_of(&user).contains_key("_id"));
        assert!(!claims_of(&user).contains_key("name"));
    }

    #[test]
    fn the_tokens_of_an_older_refresh_token_name_their_generator_and_their_account() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let generator =
            doc! { "name": "customers_token", "usernameColumn": "first_name", "passwordColumn": "last_name" };
        let said = |claims: Value| match claims {
            Value::Object(claims) => claims,
            _ => Map::new(),
        };
        // What such a refresh token says : the name of its generator in `name`, and nothing about an account.
        let older = serde_json::json!({
            "first_name": "PENELOPE", "last_name": "amfp1:00", "name": "customers_token", "expiresIn": 259_200,
            "__isRefreshToken": true, "tokenData": { "city": "Surat" },
        });

        // The table has no `name` column : the name of the generator leaves the tokens.
        let row = bson!({ "first_name": "PENELOPE", "last_name": "GUINESS" });
        let user = token_user(&generator, row, admin, "jwt secret").expect("a user");
        let mut claims = said(older.clone());
        named_like_a_login(&mut claims, &user);
        assert_eq!(
            Value::Object(claims.clone()),
            serde_json::json!({
                "first_name": "PENELOPE", "last_name": "amfp1:00", "expiresIn": 259_200, "__isRefreshToken": true,
                "tokenData": { "city": "Surat" },
                "__amTokenGenerator": "customers_token", "__amAdminUserId": "608ea15e890e0c4d20101a4d",
            })
        );
        // The two claims come after what the refresh token said, in the order a login writes them.
        let names: Vec<&str> = claims.keys().map(String::as_str).collect();
        assert_eq!(names[names.len() - 2..], [PROVIDER_OF_TOKEN, ACCOUNT_OF_TOKEN]);
        // What the refresh token said about its user stays : the fingerprint is not made anew.
        assert_eq!(claims.get("last_name"), Some(&serde_json::json!("amfp1:00")));

        // The table has a `name` column : it takes the place the name of the generator had.
        let row = bson!({ "first_name": "PENELOPE", "last_name": "GUINESS", "name": "Penelope G." });
        let user = token_user(&generator, row, admin, "jwt secret").expect("a user");
        let mut claims = said(older);
        named_like_a_login(&mut claims, &user);
        assert_eq!(claims.get("name"), Some(&serde_json::json!("Penelope G.")));
        let names: Vec<&str> = claims.keys().map(String::as_str).collect();
        assert_eq!(names[..3], ["first_name", "last_name", "name"]);
    }

    #[test]
    fn a_token_names_its_generator_and_its_account_in_claims_of_their_own() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        // The `name` column of the user stays what the table has : the name of the generator used to be written
        // over it, and a generator whose users are named by that column made tokens which found no user.
        let generator = doc! { "name": "managers_token", "usernameColumn": "name", "passwordColumn": "salary" };
        let row = bson!({ "name": "JENNIFER", "salary": 101, "groups": "all" });
        let user = token_user(&generator, row, admin, "jwt secret").expect("a user");
        let claims = claims_of(&user);
        assert_eq!(claims.get("name"), Some(&serde_json::json!("JENNIFER")));
        assert_eq!(claims.get(PROVIDER_OF_TOKEN), Some(&serde_json::json!("managers_token")));
        assert_eq!(claims.get(ACCOUNT_OF_TOKEN), Some(&serde_json::json!("608ea15e890e0c4d20101a4d")));
        // They are the last claims of the row, and the generator which made the token takes it.
        let names: Vec<&str> = claims.keys().map(String::as_str).collect();
        assert_eq!(names, ["name", "salary", "groups", PROVIDER_OF_TOKEN, ACCOUNT_OF_TOKEN]);
        assert!(providers::is_token_of(&user, &generator, admin));

        // No column of the table can stand for them.
        let row = bson!({ "name": "JENNIFER", "salary": 101, "__amTokenGenerator": "customers_token", "__amAdminUserId": "another" });
        let user = token_user(&generator, row, admin, "jwt secret").expect("a user");
        assert_eq!(user.get_str(PROVIDER_OF_TOKEN).ok(), Some("managers_token"));
        assert_eq!(user.get_str(ACCOUNT_OF_TOKEN).ok(), Some("608ea15e890e0c4d20101a4d"));
    }
}
