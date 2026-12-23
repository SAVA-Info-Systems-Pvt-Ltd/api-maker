//! Who the visitor of a website is : the tokens of its session, checked by the auth providers of the website as the
//! APIs check them (`crate::instance::providers::visitor`), and what pages and rules know of it.
//!
//! What a page gets (`ctx.user`) is the row of the user for a user of a table (without its password), what the
//! token says for the others, with `id`, `name`, `email`, `groups`, `provider`, `kind` and `claims` beside.

use std::sync::Arc;

use bson::{Bson, Document};
use serde_json::{Map, Value};

use super::build::Build;
use super::host::Visitor;
use super::session::Session;
use crate::app::App;
use crate::error::Outcome;

/// The kinds of tokens in the order a session is read : the first one which stands for a user is the visitor.
const ORDER: [&str; 5] = ["db", "custom", "google", "azure", "aws"];

/// What a token says of one sign-in, not of who signed in : it is another one each time.
const OF_A_SIGN_IN: [&str; 18] = [
    "acrs",
    "aio",
    "at_hash",
    "auth_time",
    "c_hash",
    "event_id",
    "exp",
    "iat",
    "jti",
    "nbf",
    "nonce",
    "origin_jti",
    "rh",
    "s_hash",
    "session_state",
    "sid",
    "uti",
    "xms_ftd",
];

/// Whom a page which is kept for each visitor is kept for : the provider the visitor signed in with, its groups, its id and
/// what its token says of it. `None` when nothing tells it from another visitor.
///
/// The id alone names nobody : the first user of one table and the first user of another have the same one, and the rows of
/// some tables (or the tokens of some providers) have none. The other tokens of the session count too, the calls of the page
/// carry them (`ctx.api`).
pub(super) fn whom(visitor: &Visitor, session: &Session) -> Option<String> {
    let id = visitor.user.get("id").filter(|id| !id.is_null());
    let mut claims: Vec<(&String, &Value)> = match visitor.user.get("claims") {
        Some(Value::Object(claims)) => claims.iter().collect(),
        _ => Vec::new(),
    };
    claims.retain(|(name, value)| !value.is_null() && !OF_A_SIGN_IN.contains(&name.as_str()));
    if id.is_none() && claims.is_empty() {
        return None;
    }
    claims.sort_unstable_by_key(|(name, _)| *name);
    let others: Vec<_> = session.tokens.iter().filter(|(kind, _)| kind.as_str() != visitor.kind).collect();
    let who = serde_json::to_vec(&(visitor.kind, &visitor.provider, &visitor.groups, id, claims, others)).ok()?;
    Some(format!("u:{}", am_crypto::hash::sha256_hex(&who)))
}

/// The visitor a token stands for, when a provider of the website takes it.
///
/// # Errors
///
/// What reading the user throws.
pub(super) async fn of_token(
    app: &Arc<App>,
    build: &Build,
    account: Arc<Document>,
    secret: Option<Arc<Document>>,
    word: &str,
    token: &str,
) -> Outcome<Option<Visitor>> {
    if build.config.providers.is_empty() {
        return Ok(None);
    }
    let found = crate::instance::providers::visitor(app, account, secret, &build.config.providers, word, token).await?;
    Ok(found.map(|found| Visitor {
        user: user_of(&found.user, &found.claims, &found.groups, &found.provider, found.kind),
        provider: found.provider,
        groups: found.groups,
        kind: found.kind,
    }))
}

/// The visitor of a session, and the kinds of its tokens which stand for nobody any more (they leave the session).
///
/// # Errors
///
/// What reading the user throws.
pub(super) async fn of_session(
    app: &Arc<App>,
    build: &Build,
    account: &Arc<Document>,
    secret: Option<&Arc<Document>>,
    session: &Session,
) -> Outcome<(Option<Visitor>, Vec<String>)> {
    let mut gone = Vec::new();
    for word in ORDER {
        let Some(token) = session.tokens.get(word) else { continue };
        match of_token(app, build, Arc::clone(account), secret.cloned(), word, token).await? {
            Some(visitor) => return Ok((Some(visitor), gone)),
            None => gone.push(word.to_owned()),
        }
    }
    // A token of a kind which is not read here stays : nothing says it stands for nobody.
    Ok((None, gone))
}

