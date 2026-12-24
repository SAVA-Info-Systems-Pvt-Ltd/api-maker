//! The users of authentication providers (`validateSpecificAuthorizationController`).
//!
//! An API which is open to tokens can ask for more than the token of an API user. Its settings, or else the
//! default secret of the account, name authentication providers, and a request has to carry a token for every
//! kind of provider which is named : of a user of a table (`x-am-user-authorization`), of a provider with its
//! own code (`x-custom-authorization`), of AWS, of Google and of Azure. Each kind is checked in that order, and
//! the user each token stands for goes to `auth` of the request, for the code of the account.
//!
//! A user of a table is read from that table ([`db_tokens`] keeps the row for a short while). When the provider
//! names a column with the groups of its users, those groups have to give access to the API, like the groups of
//! the API user do.
//!
//! Tokens which AWS, Google, Azure or the code of the account have to verify are not checked here yet
//! ([`Checked::NotDone`]). The token the process was started with stands for the test user of a provider.

use std::sync::Arc;

use am_value::js::date::iso_string;
use am_value::js::value::{get_in, is_truthy, strict_equals, to_text};
use bson::{Bson, Document, doc, oid::ObjectId};

use super::access::{self, Checked};
use super::across;
use super::deep;
use super::to_row::{self, NotSecured, Secret, Work};
use crate::app::{App, collection};
use crate::consts::{header, status};
use crate::db_tokens::{self, Key, Lookup};
use crate::error::{Outcome, Thrown};
use crate::messages::{message, message_with};
use crate::request::{ApiRequest, Common, Internals};

/// The claims of a token of a user of a table which name the provider which made it, and the account of that
/// provider (`TOKEN_GENERATOR_NAME`, `TOKEN_ADMIN_USER_ID`).
pub(crate) const PROVIDER_OF_TOKEN: &str = "__amTokenGenerator";
pub(crate) const ACCOUNT_OF_TOKEN: &str = "__amAdminUserId";

/// What the password of a user is written as in a token : a keyed hash of the value its table has, never the
/// value itself (`getPasswordFingerprintForToken`).
const FINGERPRINT_PREFIX: &str = "amfp1:";

/// The kinds of authentication providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The users of a table.
    Database,
    /// Tokens which code of the account makes and verifies.
    Custom,
    Aws,
    Google,
    Azure,
    /// The users of a project moved from Supabase : its JWTs and API keys.
    Supabase,
}

impl Kind {
    /// In the order they are checked.
    const ALL: [Self; 6] = [Self::Database, Self::Custom, Self::Aws, Self::Google, Self::Azure, Self::Supabase];

    /// `generatorType` of a provider of this kind.
    const fn generator_type(self) -> &'static str {
        match self {
            Self::Database => "DB_TOKEN_GENERATOR",
            Self::Custom => "CUSTOM_TOKEN_GENERATOR",
            Self::Aws => "AWS",
            Self::Google => "GOOGLE",
            Self::Azure => "AZURE",
            Self::Supabase => "SUPABASE",
        }
    }

    /// The header its token comes in.
    const fn header(self) -> &'static str {
        match self {
            Self::Database => header::AUTHORIZATION_AM_USER,
            Self::Custom => header::AUTHORIZATION_CUSTOM,
            Self::Aws => header::AUTHORIZATION_AWS,
            Self::Google => header::AUTHORIZATION_GOOGLE,
            Self::Azure => header::AUTHORIZATION_AZURE,
            Self::Supabase => header::AUTHORIZATION_SUPABASE,
        }
    }

    /// Where its user goes in `auth` of the request.
    const fn auth(self) -> &'static str {
        match self {
            Self::Database => "authAMDB",
            Self::Custom => "authCustom",
            Self::Aws => "authAWS",
            Self::Google => "authGoogle",
            Self::Azure => "authAzure",
            Self::Supabase => "authSupabase",
        }
    }
}

/// Checks the tokens of the authentication providers the API asks for, and notes their users. `has_api_token`
/// says whether the request came with a valid token of an API user.
///
/// # Errors
///
/// Errors for the client : a token is missing or not valid (401), its user is not in the table (401), has no
/// groups (401) or groups which do not give access to the API (403).
pub(super) async fn check(
    app: &Arc<App>,
    request: &ApiRequest,
    am: &mut Common,
    has_api_token: bool,
) -> Outcome<Checked> {
    match users(app, request, am, has_api_token).await {
        Ok(()) => Ok(Checked::Allowed),
        Err(Thrown::NotDone(what)) => Ok(Checked::NotDone(what)),
        Err(thrown) => Err(thrown),
    }
}

async fn users(app: &Arc<App>, request: &ApiRequest, am: &mut Common, has_api_token: bool) -> Outcome<()> {
    let Some(admin) = am.user_id() else { return Ok(()) };
    let providers = app.find(collection::AUTH_PROVIDERS, doc! { "user": admin, "active": true }).await?;

    // Only an API which is open to tokens asks for the tokens of providers, and a list of providers which is
    // empty says : none, whatever the secret names (`getAuthTokenSharedInfoForAPI`).
    match am.api_settings.get("apiAccessType").filter(|kind| is_truthy(kind)) {
        None => {}
        Some(Bson::String(kind)) if kind == "TOKEN_ACCESS" => {}
        Some(_) => return Ok(()),
    }
    if matches!(am.api_settings.get("authProviders"), Some(Bson::Array(names)) if names.is_empty()) {
        return Ok(());
    }
    let keys = match &am.secret {
        Some(secret) => Some(app.keys_of_secret(secret)?),
        None => None,
    };
    let keys = keys.as_deref().and_then(|keys| keys.as_ref().ok());
    let has_secret = am.secret.is_some();
    // The providers the API names, else the ones the default secret of the account names.
    let of_api = named(Some(&am.api_settings), keys, has_secret);
    let common = keys.and_then(|keys| keys.get_document("common").ok());
    let of_secret = if has_secret { named(common, keys, has_secret) } else { Vec::new() };

    for kind in Kind::ALL {
        let mut asked = applied(&providers, &of_api, kind);
        if asked.is_empty() {
            asked = applied(&providers, &of_secret, kind);
        }
        if asked.is_empty() {
            continue;
        }
        let token = match request.headers.get(kind.header()) {
            None | Some(Bson::Null | Bson::Undefined) => "",
            Some(Bson::String(token)) => token.as_str(),
            Some(_) => return Err(Thrown::NotDone("header which is sent more than once")),
        };
        if token.is_empty() {
            let text = message_with("AM_00092", &[("name", kind.header())]);
            return Err(Thrown::unauthorized(text));
        }
        let invalid = || Thrown::unauthorized(message_with("AM_00093", &[("name", kind.header())]));

        if kind == Kind::Database {
            // A token made by the admin panel for testing works for the APIs of its own account only.
            let claims = access::claims_of(app, token).await?;
            let claims = claims.filter(|claims| !is_private(claims) || is_made_for(claims, admin));
            let Some(claims) = claims else { return Err(invalid()) };

            let (row, provider) = user_of_token(app, am, &asked, (token, &claims), admin).await?;
            let column = |name: &str| provider.get_str(name).ok().filter(|column| !column.is_empty());
            let value_of = |column: &str| row.as_document().and_then(|row| row.get(column)).cloned();
            let groups = match column("groupsColumn") {
                Some(groups) => groups_of(app, value_of(groups).as_ref(), admin).await?,
                None => Arc::from(Vec::new()),
            };
            let username = column("usernameColumn").and_then(value_of);
            am.auth.insert(kind.auth(), row);
            if !groups.is_empty() {
                allow(am, request, &groups, username.as_ref(), has_api_token)?;
            }
            continue;
        }

        // The token the process was started with stands for the test user of the provider. Any other token
        // has to be verified by its provider.
        if app.is_access_token(token) {
            let test_user = asked.first().and_then(|provider| provider.get("testObj")).filter(|user| is_truthy(user));
            let test_user = test_user.cloned().unwrap_or_else(|| Bson::Document(Document::new()));
            match test_user.as_document().filter(|user| is_private(user)) {
                // A test user which says that it is a token of the admin panel is one of its own account only, and
                // names no provider : nobody is noted.
                Some(user) if !is_made_for(user, admin) => return Err(invalid()),
                Some(_) => am.auth.insert(kind.auth(), Document::new()),
                None => am.auth.insert(kind.auth(), test_user),
            };
            continue;
        }
        // A token the providers refuse can still be the token the admin panel makes for testing.
        let verified = match super::outside_tokens::verify(app, &am.user, kind.generator_type(), token, &asked).await {
            Ok(verified) => verified,
            // Without a provider : the test user is none's.
            Err(refused) => match access::claims_of(app, token).await? {
                Some(claims) if is_private(&claims) => {
                    Some((Bson::Document((*claims).clone()), Arc::new(Document::new())))
                }
                _ => return Err(refused),
            },
        };
        let Some((mut decoded, provider)) = verified else { return Err(invalid()) };
        if let Some(said) = decoded.as_document().filter(|said| is_private(said)) {
            // The token of the admin panel stands for the test user of the provider, in its own account only.
            if !is_made_for(said, admin) {
                return Err(invalid());
            }
            let test_user = provider.get("testObj").filter(|user| is_truthy(user)).cloned();
            am.auth.insert(kind.auth(), test_user.unwrap_or_else(|| Bson::Document(Document::new())));
            continue;
        }
        let groups = groups_of_source(app, am, &provider, &mut decoded, admin).await?;
        let username_field = if kind == Kind::Custom { "usernameColumn" } else { "sourceFieldOfUniqueId" };
        let username = field(&provider, username_field)
            .and_then(|name| decoded.as_document().and_then(|said| said.get(name)).cloned());
        am.auth.insert(kind.auth(), decoded);
        if let Some(groups) = groups.filter(|groups| !groups.is_empty()) {
            allow(am, request, &groups, username.as_ref(), has_api_token)?;
        }
    }
    Ok(())
}

