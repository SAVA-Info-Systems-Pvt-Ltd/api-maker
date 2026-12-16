//! Whose documents a route of a model reaches.
//!
//! Every document of the admin panel belongs to an account : its `user`. A person of the panel (an administrator, a
//! developer) reaches the documents of its own account and no others : what it reads is kept to them, and it
//! changes, replaces and removes only them. The people of an account are the account itself and the developers it
//! added. The root user reaches every account, as do the token the process was started with and API Maker itself.
//!
//! The routes of a model ask here twice : [`admit`] before the steps of a model run (a document named by its id, and
//! the account a body names), and [`Reach::within`] for every filter the route itself sends to the database.
//!
//! The pages of the panel which are no route of a model name their account in their path (`:apiPath`, or the id of
//! the account) : [`Asker::admit_page`] lets a person through for its own account only, before the page does
//! anything, and [`Asker::admit_account`] does the same for an account a body or a query names. Each page then
//! works for the account of its path : what a request names by an id (an instance, an event, a period, the row a
//! change of git is taken back into) is looked for among the documents of that account.

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::is_truthy;

use super::generic::{self, Call, Operation};
use super::id_of;
use super::models::Model;
use crate::app::{App, collection};
use crate::error::Thrown;

/// What a person is answered who asks for a document of another account.
pub const OTHER_ACCOUNT: &str = "This document belongs to another account.";
/// What a person is answered who saves a document for another account.
pub const FOR_OTHER_ACCOUNT: &str = "A document can only be saved for your own account : its 'user' names another one.";
/// What a person is answered who asks a page of the panel for another account.
pub const PAGE_OF_OTHER_ACCOUNT: &str =
    "This page belongs to another account : a person of the panel asks for its own account only.";

/// The parts of the path of a page which name an account by its path (`apiPath` of the user).
const PATH_PARAMS: [&str; 1] = ["apiPath"];
/// The parts of the path of a page which name an account by its id.
const ID_PARAMS: [&str; 2] = ["adminUserId", "adminId"];

/// Whose documents a call reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Reach {
    /// Every account : API Maker itself, the token of the process, the root user.
    #[default]
    Everything,
    /// One account : the one of the person of the panel who asks.
    Account(ObjectId),
}

impl Reach {
    /// What a person of the panel reaches. What a token says is as old as the token : the person as it is kept
    /// today decides, so a person who was the root user and is not any more reaches its own account only. Without a
    /// person the caller is the installation itself (the token of the process).
    ///
    /// # Errors
    ///
    /// `401` for a person who is not kept any more; what the read of the person throws.
    pub(crate) async fn of_person(app: &App, person: Option<&Document>) -> Result<Self, Thrown> {
        let Some(person) = person else { return Ok(Self::Everything) };
        let gone = || Thrown::unauthorized("Invalid JWT token provided.");
        let Some(id) = id_of(person.get("_id")) else { return Err(gone()) };
        match app.find_one(collection::USERS, doc! { "_id": id }).await? {
            Some(kept) if kept.get_str("userType").ok() == Some("ROOT") => Ok(Self::Everything),
            Some(_) => Ok(Self::Account(id)),
            None => Err(gone()),
        }
    }

    /// The filter of the documents of a model which are reached, when not all are : the ones of the account, and
    /// among the people the account itself with its developers.
    #[must_use]
    pub fn filter(self, model: Model) -> Option<Document> {
        let Self::Account(account) = self else { return None };
        Some(if model == Model::Users {
            doc! { "$or": [{ "_id": account }, { "user": account }] }
        } else {
            doc! { "user": account }
        })
    }

    /// Whether a document of a model is reached.
    #[must_use]
    pub fn holds(self, model: Model, document: &Document) -> bool {
        let Self::Account(account) = self else { return true };
        id_of(document.get("user")) == Some(account)
            || (model == Model::Users && id_of(document.get("_id")) == Some(account))
    }