/// What a page knows of its visitor.
fn user_of(user: &Bson, claims: &Bson, groups: &[String], provider: &str, kind: &str) -> Value {
    let mut fields: Map<String, Value> = match super::json_of(user) {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    let text = |fields: &Map<String, Value>, names: &[&str]| {
        names.iter().find_map(|name| match fields.get(*name) {
            Some(Value::String(text)) if !text.is_empty() => Some(Value::String(text.clone())),
            Some(Value::Number(number)) => Some(Value::String(number.to_string())),
            Some(Value::Object(id)) => id.get("$oid").cloned(),
            _ => None,
        })
    };
    // `_id` of a row is its text : `{ $oid }` is no value a page compares with.
    if let Some(Value::Object(id)) = fields.get("_id")
        && let Some(oid) = id.get("$oid").cloned()
    {
        fields.insert("_id".to_owned(), oid);
    }
    if !fields.contains_key("id")
        && let Some(id) = text(&fields, &["_id", "sub", "oid", "username", "email"])
    {
        fields.insert("id".to_owned(), id);
    }
    if !fields.contains_key("name")
        && let Some(name) = text(&fields, &["fullName", "full_name", "displayName", "given_name", "username", "email"])
    {
        fields.insert("name".to_owned(), name);
    }
    if !fields.contains_key("email")
        && let Some(email) = text(&fields, &["mail", "upn", "preferred_username"])
    {
        fields.insert("email".to_owned(), email);
    }
    fields.insert("groups".to_owned(), Value::Array(groups.iter().cloned().map(Value::String).collect()));
    fields.insert("provider".to_owned(), Value::String(provider.to_owned()));
    fields.insert("kind".to_owned(), Value::String(kind.to_owned()));
    let mut claims = super::json_of(claims);
    if let Value::Object(said) = &mut claims {
        // What a token says of a password is no business of a page.
        said.retain(|name, _| !name.to_ascii_lowercase().contains("password"));
    }
    fields.insert("claims".to_owned(), claims);
    Value::Object(fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bson::doc;

    #[test]
    fn a_kept_page_is_for_one_visitor() {
        let one = |provider: &str, kind: &'static str, row: Document, claims: Document, groups: &[&str]| {
            let groups: Vec<String> = groups.iter().map(|group| (*group).to_owned()).collect();
            let user = user_of(&Bson::Document(row), &Bson::Document(claims), &groups, provider, kind);
            Visitor { user, provider: provider.to_owned(), groups, kind }
        };
        let session = |tokens: &[(&str, &str)]| Session {
            tokens: tokens.iter().map(|(kind, token)| ((*kind).to_owned(), (*token).to_owned())).collect(),
            ..Session::default()
        };
        let of = |visitor: &Visitor| whom(visitor, &session(&[("db", "a token")])).expect("somebody");
        let claims = |iat: i32| doc! { "email": "ann@example.com", "am_provider": "customers", "iat": iat, "exp": iat };
        let row = || doc! { "_id": 1, "id": 1, "email": "ann@example.com" };
        let ann = one("customers", "db", row(), claims(1), &["all"]);
        assert!(of(&ann).starts_with("u:") && of(&ann).len() == 66, "{}", of(&ann));
        // The same visitor : on another device, an hour later, and once something of its row changed which its token does
        // not say (a page goes by its own time there).
        let later = one("customers", "db", doc! { "_id": 1, "id": 1, "seen": 7 }, claims(3_600), &["all"]);
        assert_eq!(of(&ann), of(&later));
        let turned = doc! { "exp": 1, "iat": 1, "am_provider": "customers", "email": "ann@example.com" };
        assert_eq!(of(&ann), of(&one("customers", "db", row(), turned, &["all"])), "in another order");
        // Another one : of another table, of another kind, in other groups, with another id, with another name.
        let others = [
            one("staff", "db", row(), claims(1), &["all"]),
            one("customers", "custom", row(), claims(1), &["all"]),
            one("customers", "db", row(), claims(1), &["all", "few"]),
            one("customers", "db", doc! { "_id": 2, "id": 2 }, claims(1), &["all"]),
            one("customers", "db", row(), doc! { "email": "bob@example.com" }, &["all"]),
        ];
        for other in &others {
            assert_ne!(of(&ann), of(other), "{other:?}");
        }
        // The rows of this table have no id a page knows : each visitor is one all the same, by what its token says.
        let nameless =
            |login: &str| one("members", "db", doc! { "login": login }, doc! { "login": login, "iat": 1 }, &[]);
        assert_eq!(nameless("ann").user.get("id"), None);
        assert_ne!(of(&nameless("ann")), of(&nameless("bob")));
        assert_eq!(
            whom(&one("members", "db", doc! {}, doc! { "iat": 1 }, &[]), &session(&[])),
            None,
            "nobody knows who"
        );
        // `ctx.api` sends the other tokens of the session too.
        let with = |tokens: &[(&str, &str)]| whom(&ann, &session(tokens)).expect("somebody");
        assert_eq!(with(&[("db", "one")]), with(&[("db", "two")]), "its own token is another one after each sign-in");
        assert_ne!(with(&[("db", "one"), ("google", "g1")]), with(&[("db", "one"), ("google", "g2")]));
        assert_ne!(with(&[("db", "one"), ("google", "g1")]), with(&[("db", "one")]));
    }

    #[test]
    fn a_page_knows_its_visitor_by_the_usual_names() {
        let id = bson::oid::ObjectId::new();
        let user = user_of(
            &Bson::Document(doc! { "_id": id, "email": "ann@example.com", "customer_id": 1001 }),
            &Bson::Document(doc! { "email": "ann@example.com", "password": "amfp1:x", "iat": 1 }),
            &["customer".to_owned()],
            "customers",
            "db",
        );
        assert_eq!(user["_id"], id.to_hex());
        assert_eq!(user["id"], id.to_hex());
        assert_eq!(user["name"], "ann@example.com");
        assert_eq!(user["customer_id"], 1001);
        assert_eq!(user["groups"], serde_json::json!(["customer"]));
        assert_eq!((user["provider"].as_str(), user["kind"].as_str()), (Some("customers"), Some("db")));
        assert!(user["claims"].get("password").is_none(), "{user}");
        let google = user_of(
            &Bson::Document(doc! { "sub": "1234", "given_name": "Ann", "email": "ann@gmail.com" }),
            &Bson::Document(doc! { "sub": "1234" }),
            &[],
            "google_login",
            "google",
        );
        assert_eq!((google["id"].as_str(), google["name"].as_str()), (Some("1234"), Some("Ann")));
    }
}