/// The groups of the user of a token of AWS, Google, Azure or of code of its own, when its provider reads them from
/// a table (`fillGroupsDataSourceInJWTObject`) : the row whose `targetFieldForUniqueId` is the value of
/// `sourceFieldOfUniqueId` of the token, put into the token as `groupsDataSource`, and the groups its `groupsColumn`
/// names. `None` for a provider without such a table.
///
/// # Errors
///
/// The table is not named whole, its user has no row or no group (401).
async fn groups_of_source(
    app: &Arc<App>,
    am: &Common,
    provider: &Document,
    decoded: &mut Bson,
    admin: ObjectId,
) -> Outcome<Option<Arc<[Arc<Document>]>>> {
    let Some(source) = provider.get("groupsDataSource").filter(|source| is_truthy(source)) else { return Ok(None) };
    let Some(unique) = field(provider, "sourceFieldOfUniqueId") else { return Ok(None) };
    let empty = Document::new();
    let source = source.as_document().unwrap_or(&empty);
    let named = |name: &str| field(source, name);
    let table = named("collection").or_else(|| named("table"));
    let (Some(instance), Some(database), Some(table), Some(target), Some(groups_column)) =
        (named("instance"), named("database"), table, named("targetFieldForUniqueId"), named("groupsColumn"))
    else {
        // An `Error`, as the Node.js backend writes it.
        let message = "When [groupsDataSource] is provides, all these authorization fields [instance, database, (collection or table), targetFieldForUniqueId, groupsColumn] are required.";
        return Err(Thrown::Errors(vec![doc! { "stack": format!("Error: {message}"), "message": message }]));
    };
    let value = decoded.as_document().and_then(|said| said.get(unique)).cloned().unwrap_or(Bson::Undefined);
    // `getSelectToSendInRequestFromAuthTokenAzure` : the column of the id, what the source selects, the groups.
    let mut select = doc! { target: 1 };
    match source.get("select") {
        Some(Bson::String(names)) => {
            for name in names.split(',') {
                select.insert(name.trim(), 1);
            }
        }
        Some(Bson::Document(names)) => select.extend(names.clone()),
        _ => {}
    }
    select.insert(groups_column, 1);
    let body = doc! { "find": { target: value }, "select": select, "limit": 1 };
    let plain = instance;
    let schema = app
        .find_one(collection::SCHEMAS, doc! { "instanceName": plain, "databaseName": database, "collectionName": table, "user": admin, "active": true })
        .await?;
    let api_path = am.user.get_str("apiPath").unwrap_or_default().to_owned();
    let names = deep::Table { api_path: &api_path, instance, database, collection: table };
    let internals = Internals { is_internal_api_call: true, skip_api_access_check: true, ..Internals::default() };
    let asked = deep::Asked { headers: Document::new(), body, with_schema: schema.is_some(), internals };
    let rows = deep::query_table(app, &names, asked).await?;
    let row = rows.into_iter().next();
    if let Bson::Document(said) = decoded {
        said.insert("groupsDataSource", row.clone().unwrap_or(Bson::Undefined));
    }
    let of_row = row.as_ref().and_then(Bson::as_document).and_then(|row| row.get(groups_column)).cloned();
    groups_of(app, of_row.as_ref(), admin).await.map(Some)
}

/// The names of the providers some settings ask for (`getAuthTokenInfoFromArray`) : a list of names, or the
/// path of such a list in the keys of the secret.
fn named(settings: Option<&Document>, keys: Option<&Document>, has_secret: bool) -> Vec<String> {
    let texts = |names: &[Bson]| names.iter().filter_map(Bson::as_str).map(str::to_owned).collect::<Vec<_>>();
    match settings.and_then(|settings| settings.get("authProviders")) {
        Some(Bson::Array(names)) => texts(names),
        Some(Bson::String(path)) if has_secret && !path.is_empty() => match keys.and_then(|keys| get_in(keys, path)) {
            Some(Bson::Array(names)) => texts(names),
            _ => Vec::new(),
        },
        Some(Bson::String(name)) => vec![name.clone()],
        _ => Vec::new(),
    }
}

/// The providers of one kind among the ones which are named (`getAuthItemFromArray`), in the order they are
/// named.
fn applied<'a>(providers: &'a [Arc<Document>], names: &[String], kind: Kind) -> Vec<&'a Arc<Document>> {
    names
        .iter()
        .filter_map(|name| {
            // The last provider with a name is the one the name stands for.
            let provider = providers.iter().rev().find(|provider| provider.get_str("name").ok() == Some(name))?;
            (provider.get_str("generatorType").ok() == Some(kind.generator_type())).then_some(provider)
        })
        .collect()
}

/// The providers of the users of tables some settings name, else the ones the default secret of the account names
/// (`getAuthTokenInfoForAPI` for `DB_TOKEN_GENERATOR`) : for the pages of the admin panel which try APIs.
pub(crate) fn database_providers<'a>(
    providers: &'a [Arc<Document>],
    settings: &Document,
    keys: Option<&Document>,
    has_secret: bool,
) -> Vec<&'a Arc<Document>> {
    let asked = applied(providers, &named(Some(settings), keys, has_secret), Kind::Database);
    if !asked.is_empty() || !has_secret {
        return asked;
    }
    let common = keys.and_then(|keys| keys.get_document("common").ok());
    applied(providers, &named(common, keys, has_secret), Kind::Database)
}

/// Whether a token was made by the admin panel, for testing (`isPrvTknReq`).
fn is_private(claims: &Document) -> bool {
    claims.get("isPrvTknReq").is_some_and(is_truthy)
}

/// Whether a token of the admin panel was made for this account (`isPrivateTokenOfAdminUser`). All accounts of
/// a server share the secret the tokens are signed with : without this, the test token of one account would
/// work on the APIs of every other one.
pub(crate) fn is_made_for(claims: &Document, admin: ObjectId) -> bool {
    claims.get("adminUserId").filter(|id| is_truthy(id)).is_some_and(|id| to_text(id) == admin.to_hex())
}

/// The value of a text field of a provider, when it says something.
pub(crate) fn field<'a>(provider: &'a Document, name: &str) -> Option<&'a str> {
    provider.get_str(name).ok().filter(|value| !value.is_empty())
}

/// Whether a claim of a token can be compared with a column of the table of the users (`isTokenValue`) : a text
/// or a number, the way a token made of a row holds it. A token of another kind has no such claim, and a list
/// or an object is never sent to the table.
pub(crate) fn is_token_value(value: Option<&Bson>) -> bool {
    match value {
        Some(Bson::String(text)) => !text.is_empty(),
        Some(Bson::Int32(_) | Bson::Int64(_) | Bson::Boolean(_)) => true,
        Some(Bson::Double(number)) => number.is_finite(),
        _ => false,
    }
}

/// Whether a token was made before the tokens of the users of a table named their provider and its account
/// (`isTokenWithoutGenerator`).
pub(crate) fn names_no_provider(claims: &Document) -> bool {
    let is_absent = |claim: &str| matches!(claims.get(claim), None | Some(Bson::Undefined));
    is_absent(PROVIDER_OF_TOKEN) && is_absent(ACCOUNT_OF_TOKEN)
}

/// Whether a token is a token of this provider of this account (`isTokenOfGenerator`). Only then the provider
/// reads its user, for a request and for a refresh.
///
/// Every token of a server is signed with the same secret, and a token of a user of a table is the row of that
/// user. So the token of an API user, or of another provider, used to be checked against any table with the
/// columns it happened to carry : a column it did not carry was left out of the check (the password too), and
/// a token without the column of the names asked the table for a name which is not there.
///
/// - The token names its provider and the account of it, and both are the ones asked for.
/// - It carries the name of its user, and the password when the provider keeps it in its tokens (no
///   `passwordChangedAtColumn`).
/// - A token made before tokens named their account names its provider in `name`. It is taken until it expires
///   when it carries the password, which is compared with the table : that proves what a login proves. Without
///   one nothing in it tells the table of one account from the table of another : it is refused, and its user
///   logs in again.
pub(crate) fn is_token_of(claims: &Document, provider: &Document, admin: ObjectId) -> bool {
    let Some(name) = field(provider, "name") else { return false };
    let said = |column: &str| field(provider, column).and_then(|column| claims.get(column));
    if !is_token_value(said("usernameColumn")) {
        return false;
    }
    let has_password = is_token_value(said("passwordColumn"));
    if field(provider, "passwordChangedAtColumn").is_none() && !has_password {
        return false;
    }
    let says = |claim: &str, text: &str| matches!(claims.get(claim), Some(Bson::String(said)) if said == text);
    if names_no_provider(claims) {
        return has_password && says("name", name);
    }
    says(PROVIDER_OF_TOKEN, name) && says(ACCOUNT_OF_TOKEN, &admin.to_hex())
}

/// Whether a token names this provider and another account (`isTokenOfGeneratorOfAnotherAdminUser`, without the
/// setting of the root user). A token made before tokens named their account is not such a token.
fn is_of_another_account(claims: &Document, provider: &Document, admin: ObjectId) -> bool {
    let Some(name) = field(provider, "name") else { return false };
    if !matches!(claims.get(PROVIDER_OF_TOKEN), Some(Bson::String(said)) if said == name) {
        return false;
    }
    matches!(claims.get(ACCOUNT_OF_TOKEN), Some(Bson::String(account)) if !account.is_empty() && *account != admin.to_hex())
}

/// The setting of the root user "Allow API Maker User's Token Across Admin Users"
/// (`isApiUserTokenAllowedAcrossAdminUsers`).
pub(crate) async fn allows_tokens_across_accounts(app: &App) -> Outcome<bool> {
    let settings = app.find_one(collection::ROOT_USER_SETTINGS, doc! { "active": true }).await?;
    Ok(settings.is_some_and(|settings| settings.get("allowApiUserTokenAcrossAdminUsers").is_some_and(is_truthy)))
}

/// The users whose password never changed : the ones whose column of the moment of the change is empty. A token
/// of a provider with such a column which carries no moment was made while the column of its user was empty, and
/// stands for that user for as long as it stays empty. The column the token did not carry is not part of what
/// the table is asked, so such a token used to stand after the first change of the password.
fn never_changed(rows: Vec<Bson>, column: &str) -> Vec<Bson> {
    let is_empty = |row: &Bson| match row.as_document().and_then(|row| row.get(column)) {
        None | Some(Bson::Null | Bson::Undefined) => true,
        Some(Bson::String(text)) => text.is_empty(),
        Some(_) => false,
    };
    rows.into_iter().filter(is_empty).collect()
}