    /// A filter, cast, kept to the documents which are reached.
    #[must_use]
    pub fn within(self, model: Model, filter: Document) -> Document {
        match self.filter(model) {
            None => filter,
            Some(own) if filter.is_empty() => own,
            Some(own) => doc! { "$and": [filter, own] },
        }
    }

    /// A pipeline which starts with the documents which are reached.
    pub fn first_stage(self, model: Model, pipeline: &mut Vec<Document>) {
        if let Some(own) = self.filter(model) {
            pipeline.insert(0, doc! { "$match": own });
        }
    }
}

/// Who asks a page of the admin panel : what it reaches, and the account it is, as it is kept today.
///
/// The token of a person says what the person was when it signed in. Its path can have changed since, and it can
/// have stopped being the root user : the person as it is kept decides.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asker {
    /// Whose documents the asker reaches.
    pub reach: Reach,
    /// The path of the account of a person (`apiPath`), for a person who reaches its own account only.
    api_path: Option<String>,
}

impl Asker {
    /// API Maker itself, and the token of the process : every account.
    #[must_use]
    pub fn everything() -> Self {
        Self::default()
    }

    /// A person who reaches one account : its id, and its path.
    #[must_use]
    pub fn account(id: ObjectId, api_path: &str) -> Self {
        Self { reach: Reach::Account(id), api_path: Some(api_path.to_owned()) }
    }

    /// Who the person of a token is today. Without a person the caller is the installation itself (the token of
    /// the process).
    ///
    /// # Errors
    ///
    /// `401` for a person who is not kept any more; what the read of the person throws.
    pub(crate) async fn of_person(app: &App, person: Option<&Document>) -> Result<Self, Thrown> {
        let Some(person) = person else { return Ok(Self::everything()) };
        let gone = || Thrown::unauthorized("Invalid JWT token provided.");
        let Some(id) = id_of(person.get("_id")) else { return Err(gone()) };
        match app.find_one(collection::USERS, doc! { "_id": id }).await? {
            Some(kept) if kept.get_str("userType").ok() == Some("ROOT") => Ok(Self::everything()),
            Some(kept) => Ok(Self::account(id, kept.get_str("apiPath").unwrap_or_default())),
            None => Err(gone()),
        }
    }

    /// Whether the asker may ask for the account of a path (`apiPath`).
    #[must_use]
    pub fn is_own_path(&self, api_path: &str) -> bool {
        match self.reach {
            Reach::Everything => true,
            // An account without a path names none.
            Reach::Account(_) => self.api_path.as_deref().is_some_and(|own| !own.is_empty() && own == api_path),
        }
    }

    /// Whether the asker may ask for the account of an id : an id as it is kept, or as JSON carries it.
    #[must_use]
    pub fn is_own_account(&self, account: &Bson) -> bool {
        match self.reach {
            Reach::Everything => true,
            Reach::Account(own) => id_of(Some(account)) == Some(own),
        }
    }

    /// Lets a page through when the accounts its path names are the one of the asker : `:apiPath`, and the id of
    /// an account (`:adminUserId`, `:adminId`). A page whose path names no account is let through.
    ///
    /// # Errors
    ///
    /// `403` for the path or the id of another account.
    pub fn admit_page(&self, params: &Document) -> Result<(), Thrown> {
        if self.reach == Reach::Everything {
            return Ok(());
        }
        let own_path =
            PATH_PARAMS.iter().filter_map(|name| params.get_str(name).ok()).all(|path| self.is_own_path(path));
        let own_id = ID_PARAMS.iter().filter_map(|name| params.get(*name)).all(|id| self.is_own_account(id));
        if own_path && own_id { Ok(()) } else { Err(Thrown::forbidden(PAGE_OF_OTHER_ACCOUNT)) }
    }