/// A value for a place of a message : nothing for what is not there.
fn shown(value: Option<&Bson>) -> Bson {
    match value {
        None | Some(Bson::Null | Bson::Undefined) => Bson::String(String::new()),
        Some(value) => value.clone(),
    }
}

/// An account whose table of users is read : its id, its path and its secret.
#[derive(Clone, Copy)]
struct Account<'a> {
    admin: ObjectId,
    api_path: &'a str,
    secret: Option<&'a Arc<Document>>,
}

/// What every read of the users of a token shares : the secret the tokens are signed with, and whether what was
/// read may be kept (only while the changes other processes make are heard).
#[derive(Clone, Copy)]
struct Reading<'a> {
    jwt_secret: Option<&'a str>,
    hears_changes: bool,
}

/// What a token says about its user, as its provider reads the table with it (`getLoginConditionOfToken`) : the
/// name, and the password and the moment it changed when the token carries them.
fn login_of(claims: &Document, provider: &Document) -> Document {
    let mut login = Document::new();
    if let Some(username) = field(provider, "usernameColumn") {
        login.insert(username, claims.get(username).cloned().unwrap_or(Bson::Undefined));
    }
    for column in ["passwordColumn", "passwordChangedAtColumn"].into_iter().filter_map(|name| field(provider, name)) {
        if let Some(value) = claims.get(column).filter(|value| is_token_value(Some(value))) {
            login.insert(column, value.clone());
        }
    }
    login
}

/// The users of the table of a provider of an account the columns of `login` find, kept for a short while by what
/// was asked ([`db_tokens`]).
async fn users_of(
    app: &Arc<App>,
    account: Account<'_>,
    provider: &Arc<Document>,
    login: Document,
    private: bool,
    reading: Reading<'_>,
) -> Outcome<db_tokens::Rows> {
    let admin_hex = account.admin.to_hex();
    let secret =
        account.secret.and_then(|secret| secret.get_object_id("_id").ok()).map(ObjectId::to_hex).unwrap_or_default();
    let instance = field(provider, "instance").unwrap_or_default();
    let table = field(provider, "collection").or_else(|| field(provider, "table")).unwrap_or_default();
    let key = db_tokens::table_key(&admin_hex, instance, table).filter(|_| reading.hears_changes).and_then(|table| {
        let id = provider.get_object_id("_id").ok()?.to_hex();
        let lookup = Lookup {
            user: &admin_hex,
            api_path: account.api_path,
            secret: &secret,
            provider: &id,
            login: &login,
            is_private: private,
        };
        Some(Key { table, lookup: db_tokens::lookup_key(&lookup) })
    });
    let asked_of_table = Read {
        provider: Arc::clone(provider),
        api_path: account.api_path.to_owned(),
        admin: account.admin,
        login,
        private,
        jwt_secret: reading.jwt_secret.map(str::to_owned),
        most: app.settings.am.maximum_test_user_count,
        plain: false,
        source: Source::Token,
        secret: account.secret.cloned(),
        many: false,
    };
    let app_of_read = Arc::clone(app);
    app.db_tokens.users(key, move || read(app_of_read, asked_of_table)).await
}

/// The users a token of a provider of another account stands for in the table of this account
/// (`getUsersOfTokenOfAnotherAdminUser`), on the terms the token of an API user is taken across accounts :
///
/// - The token still stands in its own account : the provider of its name is there and in use, and finds its user
///   the way every request of that account does. A password changed there, or a user removed there, ends the token
///   in every account.
/// - The table of this account has a user of that name, with the same password ([`same_password`]). The token only
///   proves who its user is : the user of the request is the row of this account, with the groups this account
///   gives it.
///
/// A column of the token alone is never enough : whoever manages the other account decides what its tokens say, so
/// the password is read from the two tables, never from the token.
async fn users_of_another_account(
    app: &Arc<App>,
    claims: &Document,
    provider: &Arc<Document>,
    here: Account<'_>,
    reading: Reading<'_>,
) -> Outcome<Vec<Bson>> {
    let none = || Ok(Vec::new());
    let (Some(name), Some(username)) = (field(provider, "name"), field(provider, "usernameColumn")) else {
        return none();
    };
    let Some(there_id) = claims.get_str(ACCOUNT_OF_TOKEN).ok().and_then(|id| ObjectId::parse_str(id).ok()) else {
        return none();
    };
    let Some(there_user) = app.find_one(collection::USERS, doc! { "_id": there_id, "active": true }).await? else {
        return none();
    };
    let found =
        app.find_one(collection::AUTH_PROVIDERS, doc! { "name": name, "user": there_id, "active": true }).await?;
    let Some(there_provider) =
        found.filter(|found| found.get_str("generatorType").ok() == Some(Kind::Database.generator_type()))
    else {
        return none();
    };
    if !is_token_of(claims, &there_provider, there_id) {
        return none();
    }
    let Some(there_username) = field(&there_provider, "usernameColumn") else { return none() };
    let there_secret = super::context::default_secret(app, there_id).await?;
    let there = Account {
        admin: there_id,
        api_path: there_user.get_str("apiPath").unwrap_or_default(),
        secret: there_secret.as_ref(),
    };

    let of_token = users_of(app, there, &there_provider, login_of(claims, &there_provider), false, reading).await?;
    let [of_token] = of_token.as_slice() else { return none() };
    // The user of that name in the table of this account, read by its name alone (as a token of the admin panel
    // reads it) : its password is compared with the one the other table has, never with what the token says.
    let by_name = doc! { username: claims.get(there_username).cloned().unwrap_or(Bson::Undefined) };
    let users = users_of(app, here, provider, by_name, true, reading).await?;
    let [user] = users.as_slice() else { return none() };

    let one = UserOfTable { account: there, provider: &there_provider, row: of_token };
    let other = UserOfTable { account: here, provider, row: user };
    Ok(if same_password(app, one, other).await { vec![user.clone()] } else { Vec::new() })
}

/// [`users_of_another_account`] for the provider `id` of the account `admin`, as the server reads it for the agent of a
/// sandbox of that account ([`across`]) : the provider is read among the ones of the account only, and what
/// [`user_of_token`] asks of the token and of the provider before it reads another account is asked again here.
pub(super) async fn users_for_a_sandbox(
    app: &Arc<App>,
    claims: &Document,
    admin: ObjectId,
    id: ObjectId,
) -> Outcome<Vec<Bson>> {
    let found = app.find_one(collection::AUTH_PROVIDERS, doc! { "_id": id, "user": admin, "active": true }).await?;
    let Some(provider) =
        found.filter(|found| found.get_str("generatorType").ok() == Some(Kind::Database.generator_type()))
    else {
        return Ok(Vec::new());
    };
    if is_private(claims)
        || !is_of_another_account(claims, &provider, admin)
        || !allows_tokens_across_accounts(app).await?
    {
        return Ok(Vec::new());
    }
    let Some(person) = app.find_one(collection::USERS, doc! { "_id": admin }).await? else { return Ok(Vec::new()) };
    let secret = super::context::default_secret(app, admin).await?;
    let here = Account { admin, api_path: person.get_str("apiPath").unwrap_or_default(), secret: secret.as_ref() };
    let jwt_secret = access::jwt_secret(app).await?;
    let reading = Reading { jwt_secret: jwt_secret.as_deref(), hears_changes: app.meta.cache().is_enabled() };
    users_of_another_account(app, claims, &provider, here, reading).await
}

/// A user of the table of a provider of an account.
#[derive(Clone, Copy)]
struct UserOfTable<'a> {
    account: Account<'a>,
    provider: &'a Document,
    row: &'a Bson,
}

/// The password of a user as it can be compared : readable (as it is stored, or decrypted), or its hash.
#[derive(Debug, Clone, PartialEq)]
struct Password {
    value: String,
    /// How the table hashes its passwords (`conversions.hashing` of the column), for a password which is a hash.
    hashing: Option<Bson>,
    is_hash: bool,
}

/// Whether the tables of two accounts keep the same password for a user (`isSamePasswordOfDatabaseUsers`). A
/// password which can not be read, decrypted or hashed is not the same : what went wrong is logged.
async fn same_password(app: &App, one: UserOfTable<'_>, other: UserOfTable<'_>) -> bool {
    let compared = async {
        let (first_keys, second_keys) = (
            one.account.secret.map(|secret| app.keys_of_secret(secret)),
            other.account.secret.map(|secret| app.keys_of_secret(secret)),
        );
        let (first_secret, second_secret) = (Secret::of(first_keys.as_ref()), Secret::of(second_keys.as_ref()));
        let first = password_as_kept(conversions_of(app, one).await?.as_ref(), stored_password(one), first_secret)?;
        let second =
            password_as_kept(conversions_of(app, other).await?.as_ref(), stored_password(other), second_secret)?;
        match (first, second) {
            (Some(first), Some(second)) => are_same((&first, first_secret), (&second, second_secret)),
            // A user without a password never matches.
            _ => Ok(false),
        }
    };
    compared.await.unwrap_or_else(|thrown: Thrown| {
        tracing::error!(?thrown, "the passwords of the users of two accounts could not be compared");
        false
    })
}

/// What the table of a provider has in the column of the password of a user.
fn stored_password<'a>(of: UserOfTable<'a>) -> Option<&'a Bson> {
    let column = field(of.provider, "passwordColumn")?;
    of.row.as_document().and_then(|row| row.get(column))
}

/// What the schema of the table of a provider says about how its passwords are stored (`conversions` of the
/// column) : nothing for a table without a schema, or a column the schema does not convert.
async fn conversions_of(app: &App, of: UserOfTable<'_>) -> Outcome<Option<Document>> {
    let Some(column) = field(of.provider, "passwordColumn") else { return Ok(None) };
    let instance = field(of.provider, "instance").unwrap_or_default();
    let table = field(of.provider, "collection").or_else(|| field(of.provider, "table")).unwrap_or_default();
    let database = field(of.provider, "database").unwrap_or_default();
    let schema = app
        .find_one(collection::SCHEMAS, doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": of.account.admin, "active": true })
        .await?;
    Ok(schema
        .as_deref()
        .and_then(|schema| {
            schema.get_document("properties").ok()?.get_document(column).ok()?.get_document("conversions").ok()
        })
        .cloned())
}

/// A text encrypted, decrypted or hashed with the secret of an account, as the schema of its column says
/// (`conversion`). What the secret lacks for it is an error which names the messages of what it lacks.
fn secured(secret: Secret<'_>, work: Work, to_user: bool, conversion: Option<&Bson>, value: Bson) -> Outcome<Bson> {
    to_row::crypt(work, to_user, conversion, Some(secret), value).map_err(|not_secured| match not_secured {
        NotSecured::Thrown(thrown) => thrown,
        NotSecured::Wrong(wrong) => {
            Thrown::exception(wrong.into_iter().map(|(id, _)| id).collect::<Vec<_>>().join(", "))
        }
    })
}

/// The password a table keeps for a user as it can be compared (`getPasswordOfDatabaseUser`) : nothing for a user
/// without one. `conversions` is what the schema says of the column, `secret` the secret of the account of the
/// table.
fn password_as_kept(
    conversions: Option<&Document>,
    stored: Option<&Bson>,
    secret: Secret<'_>,
) -> Outcome<Option<Password>> {
    let stored = match stored {
        None | Some(Bson::Null | Bson::Undefined) => return Ok(None),
        Some(Bson::String(text)) if text.is_empty() => return Ok(None),
        Some(stored) => stored,
    };
    let converts = |name: &str| conversions.and_then(|conversions| conversions.get(name)).filter(|how| is_truthy(how));
    if converts("encryption").is_some() {
        let decrypted = secured(
            secret,
            Work::Decrypt,
            true,
            conversions.and_then(|conversions| conversions.get("decryption")),
            stored.clone(),
        )?;
        return Ok(match decrypted {
            Bson::Null | Bson::Undefined => None,
            Bson::String(text) if text.is_empty() => None,
            decrypted => Some(Password { value: to_text(&decrypted), hashing: None, is_hash: false }),
        });
    }
    if let Some(hashing) = converts("hashing") {
        return Ok(Some(Password { value: to_text(stored), hashing: Some(hashing.clone()), is_hash: true }));
    }
    Ok(Some(Password { value: to_text(stored), hashing: None, is_hash: false }))
}

/// Whether two passwords, each with the secret of its account, are the same password.
///
/// A password which can be read is compared as it is : a plain column, and an encrypted one once it is decrypted
/// with the secret of its own account. A hash can not be read : two hashes are compared as the tables keep them,
/// and a password which can be read is hashed the way the other table hashes its passwords, as a login does.
fn are_same(first: (&Password, Secret<'_>), second: (&Password, Secret<'_>)) -> Outcome<bool> {
    if first.0.is_hash == second.0.is_hash {
        return Ok(first.0.value == second.0.value);
    }
    let ((hashed, secret), (readable, _)) = if first.0.is_hash { (first, second) } else { (second, first) };
    let made = secured(secret, Work::Hash, false, hashed.hashing.as_ref(), Bson::String(readable.value.clone()))?;
    Ok(to_text(&made) == hashed.value)
}

/// The user a token of a user of a table stands for, with the provider whose table it was found in
/// (`getUsersFromToken`). `token` : the token and its claims (the agent of a sandbox hands the token to its server,
/// for a token of another account : [`across`]).
async fn user_of_token<'a>(
    app: &Arc<App>,
    am: &Common,
    asked: &[&'a Arc<Document>],
    (token, claims): (&str, &Document),
    admin: ObjectId,
) -> Outcome<(Bson, &'a Arc<Document>)> {
    let private = is_private(claims);

    let api_path = am.user.get_str("apiPath").unwrap_or_default();
    let jwt_secret = access::jwt_secret(app).await?;
    // While the changes other processes make can not be heard, nothing is kept.
    let hears_changes = app.meta.cache().is_enabled();

    let here = Account { admin, api_path, secret: am.secret.as_ref() };
    let reading = Reading { jwt_secret: jwt_secret.as_deref(), hears_changes };

    // The providers this token is a token of : the only ones which read its user.
    let mut of_token = Vec::new();
    for provider in asked {
        // A token of the admin panel names a user of the table of any provider. Every other token is the token
        // of one provider of this account, or of the provider of that name of another account when a setting of the
        // root user allows tokens across accounts.
        let mut of_another_account = false;
        if private {
            if !is_token_value(claims.get("_id")) {
                continue;
            }
        } else if !is_token_of(claims, provider, admin) {
            if !(is_of_another_account(claims, provider, admin) && allows_tokens_across_accounts(app).await?) {
                continue;
            }
            of_another_account = true;
        }
        of_token.push(*provider);
        let Some(username) = field(provider, "usernameColumn") else {
            return Err(Thrown::NotDone("token generator without a column of user names"));
        };
        let rows = if of_another_account {
            match across::agent_of_a_sandbox(app) {
                // The agent of a sandbox does not read the other account : its server does.
                Some(agent) => Arc::new(across::users_of_table(agent, token, provider).await?),
                None => Arc::new(users_of_another_account(app, claims, provider, here, reading).await?),
            }
        } else {
            // What the token says about its user : the columns the user is found with.
            let login = if private {
                doc! { username: claims.get("_id").cloned().unwrap_or(Bson::Undefined) }
            } else {
                login_of(claims, provider)
            };
            users_of(app, here, provider, login, private, reading).await?
        };
        if let Some(row) = rows.first() {
            return Ok((row.clone(), provider));
        }
    }

    // A token of none of the providers asked for : of an API user, of another provider or of another account.
    // No table was read for it.
    if of_token.is_empty() {
        let text = message_with("AM_00093", &[("name", header::AUTHORIZATION_AM_USER)]);
        return Err(Thrown::unauthorized(text));
    }
    // No table has the user : every provider of the token says so.
    let errors = of_token.iter().map(|provider| {
        let text = message(
            "AM_00094",
            &[
                ("instanceName", &shown(provider.get("instance"))),
                ("databaseName", &shown(provider.get("database"))),
                // `collection` and `table` are synonyms in a provider : the one it gives names the table
                (
                    "collectionName",
                    &shown(field(provider, "collection").or_else(|| field(provider, "table")).map(Bson::from).as_ref()),
                ),
            ],
        );
        doc! { "code": status::UNAUTHORIZED, "message": text }
    });
    Err(Thrown::Errors(errors.collect()))
}

/// The header the token of a kind of provider comes in (`authProviderTokenKeyMap`), by its `generatorType`.
pub(crate) fn header_of_type(generator_type: &str) -> Option<&'static str> {
    Kind::ALL.into_iter().find(|kind| kind.generator_type() == generator_type).map(Kind::header)
}

/// Where the user of a kind of provider goes in `auth` (`authAMDB`, `authAWS`, …), by its `generatorType`.
pub(crate) fn auth_of_type(generator_type: &str) -> Option<&'static str> {
    Kind::ALL.into_iter().find(|kind| kind.generator_type() == generator_type).map(Kind::auth)
}

/// The providers of a kind among the ones which are named (`getAuthItemFromArray`), by its `generatorType`.
pub(crate) fn applied_of_type<'a>(
    providers: &'a [Arc<Document>],
    names: &[String],
    generator_type: &str,
) -> Vec<&'a Arc<Document>> {
    match Kind::ALL.into_iter().find(|kind| kind.generator_type() == generator_type) {
        Some(kind) => applied(providers, names, kind),
        None => Vec::new(),
    }
}

/// The user a token of a user of a table stands for on a connection of web socket events, with its provider
/// (`getUsersFromToken` without a request) : the default secret of the account is the one `am` carries.
///
/// # Errors
///
/// The errors for the client : the token is not one of these providers (401), no table has its user (401).
pub(crate) async fn socket_user_of_token(
    app: &Arc<App>,
    am: &Common,
    asked: &[&Arc<Document>],
    (token, claims): (&str, &Document),
    admin: ObjectId,
) -> Outcome<(Bson, Arc<Document>)> {
    // A token made by the admin panel for testing works for its own account only.
    if is_private(claims) && !is_made_for(claims, admin) {
        let text = message_with("AM_00093", &[("name", header::AUTHORIZATION_AM_USER)]);
        return Err(Thrown::unauthorized(text));
    }
    let (row, provider) = user_of_token(app, am, asked, (token, claims), admin).await?;
    Ok((row, Arc::clone(provider)))
}

/// The token of a provider of AWS, Google, Azure or with code of its own, checked by the providers of its kind of
/// the account (`TokenValidationUtils.validateToken`) : what the token says, with the provider which took it.
///
/// # Errors
///
/// What the check threw.
pub(crate) async fn verify_token(
    app: &Arc<App>,
    user: &Arc<Document>,
    generator_type: &str,
    token: &str,
    providers: &[Arc<Document>],
) -> Outcome<Option<(Bson, Arc<Document>)>> {
    let providers: Vec<&Arc<Document>> = providers.iter().collect();
    super::outside_tokens::verify(app, user, generator_type, token, &providers).await
}

/// When a token [`verify_token`] found right ends, in seconds since 1970 : the moment from which the check of its
/// kind refuses it. `None` for a token which says no end.
pub(crate) fn end_of_token(generator_type: &str, decoded: &Bson, provider: &Document) -> Option<f64> {
    super::outside_tokens::ends(generator_type, decoded, provider)
}

/// Why the users of the table of a provider are looked up (`EGetTokenSource`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// A request came with a token : the user it stands for is looked up.
    Token,
    /// A user logs in with its name and its password.
    NewToken,
    /// A user asks for new tokens with its refresh token.
    RefreshToken,
}

/// What is read from the table of a provider, for one token or one login.
pub(crate) struct Read {
    pub provider: Arc<Document>,
    pub api_path: String,
    pub admin: ObjectId,
    /// The columns the user is found with.
    pub login: Document,
    pub private: bool,
    pub jwt_secret: Option<String>,
    /// The most rows which are read, unless the provider says how many.
    pub most: u64,
    /// The password among the columns is the password itself, as its user typed it (or as a refresh token of
    /// a table with hashed passwords carries it) : not what a token keeps in its place.
    pub plain: bool,
    pub source: Source,
    /// The secret of the account : passwords which are stored encrypted or hashed are read and made with it.
    pub secret: Option<Arc<Document>>,
    /// Several users are wanted, not the one of a token or a login : the users an API can be tried as. More than
    /// one is then no error (`throwErrorOnMultipleUsersFound` false in the Node.js backend).
    pub many: bool,
}