    /// Lets a page through when the account a body or a query names is the one of the asker. What names none (a
    /// value which is not there, `null`, an empty text) is refused too for a person : the page would work for no
    /// account, or for any.
    ///
    /// # Errors
    ///
    /// `403` for another account, and for none.
    pub fn admit_account(&self, named: Option<&Bson>) -> Result<(), Thrown> {
        match (self.reach, named) {
            (Reach::Everything, _) => Ok(()),
            (Reach::Account(_), Some(account)) if self.is_own_account(account) => Ok(()),
            (Reach::Account(_), _) => Err(Thrown::forbidden(PAGE_OF_OTHER_ACCOUNT)),
        }
    }

    /// The filter of the documents of a model the asker reaches, added to `filter` : see [`Reach::within`].
    #[must_use]
    pub fn within(&self, model: Model, filter: Document) -> Document {
        self.reach.within(model, filter)
    }
}

/// The document of a model a filter finds, as it is kept. `None` when there is none, and for a filter which can
/// not be one (an id which is no id) : the route says what is wrong with it.
async fn kept(app: &App, model: Model, filter: &Document) -> Result<Option<Document>, Thrown> {
    let Ok(filter) = generic::cast_filter(model, filter) else { return Ok(None) };
    let documents = generic::documents(app, model).await;
    documents.find_one(filter).await.map_err(|error| Thrown::exception(error.to_string()))
}

/// The document a route names by the id of its URL (an id, or `guid:user`), as it is kept.
async fn named(app: &App, call: &Call) -> Result<Option<Document>, Thrown> {
    let Some(id) = call.id.as_deref().filter(|id| !id.is_empty()) else { return Ok(None) };
    let filter = match id.split_once(':') {
        Some((guid, user)) => doc! { "guid": guid, "user": user.split(':').next().unwrap_or_default() },
        None => doc! { "_id": id },
    };
    kept(app, call.model, &filter).await
}

/// The account a body names, when it names one (`user`).
fn account_named(body: &Document) -> Option<&Bson> {
    body.get("user").filter(|user| is_truthy(user))
}