/// When a password was changed, as a text (`getStringFromDateOrString`) : an empty text for nothing, and nothing
/// for what is neither a date nor a text.
fn changed_text(value: Option<&Bson>) -> Option<String> {
    match value {
        Some(Bson::DateTime(date)) => Some(iso_string(date.timestamp_millis()).unwrap_or_default()),
        Some(Bson::String(text)) => Some(text.clone()),
        Some(value) if is_truthy(value) => None,
        _ => Some(String::new()),
    }
}

/// The users of the table of a provider a token can stand for, or a login is for
/// (`getUsersForAuthenticationOfAMDB`) : none, or one. They are read by the query API of the table, like any
/// caller would read them.
pub(crate) async fn read(app: Arc<App>, asked: Read) -> Outcome<Vec<Bson>> {
    let Read { provider, api_path, admin, login, private, jwt_secret, most, plain, source, secret, many } = asked;
    let table = field(&provider, "collection").or_else(|| field(&provider, "table"));
    let (Some(instance), Some(database), Some(table)) =
        (field(&provider, "instance"), field(&provider, "database"), table)
    else {
        return Ok(Vec::new());
    };
    let schema = app
        .find_one(
            collection::SCHEMAS,
            doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": admin, "active": true },
        )
        .await?;

    let password_column = field(&provider, "passwordColumn");
    let changed_column = field(&provider, "passwordChangedAtColumn");
    let mut body = users_query(&provider, &login, most);
    let password_of_login = password_column.and_then(|column| login.get(column));
    let fingerprint_of_login =
        password_of_login.and_then(Bson::as_str).filter(|text| text.starts_with(FINGERPRINT_PREFIX));
    // What the schema says about how the passwords are stored : encrypted, hashed, or as they are.
    let conversions = schema.as_deref().and_then(|schema| {
        let property =
            password_column.and_then(|column| schema.get_document("properties").ok()?.get_document(column).ok());
        property.and_then(|property| property.get_document("conversions").ok())
    });
    let converts = |name: &str| conversions.and_then(|conversions| conversions.get(name)).filter(|how| is_truthy(how));
    let (is_encrypted, is_hashed) = (converts("encryption").is_some(), converts("hashing").is_some());
    // A token holds the fingerprint of the password, not the password. Never for a login : its password comes
    // from the caller, and a fingerprint read out of a token would log in without the password.
    let compares_fingerprints = !private && source != Source::NewToken && fingerprint_of_login.is_some();
    if (compares_fingerprints || is_encrypted || is_hashed)
        && let (Some(column), Ok(find)) = (password_column, body.get_document_mut("find"))
    {
        // The user is read without the password : what the table has is compared here.
        find.remove(column);
    }

    let names = deep::Table { api_path: &api_path, instance, database, collection: table };
    let internals = Internals {
        is_internal_api_call: true,
        skip_hook_execution: true,
        skip_api_access_check: true,
        ..Internals::default()
    };
    let asked = deep::Asked { headers: Document::new(), body, with_schema: schema.is_some(), internals };
    let rows = deep::query_table(&app, &names, asked).await?;
    // The users an API can be tried as : every user the lookup found, as the table answered them
    if many {
        return Ok(rows);
    }
    let too_many = || {
        let column = shown(provider.get("usernameColumn"));
        Thrown::bad_request(message("AM_00105", &[("value", &column)]))
    };

    if let (true, Some(of_login), Some(column)) = (compares_fingerprints, fingerprint_of_login, password_column) {
        // A password which changed since the token was made has another fingerprint.
        let secret = jwt_secret.ok_or_else(|| Thrown::exception("Unable to find the JWT secret of API users."))?;
        let mut kept = Vec::with_capacity(rows.len());
        for row in rows {
            let stored = row.as_document().and_then(|row| row.get(column));
            if fingerprint(&secret, stored)?.as_deref() == Some(of_login) {
                kept.push(row);
            }
        }
        return if kept.len() > 1 { Err(too_many()) } else { Ok(kept) };
    }
    let Some(column) = password_column.filter(|_| is_encrypted || is_hashed) else {
        // The passwords are stored as they are. A token without the moment its password changed is the token of
        // a user whose password never changed (the columns which are encrypted or hashed compare the two moments
        // below).
        let rows = match changed_column {
            Some(changed) if !private && source != Source::NewToken && !is_token_value(login.get(changed)) => {
                never_changed(rows, changed)
            }
            _ => rows,
        };
        return if rows.len() > 1 { Err(too_many()) } else { Ok(rows) };
    };

    // The passwords are stored encrypted or hashed : the one user the other columns find is compared here.
    match rows.len() {
        0 => return Ok(rows),
        1 => {}
        _ => return Err(too_many()),
    }
    if private {
        return Ok(rows);
    }
    let of_row = |name: &str| rows[0].as_document().and_then(|row| row.get(name));
    if let Some(changed) = changed_column
        && !plain
    {
        // A token without a password : it stands for its user for as long as the password did not change.
        if changed_text(of_row(changed)) == changed_text(login.get(changed)) {
            return Ok(rows);
        }
        let column = shown(provider.get("usernameColumn"));
        return Err(Thrown::bad_request(message("AM_00115", &[("value", &column)])));
    }

    let keys = secret.as_ref().map(|secret| app.keys_of_secret(secret));
    let secret = Secret::of(keys.as_ref());
    let secured = |work: Work, to_user: bool, how: &str, value: Option<&Bson>| -> Outcome<Bson> {
        let conversion = conversions.and_then(|conversions| conversions.get(how));
        match to_row::crypt(work, to_user, conversion, Some(secret), value.cloned().unwrap_or(Bson::Undefined)) {
            Ok(made) => Ok(made),
            Err(NotSecured::Thrown(thrown)) => Err(thrown),
            Err(NotSecured::Wrong(wrong)) => {
                let field = Bson::String(column.to_owned());
                let errors = wrong.into_iter().map(|(id, algorithm)| {
                    let algorithm = algorithm.map_or(Bson::Undefined, Bson::String);
                    let text = message(id, &[("field", &field), ("algorithm", &algorithm)]);
                    doc! { "type": "invalidValue", "field": column, "message": text, "code": status::BAD_REQUEST }
                });
                Err(Thrown::Errors(errors.collect()))
            }
        }
    };
    let stored = of_row(column);
    let given = login.get(column);
    let stored_plain =
        if is_encrypted { secured(Work::Decrypt, true, "decryption", stored)? } else { Bson::String(String::new()) };
    let is_the_user = if plain {
        match given.filter(|given| is_truthy(given)) {
            Some(given) if is_encrypted => strict_equals(&stored_plain, given),
            // A login is compared by the hash of what was typed, a refresh token carries the hash itself.
            Some(given) => match source {
                Source::NewToken => {
                    let hashed = secured(Work::Hash, false, "hashing", Some(given))?;
                    stored.is_some_and(|stored| strict_equals(&hashed, stored))
                }
                Source::RefreshToken => stored.is_some_and(|stored| strict_equals(given, stored)),
                Source::Token => false,
            },
            // Without a password : the moment the password was changed says whether it is still the same.
            None => {
                let changed = changed_column.unwrap_or("undefined");
                changed_text(of_row(changed)) == changed_text(login.get(changed))
            }
        }
    } else if is_encrypted {
        let given_plain = secured(Work::Decrypt, true, "decryption", given)?;
        is_truthy(&stored_plain) && strict_equals(&stored_plain, &given_plain)
    } else {
        // Hashed : a hash is not taken back, the two hashes are compared.
        match (stored.filter(|stored| is_truthy(stored)), given) {
            (Some(stored), Some(given)) => strict_equals(stored, given),
            _ => false,
        }
    };
    Ok(if is_the_user { rows } else { Vec::new() })
}

/// The body for the query API of the table of a provider : the users the columns of a token match, with the
/// columns the provider asks for.
pub(crate) fn users_query(provider: &Document, login: &Document, most: u64) -> Document {
    let mut find = provider.get_document("condition").cloned().unwrap_or_default();
    for (column, value) in login {
        find.insert(column, value.clone());
    }

    // `getSelectToSendInRequestFromAuthTokenAMDB`
    let mut select = Document::new();
    if let Some(column) = field(provider, "usernameColumn") {
        select.insert(column, 1);
    }
    match provider.get("select") {
        Some(Bson::String(columns)) => {
            for column in columns.split(',') {
                select.insert(column.trim(), 1);
            }
        }
        Some(Bson::Document(columns)) => select.extend(columns.clone()),
        Some(Bson::Array(columns)) => {
            for (index, column) in columns.iter().enumerate() {
                select.insert(index.to_string(), column.clone());
            }
        }
        _ => {}
    }
    for column in ["passwordColumn", "passwordChangedAtColumn", "groupsColumn"] {
        if let Some(column) = field(provider, column) {
            select.insert(column, 1);
        }
    }

    // `getSortToSendInRequest`
    let mut sort = Document::new();
    match provider.get("sortUsersForTesting") {
        Some(Bson::String(columns)) => {
            for column in columns.split(',').map(str::trim) {
                sort.insert(column, if column.starts_with('-') { -1 } else { 1 });
            }
        }
        Some(Bson::Document(columns)) => sort.extend(columns.clone()),
        Some(Bson::Array(columns)) => {
            for (index, column) in columns.iter().enumerate() {
                sort.insert(index.to_string(), column.clone());
            }
        }
        _ => {}
    }

    let limit = provider.get("countOfUsersForTesting").filter(|count| is_truthy(count)).cloned();
    let limit = limit.unwrap_or_else(|| i64::try_from(most).map_or(Bson::Int64(i64::MAX), Bson::Int64));
    doc! { "find": find, "select": select, "sort": sort, "limit": limit }
}

/// The fingerprint of a password as its table has it (`getPasswordFingerprintForToken`) : nothing for no
/// password. The key is the secret the tokens are signed with, which never leaves the server.
pub(crate) fn fingerprint(secret: &str, stored: Option<&Bson>) -> Outcome<Option<String>> {
    let stored = match stored {
        None | Some(Bson::Null | Bson::Undefined) => return Ok(None),
        Some(Bson::String(text)) if text.is_empty() => return Ok(None),
        Some(
            stored @ (Bson::String(_)
            | Bson::Int32(_)
            | Bson::Int64(_)
            | Bson::Double(_)
            | Bson::Boolean(_)
            | Bson::ObjectId(_)),
        ) => to_text(stored),
        // What JavaScript writes for other values (a date in the time zone of the process) is not written here.
        Some(_) => return Err(Thrown::NotDone("password column which is no text")),
    };
    let text = format!("am-db-token-password:{stored}");
    Ok(Some(format!("{FINGERPRINT_PREFIX}{}", am_crypto::hash::hmac_sha256_hex(secret.as_bytes(), text.as_bytes()))))
}

/// The groups the column of a user names (`getGroupsDataFromGroupsColumnDBValue`) : none for `*`, which says
/// that the user may call every API.
async fn groups_of(app: &App, value: Option<&Bson>, admin: ObjectId) -> Outcome<Arc<[Arc<Document>]>> {
    let names: Vec<Bson> = match value {
        Some(Bson::String(all)) if all == "*" => return Ok(Arc::from(Vec::new())),
        Some(Bson::Array(names)) => names.clone(),
        Some(Bson::String(names)) if !names.is_empty() => {
            names.split(',').map(|name| Bson::String(name.trim().to_owned())).collect()
        }
        _ => Vec::new(),
    };
    let groups = if names.is_empty() {
        Arc::from(Vec::new())
    } else {
        app.find(collection::GROUPS, doc! { "name": { "$in": names }, "user": admin }).await?
    };
    // A user without a group is refused.
    if groups.is_empty() {
        return Err(Thrown::unauthorized(message("AM_00109", &[])));
    }
    Ok(groups)
}

/// The groups of the user of a provider have to give access to the API, like the ones of the API user
/// (`validateAuthorizationAMAndCheckAPIAccess`).
fn allow(
    am: &mut Common,
    request: &ApiRequest,
    groups: &[Arc<Document>],
    username: Option<&Bson>,
    has_api_token: bool,
) -> Outcome<()> {
    if am.api_user.is_some() && access::has_api_access(am, groups) {
        return Ok(());
    }
    if has_api_token {
        let (url, name) = (Bson::String(request.url.clone()), shown(username));
        let text = message("AM_00034", &[("url", &url), ("name", &name), ("username", &name)]);
        return Err(Thrown::forbidden(text));
    }
    Err(Thrown::unauthorized(message("AM_00035", &[])))
}

/// A visitor of an SSR website : who a token says it is, read as the APIs read it (`crate::ssr`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Visitor {
    /// The kind of the token : `db`, `custom`, `aws`, `google`, `azure`.
    pub(crate) kind: &'static str,
    /// The provider which made or verified the token.
    pub(crate) provider: String,
    /// The user : its row for a user of a table (its password taken away), what the token says for the others.
    pub(crate) user: Bson,
    /// The names of its groups : the column of groups of its provider, or of the table its groups are read from.
    pub(crate) groups: Vec<String>,
    /// What the token says.
    pub(crate) claims: Bson,
}

/// The kind of a token of a visitor, by the word a website keeps it under.
pub(crate) fn kind_of_word(word: &str) -> Option<&'static str> {
    Kind::ALL.into_iter().map(word_of).find(|known| *known == word)
}

/// The word a website keeps a token of a kind under.
fn word_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Database => "db",
        Kind::Custom => "custom",
        Kind::Aws => "aws",
        Kind::Google => "google",
        Kind::Azure => "azure",
        Kind::Supabase => "supabase",
    }
}

/// The word of the kind of the tokens of a provider (`generatorType`).
pub(crate) fn word_of_generator(generator_type: &str) -> Option<&'static str> {
    Kind::ALL.into_iter().find(|kind| kind.generator_type() == generator_type).map(word_of)
}

/// The header a token of a kind is sent in to the APIs.
pub(crate) fn header_of_word(word: &str) -> Option<&'static str> {
    Kind::ALL.into_iter().find(|kind| word_of(*kind) == word).map(Kind::header)
}

/// Whether what was thrown while the user of a token was read refuses the token (a 400, a 401). A database which can not be
/// reached answers with a list of errors too : with a 500, which says nothing of the token.
fn is_refusal(thrown: &Thrown) -> bool {
    matches!(thrown, Thrown::Errors(errors) if (400..500).contains(&crate::error::status_of(&mut errors.clone())))
}

/// Who the token of a visitor of an SSR website stands for : the token is checked by the providers `names` of the
/// account, of its kind, as the APIs check it (its signature and its time, its provider and account, its user in the
/// table, the keys of AWS, Google and Azure, the code of a custom provider). The groups of the user are its names
/// only : a website decides with them itself, they give access to no API here. `None` for a token none of the
/// providers takes.
///
/// # Errors
///
/// Nobody knows whom the token stands for right now : the database of its user can not be reached, the keys of its issuer can not
/// be read, the code of its provider can not be run.
pub(crate) async fn visitor(
    app: &Arc<App>,
    account: Arc<Document>,
    secret: Option<Arc<Document>>,
    names: &[String],
    word: &str,
    token: &str,
) -> Outcome<Option<Visitor>> {
    let Some(kind) = Kind::ALL.into_iter().find(|kind| word_of(*kind) == word) else { return Ok(None) };
    let Ok(admin) = account.get_object_id("_id") else { return Ok(None) };
    if token.is_empty() || app.is_access_token(token) {
        return Ok(None);
    }
    let providers = app.find(collection::AUTH_PROVIDERS, doc! { "user": admin, "active": true }).await?;
    let asked = applied(&providers, names, kind);
    if asked.is_empty() {
        return Ok(None);
    }
    let mut am = Common::of_account(Arc::clone(&account));
    am.secret = secret;
    let names_text = |values: Option<&Bson>| -> Vec<String> {
        match values {
            Some(Bson::Array(items)) => items.iter().filter_map(Bson::as_str).map(str::to_owned).collect(),
            Some(Bson::String(text)) if !text.is_empty() && text != "*" => {
                text.split(',').map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()).collect()
            }
            _ => Vec::new(),
        }
    };
    if kind == Kind::Database {
        let Some(claims) = access::claims_of(app, token).await? else { return Ok(None) };
        // A token the admin panel made for testing is no visitor.
        if is_private(&claims) {
            return Ok(None);
        }
        let (row, provider) = match user_of_token(app, &am, &asked, (token, &claims), admin).await {
            Ok(found) => found,
            Err(thrown) if is_refusal(&thrown) => return Ok(None),
            Err(thrown) => return Err(thrown),
        };
        let Bson::Document(mut row) = row else { return Ok(None) };
        let groups = field(provider, "groupsColumn").map(|column| names_text(row.get(column))).unwrap_or_default();
        // What the website is told of its visitor never holds the password.
        for column in ["passwordColumn", "passwordChangedAtColumn"].into_iter().filter_map(|name| field(provider, name))
        {
            row.remove(column);
        }
        return Ok(Some(Visitor {
            kind: word_of(kind),
            provider: field(provider, "name").unwrap_or_default().to_owned(),
            user: Bson::Document(row),
            groups,
            claims: Bson::Document((*claims).clone()),
        }));
    }
    let checked = super::outside_tokens::check(app, &am.user, kind.generator_type(), token, &asked).await;
    let (mut decoded, provider) = match checked {
        Ok(taken) => taken,
        Err(not_taken) => return not_taken.unseen.map_or(Ok(None), Err),
    };
    if decoded.as_document().is_some_and(is_private) {
        return Ok(None);
    }
    let groups = match groups_of_source(app, &am, &provider, &mut decoded, admin).await {
        Ok(Some(groups)) => groups.iter().filter_map(|group| group.get_str("name").ok()).map(str::to_owned).collect(),
        Ok(None) => {
            let column = field(&provider, "groupsColumn").unwrap_or("groups");
            names_text(decoded.as_document().and_then(|said| said.get(column)))
        }
        Err(thrown) if is_refusal(&thrown) => return Ok(None),
        Err(thrown) => return Err(thrown),
    };
    Ok(Some(Visitor {
        kind: word_of(kind),
        provider: field(&provider, "name").unwrap_or_default().to_owned(),
        claims: decoded.clone(),
        user: decoded,
        groups,
    }))
}

#[cfg(test)]
mod tests {
    use bson::bson;

    use super::*;

    fn provider(name: &str, kind: &str) -> Arc<Document> {
        Arc::new(doc! { "name": name, "generatorType": kind })
    }

    #[test]
    fn a_database_which_is_away_refuses_no_token() {
        let said = |code: Bson| Thrown::Errors(vec![doc! { "code": code, "message": "said" }]);
        for code in [400, 401, 403, 404] {
            assert!(is_refusal(&said(Bson::Int32(code))), "{code}");
        }
        // As the drivers say that nothing is there : MongoDB and MySQL, MariaDB, and what is no list of errors.
        assert!(!is_refusal(&said(Bson::Int32(500))));
        assert!(!is_refusal(&said(Bson::from("ECONNREFUSED"))));
        assert!(!is_refusal(&Thrown::Errors(vec![doc! { "message": "said" }])));
        assert!(!is_refusal(&Thrown::exception("said")) && !is_refusal(&Thrown::NotDone("said")));
    }