/// Lets a call through when what it names is reached : the document of its id, and the account of each document
/// it saves. A change keeps the account its document has. Runs before the steps of the model, which read, compile
/// and start things for the document they are given.
///
/// # Errors
///
/// `403` for a document of another account, and for a save for another account.
pub(crate) async fn admit(app: &App, call: &Call) -> Result<(), Thrown> {
    let Reach::Account(account) = call.reach else { return Ok(()) };
    match call.operation {
        Operation::ById | Operation::Change | Operation::Replace | Operation::Remove => {
            let named = named(app, call).await?;
            if named.as_ref().is_some_and(|named| !call.reach.holds(call.model, named)) {
                return Err(Thrown::forbidden(OTHER_ACCOUNT));
            }
            if !call.operation.saves() {
                return Ok(());
            }
            // The account a save names is the one of the person, or the one the document has (a developer saves
            // itself with its administrator as its `user`).
            let stays = named.as_ref().and_then(|named| id_of(named.get("user")));
            match call.body_document().and_then(account_named).map(|user| id_of(Some(user))) {
                None => Ok(()),
                Some(Some(user)) if user == account || Some(user) == stays => Ok(()),
                Some(_) => Err(Thrown::forbidden(FOR_OTHER_ACCOUNT)),
            }
        }
        Operation::Create => {
            let saved: Vec<&Bson> = match &call.body {
                Bson::Array(items) => items.iter().collect(),
                body => vec![body],
            };
            for document in saved.into_iter().filter_map(Bson::as_document) {
                // A document without an account is refused by the checks of its model.
                if account_named(document).is_some_and(|user| id_of(Some(user)) != Some(account)) {
                    return Err(Thrown::forbidden(FOR_OTHER_ACCOUNT));
                }
                // Nothing is made with the id of a document another account keeps : the steps of the model would
                // read that one as the document which is saved.
                if let Some(id) = document.get("_id").filter(|id| is_truthy(id))
                    && let Some(theirs) = kept(app, call.model, &doc! { "_id": id.clone() }).await?
                    && !call.reach.holds(call.model, &theirs)
                {
                    return Err(Thrown::forbidden(OTHER_ACCOUNT));
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(last: char) -> ObjectId {
        ObjectId::parse_str(format!("6c00000000000000000000a{last}")).expect("an id")
    }

    #[test]
    fn a_person_reaches_the_documents_of_its_account() {
        let (mine, other) = (id('1'), id('2'));
        let reach = Reach::Account(mine);
        assert_eq!(reach.filter(Model::Secrets), Some(doc! { "user": mine }));
        assert!(reach.holds(Model::Secrets, &doc! { "_id": id('9'), "user": mine }));
        assert!(reach.holds(Model::Secrets, &doc! { "user": mine.to_hex() }), "an id as JSON carries it");
        assert!(!reach.holds(Model::Secrets, &doc! { "_id": id('9'), "user": other }));
        assert!(!reach.holds(Model::Secrets, &doc! { "_id": mine }), "the id of a document is not its account");
        assert!(!reach.holds(Model::Secrets, &doc! { "name": "of nobody" }));
        assert!(!reach.holds(Model::Secrets, &doc! { "user": Bson::Null }));
        // Everything is reached by the root user, the token of the process and API Maker itself.
        assert_eq!(Reach::Everything.filter(Model::Secrets), None);
        assert!(Reach::Everything.holds(Model::Secrets, &doc! { "user": other }));
        assert_eq!(Reach::default(), Reach::Everything);
    }

    #[test]
    fn the_people_of_an_account_are_itself_and_its_developers() {
        let (mine, other) = (id('1'), id('2'));
        let reach = Reach::Account(mine);
        assert_eq!(reach.filter(Model::Users), Some(doc! { "$or": [{ "_id": mine }, { "user": mine }] }));
        assert!(reach.holds(Model::Users, &doc! { "_id": mine, "userType": "ADMIN" }));
        assert!(reach.holds(Model::Users, &doc! { "_id": id('3'), "userType": "DEVELOPER", "user": mine }));
        // A developer reaches itself : its administrator is another account.
        assert!(reach.holds(Model::Users, &doc! { "_id": mine, "userType": "DEVELOPER", "user": other }));
        assert!(!reach.holds(Model::Users, &doc! { "_id": other, "userType": "ADMIN" }));
        assert!(!reach.holds(Model::Users, &doc! { "_id": id('3'), "userType": "DEVELOPER", "user": other }));
    }

    #[test]
    fn filters_and_pipelines_are_kept_to_what_is_reached() {
        let mine = id('1');
        let reach = Reach::Account(mine);
        assert_eq!(reach.within(Model::Groups, Document::new()), doc! { "user": mine });
        // What the caller asked stays a condition of its own : naming another account finds nothing.
        let asked = doc! { "user": id('2'), "$or": [{ "active": true }, { "user": id('2') }] };
        assert_eq!(reach.within(Model::Groups, asked.clone()), doc! { "$and": [asked.clone(), { "user": mine }] });
        assert_eq!(Reach::Everything.within(Model::Groups, asked.clone()), asked);
        let mut pipeline = vec![doc! { "$group": { "_id": "$user" } }];
        reach.first_stage(Model::Groups, &mut pipeline);
        assert_eq!(pipeline, [doc! { "$match": { "user": mine } }, doc! { "$group": { "_id": "$user" } }]);
        let mut whole = vec![doc! { "$limit": 1 }];
        Reach::Everything.first_stage(Model::Groups, &mut whole);
        assert_eq!(whole, [doc! { "$limit": 1 }]);
    }

    #[test]
    fn a_person_asks_the_pages_of_its_own_account_only() {
        let (mine, other) = (id('1'), id('2'));
        let asker = Asker::account(mine, "shop");
        // The path of the page.
        assert!(asker.admit_page(&doc! { "apiPath": "shop" }).is_ok());
        assert!(
            asker.admit_page(&doc! { "apiPath": "shop", "instanceName": "mysql_8", "database": "inventory" }).is_ok()
        );
        for theirs in ["other", "Shop", "shop ", "", "root", "shop/x"] {
            let refused = asker.admit_page(&doc! { "apiPath": theirs }).expect_err(theirs);
            assert_eq!(refused, Thrown::forbidden(PAGE_OF_OTHER_ACCOUNT), "{theirs}");
        }
        // The id of the account in the path, as a text.
        assert!(asker.admit_page(&doc! { "adminUserId": mine.to_hex() }).is_ok());
        assert!(asker.admit_page(&doc! { "adminId": mine.to_hex() }).is_ok());
        assert!(asker.admit_page(&doc! { "adminUserId": other.to_hex() }).is_err());
        assert!(asker.admit_page(&doc! { "adminId": other.to_hex() }).is_err());
        assert!(asker.admit_page(&doc! { "adminId": "no id" }).is_err());
        assert!(
            asker.admit_page(&doc! { "apiPath": "shop", "adminId": other.to_hex() }).is_err(),
            "every account the path names"
        );
        // A page which names no account in its path.
        assert!(asker.admit_page(&doc! {}).is_ok());
        assert!(
            asker.admit_page(&doc! { "id": other.to_hex(), "token": "t" }).is_ok(),
            "an id of something else names no account"
        );
        // An account without a path names no path.
        assert!(Asker::account(mine, "").admit_page(&doc! { "apiPath": "" }).is_err());
        // The root user, the token of the process and API Maker itself ask for any account.
        let all = Asker::everything();
        assert_eq!(all.reach, Reach::Everything);
        for params in
            [doc! { "apiPath": "other" }, doc! { "apiPath": "root" }, doc! { "adminId": other.to_hex() }, doc! {}]
        {
            assert!(all.admit_page(&params).is_ok(), "{params}");
        }
    }

    #[test]
    fn an_account_a_body_names_is_the_one_of_the_person() {
        let (mine, other) = (id('1'), id('2'));
        let asker = Asker::account(mine, "shop");
        assert!(asker.admit_account(Some(&Bson::ObjectId(mine))).is_ok());
        assert!(asker.admit_account(Some(&Bson::String(mine.to_hex()))).is_ok(), "an id as JSON carries it");
        for theirs in [
            Some(Bson::ObjectId(other)),
            Some(Bson::String(other.to_hex())),
            Some(Bson::Null),
            Some(Bson::String(String::new())),
            Some(Bson::Int32(1)),
            None,
        ] {
            let refused = asker.admit_account(theirs.as_ref()).expect_err("another account, or none");
            assert_eq!(refused, Thrown::forbidden(PAGE_OF_OTHER_ACCOUNT), "{theirs:?}");
        }
        assert!(asker.is_own_account(&Bson::ObjectId(mine)) && !asker.is_own_account(&Bson::ObjectId(other)));
        assert!(asker.is_own_path("shop") && !asker.is_own_path("other"));
        let all = Asker::everything();
        assert!(all.admit_account(Some(&Bson::ObjectId(other))).is_ok() && all.admit_account(None).is_ok());
        assert!(all.is_own_account(&Bson::Null) && all.is_own_path("anything"));
        // What the asker reaches is added to a filter of a page.
        assert_eq!(
            asker.within(Model::DatabasesMigrations, doc! { "_id": other }),
            doc! { "$and": [{ "_id": other }, { "user": mine }] }
        );
        assert_eq!(all.within(Model::DatabasesMigrations, doc! { "_id": other }), doc! { "_id": other });
    }

    #[test]
    fn a_body_names_an_account_only_with_a_value() {
        assert_eq!(
            account_named(&doc! { "user": "6c00000000000000000000a1" }),
            Some(&Bson::String("6c00000000000000000000a1".to_owned()))
        );
        for nothing in [doc! {}, doc! { "user": Bson::Null }, doc! { "user": "" }, doc! { "user": Bson::Undefined }] {
            assert_eq!(account_named(&nothing), None, "{nothing}");
        }
    }
}