    #[test]
    fn a_token_says_the_columns_its_user_is_found_with() {
        let provider = doc! { "name": "customers", "usernameColumn": "email", "passwordColumn": "password", "passwordChangedAtColumn": "changed_at" };
        // The name always, the password and the moment it changed when the token carries them as a value.
        assert_eq!(
            login_of(
                &doc! { "email": "a@b.c", "password": "amfp1:00", "changed_at": "2026-10-07", "other": 1 },
                &provider
            ),
            doc! { "email": "a@b.c", "password": "amfp1:00", "changed_at": "2026-10-07" }
        );
        assert_eq!(
            login_of(&doc! { "email": "a@b.c", "password": "", "changed_at": Bson::Null }, &provider),
            doc! { "email": "a@b.c" }
        );
        assert_eq!(
            login_of(&doc! { "password": { "$ne": 1 } }, &provider),
            doc! { "email": Bson::Undefined },
            "an object is never sent to the table"
        );
        // A provider without a password column asks for the name only.
        assert_eq!(
            login_of(&doc! { "email": "a@b.c", "password": "x" }, &doc! { "usernameColumn": "email" }),
            doc! { "email": "a@b.c" }
        );
        assert_eq!(login_of(&doc! { "email": "a@b.c" }, &doc! {}), doc! {});
    }

    #[test]
    fn the_password_a_table_keeps_is_read_as_it_can_be_compared() {
        let keys = doc! { "common": { "encryptionAlgorithm": "AES", "secret": "s3cret", "hashingAlgorithm": "SHA256", "nonce": "n0nce" } };
        let secret = Secret::Keys(Some(&keys));
        let kept = |conversions: Option<&Document>, stored: Option<&Bson>| {
            password_as_kept(conversions, stored, secret).expect("read")
        };
        // As it is stored, whatever its kind : `String(stored)`.
        assert_eq!(
            kept(None, Some(&bson!("pw"))),
            Some(Password { value: "pw".to_owned(), hashing: None, is_hash: false })
        );
        assert_eq!(
            kept(Some(&doc! { "trim": true }), Some(&bson!(1234))),
            Some(Password { value: "1234".to_owned(), hashing: None, is_hash: false })
        );
        // A user without a password has none.
        for nothing in [None, Some(&Bson::Null), Some(&Bson::Undefined), Some(&bson!(""))] {
            assert_eq!(kept(None, nothing), None);
        }
        // A hash stays a hash, with how its table hashes.
        let hashing = doc! { "hashing": true };
        assert_eq!(
            kept(Some(&hashing), Some(&bson!("abc"))),
            Some(Password { value: "abc".to_owned(), hashing: Some(bson!(true)), is_hash: true })
        );
        // An encrypted one is decrypted with the secret of its account; what decrypts to nothing is no password.
        let encrypting = doc! { "encryption": true };
        let encrypted = secured(secret, Work::Encrypt, false, Some(&bson!(true)), bson!("pw")).expect("encrypted");
        assert!(encrypted.as_str().is_some_and(|text| text.starts_with("U2FsdGVkX1")), "{encrypted}");
        assert_eq!(
            kept(Some(&encrypting), Some(&encrypted)),
            Some(Password { value: "pw".to_owned(), hashing: None, is_hash: false })
        );
        let nothing =
            am_crypto::passphrase::encrypt_with_salt(am_crypto::passphrase::Cipher::Aes, "", "s3cret", [7; 8]);
        assert_eq!(kept(Some(&encrypting), Some(&bson!(nothing))), None);
        // A text which was never encrypted names no salt : its key is made of a new one each time (as CryptoJS does),
        // so what comes out is noise. Mostly nothing, at times bytes which are no text : the error of a decryption,
        // which the comparison takes as "not the same". Never a panic.
        for _ in 0..512 {
            match password_as_kept(Some(&encrypting), Some(&bson!("not encrypted")), secret) {
                Ok(_) => {}
                Err(Thrown::Errors(errors)) => assert_eq!(
                    errors,
                    [
                        doc! { "message": "Unable to perform 'decryption' operation.", "systemMessage": "Malformed UTF-8 data" }
                    ]
                ),
                Err(other) => panic!("{other:?}"),
            }
        }
        // Without the keys of the secret an encrypted password can not be read : an error, which the comparison takes as "not the same".
        assert!(password_as_kept(Some(&encrypting), Some(&encrypted), Secret::Missing).is_err());
        assert!(password_as_kept(Some(&encrypting), Some(&encrypted), Secret::Keys(Some(&doc! {}))).is_err());
    }

    #[test]
    fn two_tables_keep_the_same_password_when_what_can_be_compared_is_the_same() {
        let keys = doc! { "common": { "encryptionAlgorithm": "AES", "secret": "s3cret", "hashingAlgorithm": "SHA256", "nonce": "n0nce" } };
        let other_keys = doc! { "common": { "encryptionAlgorithm": "AES", "secret": "other", "hashingAlgorithm": "SHA256", "nonce": "0ther" } };
        let (secret, other_secret) = (Secret::Keys(Some(&keys)), Secret::Keys(Some(&other_keys)));
        let plain = |value: &str| Password { value: value.to_owned(), hashing: None, is_hash: false };
        let hash_of = |value: &str, nonce: &str| Password {
            value: am_crypto::hash::hmac_sha256_hex(nonce.as_bytes(), value.as_bytes()),
            hashing: Some(bson!(true)),
            is_hash: true,
        };
        let same = |first: (&Password, Secret<'_>), second: (&Password, Secret<'_>)| {
            are_same(first, second).expect("compared")
        };
        // Two passwords which can be read.
        assert!(same((&plain("pw"), secret), (&plain("pw"), other_secret)));
        assert!(!same((&plain("pw"), secret), (&plain("PW"), other_secret)));
        // A password which can be read is hashed the way the other table hashes, with the secret of that table : either way round.
        assert!(same((&hash_of("pw", "n0nce"), secret), (&plain("pw"), other_secret)));
        assert!(same((&plain("pw"), other_secret), (&hash_of("pw", "n0nce"), secret)));
        assert!(!same((&hash_of("pw", "n0nce"), secret), (&plain("other"), other_secret)));
        assert!(
            !same((&hash_of("pw", "n0nce"), other_secret), (&plain("pw"), secret)),
            "hashed with the nonce of another account"
        );
        // Two hashes are compared as the tables keep them : the same password hashed with two nonces is not the same.
        assert!(same((&hash_of("pw", "n0nce"), secret), (&hash_of("pw", "n0nce"), other_secret)));
        assert!(!same((&hash_of("pw", "n0nce"), secret), (&hash_of("pw", "0ther"), other_secret)));
        // A table which can not hash (its account has no secret) is an error.
        assert!(are_same((&hash_of("pw", "n0nce"), Secret::Missing), (&plain("pw"), secret)).is_err());
    }

    #[test]
    fn providers_are_named_by_a_list_or_by_a_path_in_the_secret() {
        let keys = doc! { "common": { "authProviders": ["a", "b"] }, "tables": { "customers": ["c"] }, "text": "x" };
        let named_by = |settings: Document, has_secret: bool| -> Vec<String> {
            named(Some(&settings), has_secret.then_some(&keys), has_secret)
        };
        assert_eq!(named_by(doc! { "authProviders": ["a", 5, "b"] }, true), ["a", "b"]);
        assert_eq!(named_by(doc! { "authProviders": "tables.customers" }, true), ["c"]);
        // A path which leads to no list names nobody.
        assert!(named_by(doc! { "authProviders": "tables.orders" }, true).is_empty());
        assert!(named_by(doc! { "authProviders": "text" }, true).is_empty());
        // Without a secret the text is a name itself.
        assert_eq!(named_by(doc! { "authProviders": "tables.customers" }, false), ["tables.customers"]);
        assert_eq!(named_by(doc! { "authProviders": "" }, true), [""]);
        assert!(named_by(doc! { "authProviders": Bson::Null }, true).is_empty());
        assert!(named_by(doc! {}, true).is_empty());
        assert!(named(None, Some(&keys), true).is_empty());
    }

    #[test]
    fn the_providers_of_a_kind_are_the_named_ones_of_that_kind() {
        let providers = [
            provider("customers", "DB_TOKEN_GENERATOR"),
            provider("aws", "AWS"),
            provider("managers", "DB_TOKEN_GENERATOR"),
            provider("untyped", ""),
        ];
        let names = |kind: Kind, asked: &[&str]| -> Vec<String> {
            let asked: Vec<String> = asked.iter().map(|name| (*name).to_owned()).collect();
            applied(&providers, &asked, kind)
                .into_iter()
                .map(|provider| provider.get_str("name").unwrap_or_default().to_owned())
                .collect()
        };
        let asked = ["managers", "aws", "nobody", "customers", "untyped"];
        assert_eq!(names(Kind::Database, &asked), ["managers", "customers"]);
        assert_eq!(names(Kind::Aws, &asked), ["aws"]);
        assert!(names(Kind::Google, &asked).is_empty());
        assert!(names(Kind::Database, &[]).is_empty());
    }

    #[test]
    fn every_kind_has_its_header_and_its_place() {
        let headers: Vec<&str> = Kind::ALL.iter().map(|kind| kind.header()).collect();
        assert_eq!(
            headers,
            [
                "x-am-user-authorization",
                "x-custom-authorization",
                "x-aws-authorization",
                "x-google-authorization",
                "x-azure-authorization",
                "x-supabase-authorization"
            ]
        );
        let places: Vec<&str> = Kind::ALL.iter().map(|kind| kind.auth()).collect();
        assert_eq!(places, ["authAMDB", "authCustom", "authAWS", "authGoogle", "authAzure", "authSupabase"]);
    }

    #[test]
    fn a_token_of_the_admin_panel_is_one_of_its_own_account() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        assert!(is_made_for(&doc! { "adminUserId": "608ea15e890e0c4d20101a4d" }, admin));
        assert!(is_made_for(&doc! { "adminUserId": admin }, admin));
        assert!(!is_made_for(&doc! { "adminUserId": "608ea15e890e0c4d20101a3d" }, admin));
        assert!(!is_made_for(&doc! { "adminUserId": "" }, admin));
        assert!(!is_made_for(&doc! {}, admin));
        assert!(is_private(&doc! { "isPrvTknReq": true }));
        assert!(!is_private(&doc! { "isPrvTknReq": false }));
        assert!(!is_private(&doc! {}));
    }

    #[test]
    fn a_claim_for_the_table_is_a_text_or_a_number() {
        for value in [bson!("alice"), bson!(42), bson!(0), bson!(4_000_000_000_i64), bson!(1.5), bson!(false)] {
            assert!(is_token_value(Some(&value)), "{value:?}");
        }
        let not_values = [
            bson!(""),
            Bson::Null,
            Bson::Undefined,
            bson!(f64::NAN),
            bson!(f64::INFINITY),
            bson!({ "$ne": Bson::Null }),
            bson!(["alice"]),
        ];
        for value in not_values {
            assert!(!is_token_value(Some(&value)), "{value:?}");
        }
        assert!(!is_token_value(None));
    }

    #[test]
    fn a_token_is_a_token_of_the_provider_and_the_account_it_names() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let other = ObjectId::parse_str("608ea15e890e0c4d20101a3d").expect("an id");
        let provider = doc! { "name": "customers", "usernameColumn": "user_name", "passwordColumn": "password" };
        let with_changed_at = doc! {
            "name": "customers", "usernameColumn": "user_name", "passwordColumn": "password",
            "passwordChangedAtColumn": "changed_at",
        };
        let token = |more: Document| {
            let mut claims = doc! {
                "user_name": "alice", "password": "amfp1:00",
                "__amTokenGenerator": "customers", "__amAdminUserId": "608ea15e890e0c4d20101a4d",
            };
            claims.extend(more);
            claims
        };
        assert!(is_token_of(&token(doc! {}), &provider, admin));
        // `name` of such a token is a column of its user.
        assert!(is_token_of(&token(doc! { "name": "employees" }), &provider, admin));
        assert!(!is_token_of(&token(doc! { "__amTokenGenerator": "employees" }), &provider, admin));
        assert!(!is_token_of(&token(doc! {}), &provider, other));
        assert!(!is_token_of(&token(doc! { "__amAdminUserId": 5 }), &provider, admin));
        // The name of its user, and the password a provider without a moment of change keeps in its tokens.
        assert!(!is_token_of(&token(doc! { "user_name": Bson::Null }), &provider, admin));
        assert!(!is_token_of(&token(doc! { "user_name": { "$ne": Bson::Null } }), &provider, admin));
        assert!(!is_token_of(&token(doc! { "password": Bson::Null }), &provider, admin));
        assert!(is_token_of(&token(doc! { "password": Bson::Null }), &with_changed_at, admin));
        // A provider says which column names its users, and has a name.
        assert!(!is_token_of(&token(doc! {}), &doc! { "name": "customers", "passwordColumn": "password" }, admin));
        assert!(!is_token_of(
            &token(doc! {}),
            &doc! { "usernameColumn": "user_name", "passwordColumn": "password" },
            admin
        ));

        // A token of an API user names no provider and has no column of the table.
        let of_api_user = doc! { "username": "alice", "user": "608ea15e890e0c4d20101a4d", "guid": "g" };
        assert!(!is_token_of(&of_api_user, &provider, admin));
        let by_username = doc! { "name": "customers", "usernameColumn": "username", "passwordColumn": "password" };
        assert!(!is_token_of(&of_api_user, &by_username, admin));
        let by_username_and_change = doc! {
            "name": "customers", "usernameColumn": "username", "passwordColumn": "password",
            "passwordChangedAtColumn": "changed_at",
        };
        assert!(!is_token_of(&of_api_user, &by_username_and_change, admin));
    }

    #[test]
    fn a_token_made_before_tokens_named_their_account_needs_its_password() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let provider = doc! { "name": "customers", "usernameColumn": "user_name", "passwordColumn": "password" };
        let with_changed_at = doc! {
            "name": "customers", "usernameColumn": "user_name", "passwordColumn": "password",
            "passwordChangedAtColumn": "changed_at",
        };
        // Such a token names its provider in `name`.
        let before = doc! { "user_name": "alice", "password": "amfp1:00", "name": "customers" };
        assert!(names_no_provider(&before));
        assert!(is_token_of(&before, &provider, admin));
        assert!(is_token_of(&before, &with_changed_at, admin));
        assert!(!is_token_of(
            &doc! { "user_name": "alice", "password": "amfp1:00", "name": "employees" },
            &provider,
            admin
        ));
        // Without a password nothing tells the table of one account from the table of another.
        let without_password =
            doc! { "user_name": "alice", "changed_at": "2026-01-01T00:00:00.000Z", "name": "customers" };
        assert!(!is_token_of(&without_password, &with_changed_at, admin));
        // A token which names its provider or its account is not such a token.
        let half = doc! { "user_name": "alice", "password": "amfp1:00", "name": "customers", "__amAdminUserId": "608ea15e890e0c4d20101a4d" };
        assert!(!names_no_provider(&half));
        assert!(!is_token_of(&half, &provider, admin));
        let half = doc! { "user_name": "alice", "password": "amfp1:00", "name": "customers", "__amTokenGenerator": "customers" };
        assert!(!is_token_of(&half, &provider, admin));
    }

    #[test]
    fn a_token_of_the_provider_of_that_name_of_another_account() {
        let admin = ObjectId::parse_str("608ea15e890e0c4d20101a4d").expect("an id");
        let provider = doc! { "name": "customers", "usernameColumn": "user_name", "passwordColumn": "password" };
        let token = |account: Bson| doc! { "user_name": "alice", "__amTokenGenerator": "customers", "__amAdminUserId": account };
        assert!(is_of_another_account(&token(bson!("608ea15e890e0c4d20101a3d")), &provider, admin));
        // The token of this account is the one `is_token_of` takes.
        assert!(!is_of_another_account(&token(bson!("608ea15e890e0c4d20101a4d")), &provider, admin));
        assert!(!is_of_another_account(&token(bson!("")), &provider, admin));
        assert!(!is_of_another_account(&token(bson!(5)), &provider, admin));
        assert!(!is_of_another_account(&token(Bson::Null), &provider, admin));
        // Another provider, a token made before tokens named their account, a provider without a name.
        let of_another_provider = doc! { "user_name": "alice", "__amTokenGenerator": "employees", "__amAdminUserId": "608ea15e890e0c4d20101a3d" };
        assert!(!is_of_another_account(&of_another_provider, &provider, admin));
        assert!(!is_of_another_account(&doc! { "user_name": "alice", "name": "customers" }, &provider, admin));
        let without_name = doc! { "usernameColumn": "user_name" };
        assert!(!is_of_another_account(&token(bson!("608ea15e890e0c4d20101a3d")), &without_name, admin));
    }

    #[test]
    fn a_token_without_the_moment_of_a_change_is_one_of_a_user_whose_password_never_changed() {
        let rows = vec![
            bson!({ "user_name": "never", "changed_at": Bson::Null }),
            bson!({ "user_name": "no column" }),
            bson!({ "user_name": "empty text", "changed_at": "" }),
            bson!({ "user_name": "changed", "changed_at": bson::DateTime::from_millis(1_000) }),
            bson!({ "user_name": "changed, as a text", "changed_at": "2026-02-01T00:00:00.000Z" }),
            bson!({ "user_name": "changed, as a number", "changed_at": 0 }),
        ];
        let names: Vec<String> = never_changed(rows, "changed_at")
            .iter()
            .filter_map(|row| row.as_document()?.get_str("user_name").ok().map(str::to_owned))
            .collect();
        assert_eq!(names, ["never", "no column", "empty text"]);
        assert!(never_changed(Vec::new(), "changed_at").is_empty());
    }

    #[test]
    fn the_users_of_a_token_are_asked_for_with_the_columns_of_the_provider() {
        let provider = doc! {
            "usernameColumn": "first_name", "passwordColumn": "last_name", "groupsColumn": "groups",
            "condition": { "active": true, "first_name": "never" },
            "select": "email, phone", "sortUsersForTesting": "last_name, -email", "countOfUsersForTesting": 50,
        };
        let login = doc! { "first_name": "ANN", "last_name": "amfp1:00" };
        assert_eq!(
            users_query(&provider, &login, 10),
            doc! {
                // What the token says goes over the condition of the provider, where the condition names it.
                "find": { "active": true, "first_name": "ANN", "last_name": "amfp1:00" },
                "select": { "first_name": 1, "email": 1, "phone": 1, "last_name": 1, "groups": 1 },
                "sort": { "last_name": 1, "-email": -1 },
                "limit": 50,
            }
        );

        let plain = doc! { "usernameColumn": "name", "select": { "salary": 1 }, "sortUsersForTesting": { "name": -1 } };
        assert_eq!(
            users_query(&plain, &doc! { "name": Bson::Undefined }, 10),
            doc! {
                "find": { "name": Bson::Undefined },
                "select": { "name": 1, "salary": 1 },
                "sort": { "name": -1 },
                "limit": 10_i64,
            }
        );
    }

    #[test]
    fn the_fingerprint_of_a_password_is_the_one_of_the_node_backend() {
        let of = |value: Bson| fingerprint("secret", Some(&value)).ok().flatten();
        // crypto.createHmac('sha256', 'secret').update('am-db-token-password:GUINESS').digest('hex')
        assert_eq!(
            of(bson!("GUINESS")).as_deref(),
            Some("amfp1:49e28f89dd94de663ba57229713f96b3d51bc0e353223d20eb9f334d96bb2e76")
        );
        // A number is written as JavaScript writes it.
        assert_eq!(
            of(bson!(1.5)).as_deref(),
            Some("amfp1:fe1b3f9e3f674d9b5c384bba7580b091eb0fd0b6fb113c5283fbf32511ef2cb3")
        );
        assert_eq!(of(bson!(5)), of(bson!("5")));
        assert_eq!(of(bson!(5.0)), of(bson!("5")));
        assert_eq!(of(bson!(true)), of(bson!("true")));
        assert_ne!(of(bson!("a")), of(bson!("b")));
        assert!(of(bson!("a")).is_some_and(|text| text.starts_with("amfp1:") && text.len() == 6 + 64));
        // No password has no fingerprint.
        assert_eq!(fingerprint("secret", None), Ok(None));
        assert_eq!(fingerprint("secret", Some(&Bson::Null)), Ok(None));
        assert_eq!(fingerprint("secret", Some(&bson!(""))), Ok(None));
        assert_eq!(
            fingerprint("secret", Some(&Bson::DateTime(bson::DateTime::from_millis(0)))),
            Err(Thrown::NotDone("password column which is no text"))
        );
    }
}
