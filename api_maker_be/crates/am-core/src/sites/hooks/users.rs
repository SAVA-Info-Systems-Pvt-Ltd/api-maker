//! The people of the installation (`Users`, `UsersMUtils`) : the second factors are only changed by their own
//! pages, only the root user adds an administrator, passwords arrive encrypted for the way and are stored encrypted
//! for the database, an `apiPath` is unique, a new account gets its defaults and its sample data, and a removed
//! account takes everything it owns with it.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use super::common;
use crate::app::App;
use crate::error::Thrown;
use crate::response::Envelope;
use crate::sites::generic::{self, Call, Hooked, Operation, Origin};
use crate::sites::models::Model;
use crate::sites::reach::Reach;

/// `EUserType`
const ADMIN: &str = "ADMIN";
const DEVELOPER: &str = "DEVELOPER";

/// The field of a person which holds what it did of the product tour.
const PRODUCT_TOUR: &str = "productTour";

/// The fields of a person which only their own routes write : the product tour ([`crate::product_tour`]) and the
/// appearance of the panel ([`crate::appearance`]).
const KEPT_BY_THEIR_ROUTES: [&str; 2] = [PRODUCT_TOUR, crate::appearance::FIELD];

/// What the default content of a new account and its sample data are made of (`assets/sample_data.json`).
static SAMPLE: std::sync::LazyLock<Document> =
    std::sync::LazyLock::new(|| match am_value::json::parse(&am_packed::packed!("assets/sample_data.json").text()) {
        Ok(Bson::Document(sample)) => sample,
        _ => Document::new(),
    });

/// The steps which make the sample data of a new account, in their order. None of them needs a database : a new
/// account gets no instance.
pub(crate) fn sample_steps() -> &'static [Bson] {
    SAMPLE.get_array("steps").map(Vec::as_slice).unwrap_or_default()
}

/// The steps which make the sample data of a database, with the sample shop of its tables ([`database_sample_data`]),
/// in their order. Their bodies carry the marks of their place ([`SamplePlace`]).
pub(crate) fn database_steps() -> &'static [Bson] {
    SAMPLE.get_array("databaseSteps").map(Vec::as_slice).unwrap_or_default()
}

/// What the sample data of a new account was before it lost its instance : an instance `mongodb`, the schemas of its
/// database `shop`, and what used them. Never made any more : the accounts made before keep them, and the product tour
/// still finds them there.
pub(crate) fn legacy_steps() -> &'static [Bson] {
    SAMPLE.get_array("legacySteps").map(Vec::as_slice).unwrap_or_default()
}

/// Where the sample data of a database goes : the marks of [`database_steps`] stand for it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SamplePlace<'a> {
    pub(crate) instance: &'a str,
    pub(crate) database: &'a str,
    pub(crate) kind: am_ddl::Kind,
}

impl SamplePlace<'_> {
    /// A text of a step with what the marks of the place stand for : the instance, the database, the schema of the
    /// tables before a dot (`public.` on PostgreSQL, nothing on MongoDB and MySQL) and the key of a row (`_id`, `id`).
    pub(crate) fn fill(&self, text: &str) -> String {
        let schema = self.kind.default_schema().map(|schema| format!("{schema}.")).unwrap_or_default();
        let key = if self.kind == am_ddl::Kind::MongoDb { "_id" } else { "id" };
        text.replace("\u{0}instance", self.instance)
            .replace("\u{0}database", self.database)
            .replace("\u{0}schema.", &schema)
            .replace("\u{0}key", key)
    }

    /// Whether a step is made on this kind of database : a step which names kinds (`kinds`) is made on them only.
    pub(crate) fn takes(&self, step: &Document) -> bool {
        step.get_array("kinds").map_or(true, |kinds| kinds.iter().any(|kind| kind.as_str() == Some(self.kind.name())))
    }

    /// A body of a step with the marks of the place filled, the other marks kept for [`marked`].
    pub(crate) fn placed(&self, value: &Bson) -> Bson {
        match value {
            Bson::String(text) => Bson::String(self.fill(text)),
            Bson::Document(document) => {
                Bson::Document(document.iter().map(|(key, value)| (key.clone(), self.placed(value))).collect())
            }
            Bson::Array(items) => Bson::Array(items.iter().map(|item| self.placed(item)).collect()),
            other => other.clone(),
        }
    }
}

/// The utility class of the sample data (`DefaultUtils`) and its declarations of TypeScript : the code as
/// `assets/sample_data.json` has it, and what the compiler of TypeScript ([`am_tsc::to_declarations`]) makes of it, to
/// the byte. Every new account saves that class, and the compiler holds some 100 MB for ten minutes once it is loaded :
/// a new installation and a new account are declared without it. Code which is not exactly this one is declared by the
/// compiler. A test holds both to the sample data and to the compiler.
const SAMPLE_UTILITY_CLASS: (&str, &str) = (
    concat!(
        "// Reusable helpers. Import from custom code with: require('utils/DefaultUtils').\n",
        "class DefaultUtils {\n",
        "\n",
        "    // Convert a display name into a URL-friendly slug.\n",
        "    slugify(value: string): string {\n",
        "        return (value || '').toLowerCase().trim().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');\n",
        "    }\n",
        "\n",
        "    // Format an integer amount of minor units (cents) as a decimal string.\n",
        "    formatMoney(cents: number): string {\n",
        "        return (Math.round(cents || 0) / 100).toFixed(2);\n",
        "    }\n",
        "\n",
        "}\n",
        "\n",
        "const temp = new DefaultUtils();\n",
        "export = temp;",
    ),
    concat!(
        "declare class DefaultUtils {\n",
        "    slugify(value: string): string;\n",
        "    formatMoney(cents: number): string;\n",
        "}\n",
        "declare const temp: DefaultUtils;\n",
        "export = temp;\n",
    ),
);

/// The declarations of TypeScript of a piece of code which are known without the compiler : the ones of the utility
/// class of the sample data ([`SAMPLE_UTILITY_CLASS`]), for exactly its code.
pub(crate) fn known_declarations(code: &str) -> Option<&'static str> {
    let (sample, declared) = SAMPLE_UTILITY_CLASS;
    (code == sample).then_some(declared)
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if !call.operation.saves() {
        return Ok(None);
    }
    protect_mfa(app, call).await?;
    protect_fields_of_their_routes(app, call).await?;
    only_root_adds_administrators(call)?;
    if let Some(validation) = call.spec().validation {
        common::validate(app, call, validation).await?;
    }
    environments_can_be_built(app, call)?;
    native_languages_can_be_installed(call)?;
    api_path_and_secrets(app, call).await?;
    first_password(call)?;
    Ok(None)
}

/// What a person who still has its first password is told when it sends that password again as its own.
const SAME_FIRST_PASSWORD: &str = "Please choose a password other than the one you signed in with : it works once.";

/// A person who still has its first password (`mustChangePassword` : the default users a file of the settings names)
/// keeps that mark until it has a password of its own : a change which carries another password takes
/// the mark away, one which carries the same password is refused. Nothing else writes the mark : a save drops it, a
/// replacement without a password keeps the stored one. It runs once the password of the body is the text the database
/// keeps ([`api_path_and_secrets`]) : the same password is the same text there.
fn first_password(call: &mut Call) -> Result<(), Thrown> {
    let field = crate::sites::users::MUST_CHANGE_PASSWORD;
    let marked = call.old.as_ref().is_some_and(|old| old.get(field).is_some_and(is_truthy));
    let stored = call.old.as_ref().and_then(|old| old.get_str("password").ok()).map(str::to_owned);
    let operation = call.operation;
    let people: Vec<&mut Document> = match &mut call.body {
        Bson::Array(people) => people.iter_mut().filter_map(Bson::as_document_mut).collect(),
        Bson::Document(person) => vec![person],
        _ => Vec::new(),
    };
    for person in people {
        person.remove(field);
        if !marked || !matches!(operation, Operation::Change | Operation::Replace) {
            continue;
        }
        match person.get_str("password").ok().filter(|password| !password.is_empty()) {
            Some(password) if Some(password) == stored.as_deref() => {
                return Err(Thrown::Errors(vec![doc! { "code": 400, "message": SAME_FIRST_PASSWORD }]));
            }
            Some(_) => {
                person.insert(field, false);
            }
            None if operation == Operation::Replace => {
                person.insert(field, true);
            }
            None => {}
        }
    }
    Ok(())
}

/// The languages of the native code a save sends (`settings.nativeLanguages`) are versions which can be installed :
/// refused in words before anything is saved ([`crate::native_languages::refusal`]).
fn native_languages_can_be_installed(call: &Call) -> Result<(), Thrown> {
    let people: Vec<&Bson> = match &call.body {
        Bson::Array(people) => people.iter().collect(),
        body => vec![body],
    };
    for person in people.into_iter().filter_map(Bson::as_document) {
        if let Some(refused) =
            crate::native_languages::sent_in(person).and_then(|sent| crate::native_languages::refusal(&sent))
        {
            return Err(common::bad_request(refused));
        }
    }
    Ok(())
}

/// The environments of the sandboxes a save sends can be built : a runtime of their family, a version, packages,
/// variables and a Dockerfile which can be. Refused in words before anything is saved.
fn environments_can_be_built(app: &App, call: &Call) -> Result<(), Thrown> {
    let people: Vec<&Bson> = match &call.body {
        Bson::Array(people) => people.iter().collect(),
        body => vec![body],
    };
    for person in people.into_iter().filter_map(Bson::as_document) {
        if let Some(refused) = sandbox_sent(person).and_then(|sandbox| crate::sandbox_env::refusal(app, &sandbox)) {
            return Err(common::bad_request(refused));
        }
    }
    Ok(())
}

/// The settings of the sandboxes a save sends : `settings.sandbox` in the settings, or as paths
/// (`"settings.sandbox.environments": …`), which change only what they name.
fn sandbox_sent(person: &Document) -> Option<Document> {
    let mut sandbox =
        person.get_document("settings").ok().and_then(|settings| settings.get_document("sandbox").ok()).cloned();
    if let Ok(whole) = person.get_document("settings.sandbox") {
        sandbox.get_or_insert_with(Document::new).extend(whole.clone());
    }
    for (key, value) in person {
        if let Some(name) = key.strip_prefix("settings.sandbox.").filter(|name| !name.contains('.')) {
            sandbox.get_or_insert_with(Document::new).insert(name, value.clone());
        }
    }
    sandbox
}

/// `protectMfaFieldsPreHook` : the second factors of a person are changed by their own pages only. A save drops
/// them, a replacement keeps the stored ones.
async fn protect_mfa(app: &App, call: &mut Call) -> Result<(), Thrown> {
    if !is_truthy(&call.body) {
        return Ok(());
    }
    if call.operation == Operation::Replace {
        let Some(id) = call.id.clone().filter(|id| !id.is_empty()) else { return Ok(()) };
        if !matches!(call.body, Bson::Document(_)) {
            return Ok(());
        }
        let stored = generic::find_by_id_in_database(app, Model::Users, &Bson::String(id)).await?;
        if let Some(body) = call.body_document_mut() {
            match stored.as_ref().and_then(|stored| stored.get("mfa")).filter(|mfa| is_truthy(mfa)) {
                Some(mfa) => {
                    body.insert("mfa", mfa.clone());
                }
                None => {
                    body.remove("mfa");
                }
            }
        }
        return Ok(());
    }
    match &mut call.body {
        Bson::Array(people) => {
            for person in people.iter_mut().filter_map(Bson::as_document_mut) {
                person.remove("mfa");
            }
        }
        Bson::Document(person) => {
            person.remove("mfa");
        }
        _ => {}
    }
    Ok(())
}

/// What a person did of the product tour and the appearance it chose are changed by their own routes only
/// ([`KEPT_BY_THEIR_ROUTES`]) : a page which saves a person it read a while ago takes nothing back. A save drops them,
/// a replacement keeps the stored ones.
async fn protect_fields_of_their_routes(app: &App, call: &mut Call) -> Result<(), Thrown> {
    if !is_truthy(&call.body) {
        return Ok(());
    }
    if call.operation == Operation::Replace {
        let Some(id) = call.id.clone().filter(|id| !id.is_empty()) else { return Ok(()) };
        if !matches!(call.body, Bson::Document(_)) {
            return Ok(());
        }
        let stored = generic::find_by_id_in_database(app, Model::Users, &Bson::String(id)).await?;
        if let Some(body) = call.body_document_mut() {
            for field in KEPT_BY_THEIR_ROUTES {
                match stored.as_ref().and_then(|stored| stored.get(field)).filter(|kept| is_truthy(kept)) {
                    Some(kept) => {
                        body.insert(field, kept.clone());
                    }
                    None => {
                        body.remove(field);
                    }
                }
            }
        }
        return Ok(());
    }
    match &mut call.body {
        Bson::Array(people) => {
            people.iter_mut().filter_map(Bson::as_document_mut).for_each(drop_fields_of_their_routes);
        }
        Bson::Document(person) => drop_fields_of_their_routes(person),
        _ => {}
    }
    Ok(())
}

/// Takes out of a save what writes the fields of their own routes : each field, or a path into it.
fn drop_fields_of_their_routes(person: &mut Document) {
    let theirs = |key: &String| {
        KEPT_BY_THEIR_ROUTES
            .iter()
            .any(|field| key == field || key.strip_prefix(field).is_some_and(|rest| rest.starts_with('.')))
    };
    let keys: Vec<String> = person.keys().filter(|key| theirs(key)).cloned().collect();
    for key in keys {
        person.remove(&key);
    }
}

/// `onlyRootAddsAdminUsersPreHook` : nobody registers. An administrator is added by the root user only, also by
/// changing the type of a stored person; an administrator adds its developers. Saves API Maker makes itself are
/// not checked, nor the ones of the token of the process. Who is the root user is said by the person as it is kept
/// today ([`Reach::Everything`]), not by what its token says : the Node.js backend reads the token.
fn only_root_adds_administrators(call: &Call) -> Result<(), Thrown> {
    if call.reach == Reach::Everything {
        return Ok(());
    }
    if !is_truthy(&call.body) {
        return Ok(());
    }
    let old_kind = if call.operation == Operation::Create {
        Bson::Undefined
    } else {
        call.old.as_ref().and_then(|old| old.get("userType")).cloned().unwrap_or(Bson::Undefined)
    };
    let people: Vec<&Bson> = match &call.body {
        Bson::Array(people) => people.iter().collect(),
        body => vec![body],
    };
    for person in people {
        let Bson::Document(person) = person else { continue };
        let kind = person.get("userType").cloned().unwrap_or(Bson::Undefined);
        // A change which does not carry the type leaves it as it is.
        if call.operation != Operation::Create
            && (matches!(kind, Bson::Undefined) || am_value::js::value::strict_equals(&kind, &old_kind))
        {
            continue;
        }
        if matches!(&kind, Bson::String(kind) if kind == DEVELOPER) {
            continue;
        }
        return Err(Thrown::Errors(vec![doc! { "code": 403, "message": "Only the root user can add an admin user." }]));
    }
    Ok(())
}

/// `validationApiPathPreHook` : passwords and the address of git with its credentials re-encrypted for the
/// database, developers belong to an account, an `apiPath` is given and unique, a change keeps the settings it
/// does not carry, the packages of a sandbox are each named once.
async fn api_path_and_secrets(app: &App, call: &mut Call) -> Result<(), Thrown> {
    let secure = call.secure;
    match call.operation {
        Operation::Create => {
            let people: Vec<&mut Document> = match &mut call.body {
                Bson::Array(people) => people.iter_mut().filter_map(Bson::as_document_mut).collect(),
                Bson::Document(person) => vec![person],
                _ => Vec::new(),
            };
            for person in people {
                super::simple::reencrypt_for_database(app, secure, person, "password");
                if person.get("gitUrlWithCredentials").is_some_and(is_truthy) {
                    super::simple::reencrypt_for_database(app, secure, person, "gitUrlWithCredentials");
                }
                if person.get_str("userType").ok() == Some(DEVELOPER) && !person.get("user").is_some_and(is_truthy) {
                    let name = person.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
                    let message = format!("Please provide 'user' property for developer user with name '{name}'.");
                    return Err(Thrown::Errors(vec![doc! { "message": message }]));
                }
            }
            Ok(())
        }
        Operation::Change | Operation::Replace => {
            // What throws on the way is only logged by the Node.js backend : the save goes on.
            match changed_person(app, call).await {
                Ok(()) => Ok(()),
                Err(Swallowed::Refused(thrown)) => Err(thrown),
                Err(Swallowed::Thrown(what)) => {
                    tracing::debug!(what, "a check of a change of a person failed, as it fails in the Node.js backend");
                    Ok(())
                }
            }
        }
        _ => Ok(()),
    }
}

/// How a check of a change ends early.
enum Swallowed {
    /// The change is refused.
    Refused(Thrown),
    /// What JavaScript would throw there, which the Node.js backend catches.
    Thrown(&'static str),
}

async fn changed_person(app: &App, call: &mut Call) -> Result<(), Swallowed> {
    let Some(id) = call.id.clone().filter(|id| !id.is_empty()) else { return Ok(()) };
    let operation = call.operation;
    let user_file_of_git = call.user_file_of_git;
    let secure = call.secure;
    let Some(person) = call.body_document_mut() else { return Err(Swallowed::Thrown("no object")) };
    if person.get("password").is_some_and(is_truthy) {
        super::simple::reencrypt_for_database(app, secure, person, "password");
    }
    if person.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        super::simple::reencrypt_for_database(app, secure, person, "gitUrlWithCredentials");
    }
    let refused = |message: &str| Swallowed::Refused(Thrown::Errors(vec![doc! { "message": message }]));
    if operation == Operation::Change {
        if let Some(api_path) = person.get("apiPath").filter(|path| !matches!(path, Bson::Undefined)).cloned() {
            if !is_truthy(&api_path) {
                return Err(refused("Please provide apiPath."));
            }
            let Bson::String(text) = &api_path else { return Err(Swallowed::Thrown("apiPath.trim is not a function")) };
            if am_value::js::value::trim(text).is_empty() {
                return Err(refused("Please provide apiPath."));
            }
            unique_api_path(app, &id, &api_path).await?;
        }
        keep_settings_not_carried(app, &id, person, user_file_of_git).await?;
    } else {
        let api_path = person.get("apiPath").cloned().unwrap_or(Bson::Undefined);
        if !is_truthy(&api_path) {
            return Err(refused("Please provide apiPath."));
        }
        unique_api_path(app, &id, &api_path).await?;
    }
    let packages =
        am_value::js::value::get_path(&Bson::Document(person.clone()), "settings.sandbox.dependencies.nodeJS").cloned();
    if let Some(packages) = packages.filter(is_truthy) {
        let Bson::Array(packages) = packages else { return Err(Swallowed::Thrown("array.map is not a function")) };
        let names: Vec<Bson> = packages
            .iter()
            .map(|package| {
                package.as_document().and_then(|package| package.get("name")).cloned().unwrap_or(Bson::Undefined)
            })
            .collect();
        let twice = names
            .iter()
            .enumerate()
            .any(|(at, name)| names.iter().skip(at + 1).any(|other| am_value::js::value::strict_equals(name, other)));
        if twice {
            return Err(refused("Please provide unique Sandbox Dependencies Name."));
        }
    }
    Ok(())
}

/// `checkForUniqueAPIPathForUpdateAndReplace` : no other person has this `apiPath`.
async fn unique_api_path(app: &App, id: &str, api_path: &Bson) -> Result<(), Swallowed> {
    let filter = doc! { "apiPath": api_path.clone(), "_id": { "$nin": [id] } };
    let filter = generic::cast_filter(Model::Users, &filter).map_err(|_| Swallowed::Thrown("cast"))?;
    let found = app.find(crate::app::collection::USERS, filter).await.map_err(|_| Swallowed::Thrown("read"))?;
    if found.is_empty() {
        Ok(())
    } else {
        Err(Swallowed::Refused(Thrown::Errors(vec![doc! { "message": "Please provide unique apiPath." }])))
    }
}

/// `keepSettingsTheRequestDoesNotCarry` : a page saves the part of `settings` it owns, the stored keys it does not
/// send stay. The file of the admin user of a git branch is the whole person.
async fn keep_settings_not_carried(
    app: &App,
    id: &str,
    person: &mut Document,
    user_file_of_git: bool,
) -> Result<(), Swallowed> {
    let Some(Bson::Document(sent)) = person.get("settings") else { return Ok(()) };
    if user_file_of_git {
        return Ok(());
    }
    let sent = sent.clone();
    let stored = generic::find_by_id_in_database(app, Model::Users, &Bson::String(id.to_owned()))
        .await
        .map_err(|_| Swallowed::Thrown("read"))?;
    let Some(Bson::Document(kept)) = stored.as_ref().and_then(|stored| stored.get("settings")).cloned() else {
        return Ok(());
    };
    let mut merged = kept;
    for (key, value) in sent {
        merged.insert(key, value);
    }
    person.insert("settings", merged);
    Ok(())
}

/// The steps after a route.
#[am_boxed::boxed]
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let succeeded = answer.get("success").is_some_and(is_truthy) && answer.get("data").is_some_and(is_truthy);
    match call.operation {
        // `adminOrDeveloperUserDeleted`
        Operation::Remove if succeeded => {
            if let Some(Bson::Document(person)) = answer.get("data").cloned() {
                remove_data_of(app, &person, true, false, true).await?;
                // What it installed for its native code and nobody else wants leaves every server.
                crate::native_languages::after_remove(app, &person).await;
                // Its sessions end, and the ones of the developers of a removed account.
                crate::sites::users::sessions::after_person_removed(app, &person, call.person.as_ref()).await;
            }
        }
        // `adminUserUpdated` : the sandboxes of the account are made anew, unless the request says not to.
        Operation::Change | Operation::Replace if succeeded => {
            let publish = call
                .query
                .get("publishClusterEvent")
                .map(|value| to_text(value).to_lowercase())
                .is_none_or(|value| value != "false");
            // A replacement answers what the database said of it, without the id : the person is the one of the
            // address. (The Node.js backend reads the id of that answer and fails every replacement there.)
            let id = answer
                .get_document("data")
                .ok()
                .and_then(|data| data.get("_id"))
                .cloned()
                .or_else(|| call.id.clone().map(Bson::String));
            if publish && let Some(id) = id.clone() {
                sandboxes_changed(app, call.old.as_ref(), &id).await?;
            }
            // A person deactivated, or whose password changed : their sessions end.
            if let (Some(old), Some(id)) = (call.old.as_ref(), id.as_ref()) {
                crate::sites::users::sessions::after_person_saved(app, old, id, call.person.as_ref()).await;
            }
            // Every server installs the versions of the languages the account wants for its native code, and lets go
            // of the ones nobody wants any more.
            if let Some(id) = id {
                crate::native_languages::after_save(app, call.old.as_ref(), &id).await;
            }
        }
        _ => {}
    }
    // `deletePassAndEncryptGitCredentials` : what a person is answered with.
    if matches!(
        call.operation,
        Operation::ById
            | Operation::All
            | Operation::Query
            | Operation::Change
            | Operation::Replace
            | Operation::Remove
    ) {
        for_the_caller(app, call.secure, answer);
    }
    // `userCreated` : the defaults of a new account and its sample data.
    if call.operation == Operation::Create && succeeded && call.origin != Origin::GitPull {
        let skip = call.body.as_document().and_then(|body| body.get("skipDefaultCreation")).is_some_and(is_truthy);
        if !skip {
            // `insertDefaultData` (the Add User dialog) : the sample data unless the creation says no. A creation
            // which does not say gets it.
            let sample = call.body.as_document().and_then(|body| body.get("insertDefaultData")).is_none_or(is_truthy);
            let people: Vec<Document> = match answer.get("data") {
                Some(Bson::Array(people)) => people.iter().filter_map(Bson::as_document).cloned().collect(),
                Some(Bson::Document(person)) => vec![person.clone()],
                _ => Vec::new(),
            };
            for person in people {
                let kind = person.get_str("userType").unwrap_or_default();
                if kind == ADMIN || kind == DEVELOPER {
                    created(app, &person, sample).await?;
                }
            }
        }
    }
    if call.operation == Operation::Change {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}

/// What a person is answered with : without its password, its address of git encrypted for the way (as it is inside
/// the encrypted channel of the panel), its second factors without their secrets.
fn for_the_caller(app: &App, secure: bool, answer: &mut Envelope) {
    if !generic::has_data(answer) {
        return;
    }
    let mut each = |person: &mut Document| {
        if person.get("password").is_some_and(is_truthy) {
            person.remove("password");
        }
        if person.get("gitUrlWithCredentialsDecrypted").is_some_and(is_truthy) {
            person.remove("gitUrlWithCredentialsDecrypted");
        }
        if let Some(stored) = person.get("gitUrlWithCredentials").filter(|stored| is_truthy(stored)).map(to_text) {
            let plain =
                am_crypto::fixed_iv::decrypt(&stored, &app.settings.am.pass_db_encrypt_decrypt).unwrap_or_default();
            let sent = crate::sites::for_the_panel(app, secure, &plain).unwrap_or_default();
            person.insert("gitUrlWithCredentials", sent);
        }
        strip_mfa_secrets(person);
    };
    match answer.get_mut("data") {
        Some(Bson::Array(people)) => people.iter_mut().filter_map(Bson::as_document_mut).for_each(&mut each),
        Some(Bson::Document(person)) => each(person),
        _ => {}
    }
}

/// `stripMfaSecrets` : the state of the second factors, without the secret of the authenticator and the hashes of
/// the recovery codes.
pub(crate) fn strip_mfa_secrets(person: &mut Document) {
    let Some(Bson::Document(mfa)) = person.get("mfa").filter(|mfa| is_truthy(mfa)).cloned() else { return };
    let field = |name: &str| mfa.get(name).cloned().unwrap_or(Bson::Undefined);
    person.insert(
        "mfa",
        doc! {
            "totpEnabled": mfa.get("totpEnabled").is_some_and(is_truthy),
            "totpConfirmedAt": field("totpConfirmedAt"),
            "recoveryCodesGeneratedAt": field("recoveryCodesGeneratedAt"),
            "lastVerifiedAt": field("lastVerifiedAt"),
            "lastVerifiedMethod": field("lastVerifiedMethod"),
        },
    );
}

/// `userCreated` : a default secret, group and API user, the sample data when `sample` says so (custom APIs, an auth
/// provider, a WebSocket event, a utility class…), the hashes of the sandbox. The secret, the group and the API user are
/// made either way. No instance is made : the sample data of a database comes with the database
/// ([`database_sample_data`]).
pub(crate) async fn created(app: &Arc<App>, person: &Document, sample: bool) -> Result<(), Thrown> {
    // The id as JSON has it : what the defaults are saved with is checked as JSON.
    let id = person.get("_id").map_or(Bson::Undefined, |id| Bson::String(to_text(id)));
    // `createDefaultSecret`. The group and the API user do not need it : they are made when it fails, and its
    // failure is told once they are.
    let secret = default_secret(app, &id).await;
    // `createDefaultGroup`
    let everything = doc! {
        "allInstances": true, "allDatabases": true, "allCollections": true, "allInstanceApis": true, "allFields": true,
        "allCustomApis": true, "allSystemApis": true, "allEvents": true, "allSchedulers": true, "allWebSocketEvents": true,
    };
    let group =
        save(app, Model::Groups, doc! { "user": id.clone(), "name": "Default", "apisRegex": everything }).await?;
    // `createDefaultAPIUser`
    let group_name = group.as_document().and_then(|group| group.get("name")).cloned().unwrap_or(Bson::Undefined);
    let api_user = doc! {
        "user": id.clone(), "name": "Default", "enablePasswordPath": true,
        "apiUserPasswordPath": "common.apiUserPasswords.default", "username": "default", "groupNames": [group_name],
    };
    save(app, Model::ApiUsers, api_user).await?;
    // The panel asks this person once, at its first sign in. A person made before this field never is.
    if let Err(thrown) = ask_about_the_tour(app, &id).await {
        tracing::error!(?thrown, "the first question of the product tour could not be noted");
    }
    // `SampleDataCUtils.createDefaultSampleData` : never fails the creation of the account.
    if sample {
        sample_data(app, &id).await;
    }
    secret
}

/// Notes on a new person that the panel asks it about the product tour.
async fn ask_about_the_tour(app: &App, user: &Bson) -> Result<(), Thrown> {
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": user.clone() })?;
    let set = doc! { format!("{PRODUCT_TOUR}.ask"): true };
    generic::documents(app, Model::Users)
        .await
        .update_one(filter, doc! { "$set": set })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Users).await;
    Ok(())
}

/// `createDefaultSecret` : the default secret of an account, made when it has no secret (when it has some, one of
/// them is made its default). Its nonce and its secrets are new for every account.
async fn default_secret(app: &Arc<App>, id: &Bson) -> Result<(), Thrown> {
    if super::secrets::ensure_default(app, id).await? {
        return Ok(());
    }
    let code = crate::sites::defaults::code_of("SECRET_JSON", None, &app.settings.am.default_creation.api_user_pass)
        .unwrap_or_default();
    let keys_code =
        am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, &code, &app.settings.am.pass_communication)
            .map_err(|error| Thrown::exception(error.to_string()))?;
    save(app, Model::Secrets, doc! { "user": id.clone(), "name": "Default", "keysCode": keys_code, "isDefault": true })
        .await?;
    Ok(())
}

/// Every administrator and developer has a default secret : the accounts without one get it ([`default_secret`]),
/// under [`crate::startup::DEFAULT_USERS_LOCK`] (two servers of a new installation which start at the same moment
/// would each make one). The accounts it could not be made for, by name, with why.
///
/// # Errors
///
/// What the database said of the accounts or of their secrets.
pub(crate) async fn default_secrets(app: &Arc<App>) -> Result<Vec<(String, Thrown)>, String> {
    use crate::startup::{DEFAULT_USERS_LOCK, DEFAULT_USERS_LOCK_HOLD};
    crate::locks::holding(&app.events, DEFAULT_USERS_LOCK, DEFAULT_USERS_LOCK_HOLD, make_default_secrets(app)).await
}

async fn make_default_secrets(app: &Arc<App>) -> Result<Vec<(String, Thrown)>, String> {
    let failed = |error: am_internal_db::Error| error.to_string();
    let secrets = generic::documents(app, Model::Secrets).await;
    let with_default = secrets.distinct("user", doc! { "isDefault": true }).await.map_err(failed)?;
    let people = generic::documents(app, Model::Users).await;
    let filter = doc! { "userType": { "$in": [ADMIN, DEVELOPER] }, "_id": { "$nin": with_default } };
    let mut cursor = people.find(filter).projection(doc! { "_id": 1, "name": 1 }).await.map_err(failed)?;
    let mut without = Vec::new();
    while cursor.advance().await.map_err(failed)? {
        without.push(cursor.deserialize_current().map_err(|error| error.to_string())?);
    }
    let mut not_made = Vec::new();
    for person in without {
        let Some(id) = person.get("_id") else { continue };
        if let Err(thrown) = default_secret(app, &Bson::String(to_text(id))).await {
            not_made.push((person.get("name").map(to_text).unwrap_or_else(|| to_text(id)), thrown));
        }
    }
    Ok(not_made)
}

/// Saves a document of a model through its route, as API Maker saves its own (`MongooseModelUtils.post` without a
/// request), and gives what was saved.
async fn save(app: &Arc<App>, model: Model, body: Document) -> Result<Bson, Thrown> {
    let mut call = Call::new(model, Operation::Create);
    call.body = Bson::Document(body);
    call.origin = Origin::Internal;
    common::internal(app, call).await
}

/// The sample data of a new account, each resource on its own : one which fails is logged and left out.
async fn sample_data(app: &Arc<App>, user: &Bson) {
    for step in sample_steps().iter().filter_map(Bson::as_document) {
        if let Err((label, thrown)) = save_step(app, user, step, None).await {
            tracing::error!(%label, ?thrown, "SampleDataCUtils: failed to create a sample resource");
        }
    }
}

/// The sample data of a database which holds the sample shop (`product_tour::tour_data`, made by the Database
/// Installer with "Insert default data") : its login of customers, its custom APIs, hooks, event and migration
/// script, each saved on its own. What could not be saved, by label, with why : the others are made.
pub(crate) async fn database_sample_data(app: &Arc<App>, user: &Bson, place: SamplePlace<'_>) -> Vec<(String, Thrown)> {
    let mut failed = Vec::new();
    for step in database_steps().iter().filter_map(Bson::as_document).filter(|step| place.takes(step)) {
        if let Err((label, thrown)) = save_step(app, user, step, Some(place)).await {
            tracing::error!(%label, ?thrown, "the sample data of a database could not be made");
            failed.push((label, thrown));
        }
    }
    failed
}

/// Saves a step of the sample data on an account, at its place when it is the step of a database.
async fn save_step(
    app: &Arc<App>,
    user: &Bson,
    step: &Document,
    place: Option<SamplePlace<'_>>,
) -> Result<(), (String, Thrown)> {
    let label = step.get_str("label").unwrap_or_default().to_owned();
    let Some(model) = Model::of_collection(step.get_str("model").unwrap_or_default()) else { return Ok(()) };
    let Some(body) = step.get("body") else { return Ok(()) };
    let body = place.map_or_else(|| body.clone(), |place| place.placed(body));
    let Bson::Document(mut body) = marked(&body, user) else { return Ok(()) };
    // The order of a migration script is unique on an account : the script of a database comes after the others (a
    // second database with default data has one too).
    if model == Model::DatabasesMigrations && place.is_some() {
        let scripts = common::of_account(app, model, user).await.map_err(|thrown| (label.clone(), thrown))?;
        let order_of = |script: &Document| match script.get("order") {
            Some(Bson::Int32(order)) => i64::from(*order),
            Some(Bson::Int64(order)) => *order,
            Some(Bson::Double(order)) => format!("{}", order.floor()).parse().unwrap_or(0),
            _ => 0,
        };
        let last = scripts.iter().map(order_of).max().unwrap_or(0);
        body.insert("order", last + 1);
    }
    // A migration script saved as executed (`isScriptExecutedCalculated`) is noted so on the account : the panel does
    // not offer it at every sign in.
    let executed = model == Model::DatabasesMigrations && body.get("isScriptExecutedCalculated").is_some_and(is_truthy);
    let name = body.get_str("name").unwrap_or_default().to_owned();
    save(app, model, body).await.map_err(|thrown| (label.clone(), thrown))?;
    if executed {
        executed_on_account(app, user, &name).await.map_err(|thrown| (label, thrown))?;
    }
    Ok(())
}

/// Notes a migration script of the account as executed (`executedMigrationScripts`), as a run of it does.
async fn executed_on_account(app: &Arc<App>, user: &Bson, name: &str) -> Result<(), Thrown> {
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": user.clone() })?;
    let set = doc! { format!("executedMigrationScripts.{name}"): true, "updatedAt": bson::DateTime::now() };
    generic::documents(app, Model::Users)
        .await
        .update_one(filter, doc! { "$set": set })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    generic::written(app, Model::Users).await;
    Ok(())
}

/// A body of the sample data with what its marks stand for : the account, a new guid, a new id.
fn marked(value: &Bson, user: &Bson) -> Bson {
    match value {
        Bson::String(text) if text == "\u{0}user" => user.clone(),
        Bson::String(text) if text == "\u{0}guid" => Bson::String(crate::sites::new_guid()),
        Bson::String(text) if text == "\u{0}objectId" => Bson::String(bson::oid::ObjectId::new().to_hex()),
        Bson::Document(document) => {
            Bson::Document(document.iter().map(|(key, value)| (key.clone(), marked(value, user))).collect())
        }
        Bson::Array(items) => Bson::Array(items.iter().map(|item| marked(item, user)).collect()),
        other => other.clone(),
    }
}

/// `adminUserUpdated` : when the settings of the sandboxes of an account changed, its sandboxes are made anew on every
/// server, and the images of its environments are built there in the background (`crate::sandbox_env::prepare_account`).
/// The images are named after what they are made of : nothing about them is kept with the account. How many sandboxes
/// there are, how long an idle one stays and what the Edge Functions run in make none anew : the sandboxes follow the
/// first two at their next run and minute, the functions the last one ([`crate::sandbox_env::makes_sandboxes_anew`]).
async fn sandboxes_changed(app: &Arc<App>, old: Option<&Document>, id: &Bson) -> Result<(), Thrown> {
    let filter = generic::cast_filter(Model::Users, &doc! { "_id": id.clone() })?;
    let Some(person) = app.find_one(crate::app::collection::USERS, filter).await? else {
        return Err(common::read_of_nothing("null", "settings"));
    };
    fn sandbox_of(person: Option<&Document>) -> Option<&Bson> {
        person.and_then(|person| person.get_document("settings").ok()).and_then(|settings| settings.get("sandbox"))
    }
    if crate::sandbox_env::makes_sandboxes_anew(sandbox_of(old), sandbox_of(Some(&person))) {
        app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", serde_json::json!({ "adminId": to_text(id) })).await;
    }
    Ok(())
}

/// What an account owns, removed with it (`deleteUsersDataFromDatabase`) : its developers with what they own, its
/// running schedulers stopped, its sandboxes, its kept answers, and its documents in every model.
fn remove_data_of<'a>(
    app: &'a Arc<App>,
    person: &'a Document,
    developers_too: bool,
    from_git: bool,
    internal_keys_too: bool,
) -> futures_util::future::BoxFuture<'a, Result<(), Thrown>> {
    Box::pin(async move {
        // Only an account with an id has documents : a filter on nothing would find the documents of nobody, which
        // are not this account's to remove.
        let id = match person.get("_id") {
            Some(Bson::ObjectId(id)) => Bson::ObjectId(*id),
            Some(Bson::String(id)) if bson::oid::ObjectId::parse_str(id).is_ok() => Bson::String(id.clone()),
            _ => {
                tracing::warn!("a removed person without an id : nothing it owns is removed");
                return Ok(());
            }
        };
        if developers_too {
            for developer in common::of_account(app, Model::Users, &id).await? {
                remove_data_of(app, &developer, true, false, internal_keys_too).await?;
                let filter = generic::cast_filter(
                    Model::Users,
                    &doc! { "_id": developer.get("_id").cloned().unwrap_or(Bson::Undefined) },
                )?;
                generic::documents(app, Model::Users)
                    .await
                    .find_one_and_delete(filter)
                    .await
                    .map_err(|error| Thrown::exception(error.to_string()))?;
                generic::written(app, Model::Users).await;
            }
        }
        // The schedulers which run stop.
        let schedulers = common::of_account(app, Model::Schedulers, &id).await?;
        // What was kept of the runs of each has nothing to belong to any more (a scheduler removed by its own route
        // takes them with it).
        let runs: Vec<String> = schedulers
            .iter()
            .filter_map(|scheduler| scheduler.get("_id").map(to_text))
            .flat_map(|scheduler| {
                [
                    format!("AM:important:scheduler-runs:{scheduler}"),
                    format!("AM:important:scheduler-runs-now:{scheduler}"),
                ]
            })
            .collect();
        crate::kv::remove(app, &runs.iter().map(String::as_str).collect::<Vec<_>>()).await;
        for scheduler in schedulers.into_iter().filter(|scheduler| scheduler.get("active").is_some_and(is_truthy)) {
            let scheduler_id = scheduler.get("_id").cloned().unwrap_or(Bson::Undefined);
            let filter = generic::cast_filter(Model::Schedulers, &doc! { "_id": scheduler_id.clone() })?;
            (generic::documents(app, Model::Schedulers)
                .await
                .update_one(filter, doc! { "$set": { "isRunning": false } }))
            .await
            .map_err(|error| Thrown::exception(error.to_string()))?;
            generic::written(app, Model::Schedulers).await;
            let message =
                serde_json::json!({ "_id": to_text(&scheduler_id), "name": scheduler.get("name").map(to_text) });
            app.events.publish("SCHEDULER_UPDATED", &message.to_string()).await;
        }
        let admin = to_text(&id);
        app.events.cluster_event("REMOVE_SANDBOX_OF_ADMIN_USER", serde_json::json!({ "adminId": admin })).await;
        app.answers.remove(&format!("AM:temp:user:{admin}:*")).await;
        if internal_keys_too {
            let api_path = person.get("apiPath").map_or_else(|| "undefined".to_owned(), to_text);
            // With the keys the Node.js backend removes : the last run of its test cases, and what the builds of the
            // images of its environments said.
            let patterns = [
                format!("AM:temp:internal:{admin}:*"),
                format!("AM:important:auto-increment:{api_path}:*"),
                format!("AM:temp:internal:test-run-last:{admin}"),
                format!("AM:important:sandbox-build:{admin}|*"),
            ];
            for pattern in patterns {
                let keys = crate::kv::listed(app, &pattern).await;
                crate::kv::remove(app, &keys.iter().map(String::as_str).collect::<Vec<_>>()).await;
            }
        }
        let mut models = vec![
            Model::AdminDashboards,
            Model::AmEvents,
            Model::AmTestCases,
            Model::ApiUsers,
            Model::DatabasesMigrations,
            Model::CustomApis,
            Model::Groups,
            Model::InstanceApiSettings,
            Model::InstanceApiHooks,
            Model::InstanceHooks,
            Model::DatabaseHooks,
            Model::CollectionHooks,
            Model::Instances,
            Model::LogProfiles,
            Model::Schedulers,
            Model::Schemas,
            Model::SystemApiSettings,
            Model::SystemApiHooks,
            Model::UtilityClasses,
            Model::WebSocketEvents,
            Model::ProcessInitializers,
            Model::TokenGenerators,
        ];
        if !from_git {
            models.extend([
                Model::Secrets,
                Model::AmApiTestingStates,
                Model::AmSecurityReports,
                Model::AmSystemLogs,
                Model::DeploymentHooks,
                Model::EngineHooks,
                Model::LocalClientSyncTokens,
            ]);
        }
        if app.logs.database(app).await.is_some() {
            models.push(Model::Logs);
        }
        for model in models {
            // `removeDocuments` : a model which can not be cleaned is logged, the others are cleaned.
            if let Err(thrown) = common::delete_many(app, model, doc! { "user": id.clone() }).await {
                tracing::error!(?model, ?thrown, "[Error] : Error while removing docs of model");
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every account gets a default secret of its own : no two get the same nonce or secrets, and no mark is left.
    #[test]
    fn the_default_secret_of_every_account_is_its_own() {
        let code = |pass: &str| crate::sites::defaults::code_of("SECRET_JSON", None, pass).unwrap_or_default();
        let (first, second) = (code("pass-of-the-settings"), code("pass-of-the-settings"));
        assert!(!first.contains('\u{0}'), "a mark is left");
        assert_ne!(first, second);
        assert!(first.contains("default: 'pass-of-the-settings',"));
        let nonce = |code: &str| code.lines().find(|line| line.contains("nonce:")).unwrap_or_default().to_owned();
        assert_ne!(nonce(&first), nonce(&second));
    }

    /// The bodies of the sample data keep no mark : the ids made by chance are new for every account. The steps of a
    /// database keep none either, on every kind of database, once their place is filled.
    #[test]
    fn the_sample_data_keeps_no_mark() {
        let user = Bson::String("6c0000000000000000000e01".to_owned());
        let steps = sample_steps();
        assert!(steps.len() > 10);
        let marked_steps: Vec<Bson> = steps.iter().map(|step| marked(step, &user)).collect();
        let text = am_value::json::to_string(&Bson::Array(marked_steps));
        assert!(!text.contains("\\u0000"), "a mark is left");
        assert!(database_steps().len() > 10);
        // The ids of the hooks of a database are new every time.
        let place = SamplePlace { instance: "pg_one", database: "app_db", kind: am_ddl::Kind::MongoDb };
        let ids = || {
            let placed: Vec<Bson> = database_steps().iter().map(|step| marked(&place.placed(step), &user)).collect();
            am_value::json::to_string(&Bson::Array(placed))
        };
        assert_ne!(ids(), ids(), "the ids made by chance are new every time");
        for kind in [am_ddl::Kind::MongoDb, am_ddl::Kind::PostgreSql, am_ddl::Kind::MySql, am_ddl::Kind::MariaDb] {
            let place = SamplePlace { instance: "pg_one", database: "app_db", kind };
            let placed: Vec<Bson> = database_steps()
                .iter()
                .filter(|step| step.as_document().is_some_and(|step| place.takes(step)))
                .map(|step| marked(&place.placed(step), &user))
                .collect();
            let text = am_value::json::to_string(&Bson::Array(placed));
            assert!(!text.contains("\\u0000"), "{kind:?} : a mark is left");
            assert!(text.contains("/pg_one/login") && text.contains("pg_one_db_login"), "{kind:?}");
            let table = if kind == am_ddl::Kind::PostgreSql { "'public.orders'" } else { "'orders'" };
            assert!(text.contains(table), "{kind:?}");
            assert_eq!(text.contains("collection-copy"), kind == am_ddl::Kind::MongoDb, "{kind:?}");
        }
    }

    /// A new account gets no instance : nothing of its sample data names one.
    #[test]
    fn the_sample_data_of_an_account_has_no_instance() {
        for step in sample_steps().iter().filter_map(Bson::as_document) {
            let label = step.get_str("label").unwrap_or_default();
            assert_ne!(step.get_str("model").ok(), Some(crate::app::collection::INSTANCES), "{label}");
            let text = am_value::json::to_string(step.get("body").expect("a body"));
            assert!(!text.contains("instance: 'mongodb'") && !text.contains("\"instanceName\""), "{label}");
        }
    }

    /// The names of the events of the sample data, at each place, as they are saved.
    fn event_names(places: &[SamplePlace<'_>]) -> Vec<String> {
        let name = |step: &Bson| -> Option<String> {
            let step = step.as_document()?;
            if step.get_str("model").ok() != Some(crate::app::collection::EVENTS) {
                return None;
            }
            step.get_document("body").ok()?.get_str("name").ok().map(str::to_owned)
        };
        let mut names: Vec<String> = legacy_steps().iter().chain(sample_steps()).filter_map(name).collect();
        for place in places {
            let steps = database_steps().iter().filter(|step| step.as_document().is_some_and(|step| place.takes(step)));
            names.extend(steps.filter_map(|step| name(&place.placed(step))));
        }
        names
    }

    /// No name of an event of the sample data holds another one (the rule of the save of an event), whatever databases
    /// an account installs : the Database Installer names a second database of an engine `postgres_2`, and the event
    /// `Shop Counts postgres` was held by `Shop Counts postgres_2`.
    #[test]
    fn the_events_of_the_sample_data_of_many_databases_can_all_be_saved() {
        use crate::db_installer::{check_name, free_name};
        // The names the installer gives, one database after the other, and names a person gives.
        let mut taken: Vec<String> = Vec::new();
        for base in ["postgres", "postgres", "postgres", "mysql", "mongodb", "mongodb"] {
            let name = free_name(base, &taken);
            taken.push(name);
        }
        taken.extend(["my_postgres", "postgres_2_old", "pg", "Shop", "m1", "m11"].map(str::to_owned));
        assert!(taken.iter().all(|name| check_name(name).is_ok()), "{taken:?}");
        assert!(taken.contains(&"postgres_2".to_owned()) && taken.contains(&"postgres_3".to_owned()), "{taken:?}");
        let kinds = [am_ddl::Kind::PostgreSql, am_ddl::Kind::MySql, am_ddl::Kind::MongoDb, am_ddl::Kind::MariaDb];
        let places: Vec<SamplePlace<'_>> = taken
            .iter()
            .zip(kinds.iter().cycle())
            .map(|(instance, kind)| SamplePlace { instance, database: "app_db", kind: *kind })
            .collect();
        let names = event_names(&places);
        assert!(names.iter().any(|name| name == "Shop Counts - postgres_2 - tables"), "{names:?}");
        assert!(names.len() > taken.len(), "{names:?}");
        // Each event, at each place, passes the checks of its save (the characters of its name among them).
        let user = Bson::String("6c0000000000000000000e01".to_owned());
        for place in &places {
            for step in database_steps().iter().filter_map(Bson::as_document).filter(|step| place.takes(step)) {
                if step.get_str("model").ok() != Some(crate::app::collection::EVENTS) {
                    continue;
                }
                let Bson::Document(mut body) = marked(&place.placed(step.get("body").expect("a body")), &user) else {
                    panic!("a body")
                };
                body.insert("guid", crate::sites::new_guid());
                // What the save compiles before its checks.
                for listener in body.get_array_mut("eventListeners").expect("listeners").iter_mut() {
                    if let Bson::Document(listener) = listener {
                        listener.insert("apiCodeStrJS", "module.exports = main;");
                    }
                }
                let checked = crate::validation::validate("MongooseAmEvents", &Bson::Document(body), true);
                assert!(checked.is_ok(), "{} : {checked:?}", place.instance);
            }
        }
        for (index, name) in names.iter().enumerate() {
            for other in &names[index + 1..] {
                assert!(!super::super::events::names_clash(name, other), "{name:?} and {other:?}");
            }
        }
        // The rule itself : one name in the other, either way.
        assert!(super::super::events::names_clash("Shop Counts postgres", "Shop Counts postgres_2"));
        assert!(super::super::events::names_clash("Shop Counts postgres_2", "Shop Counts postgres"));
        assert!(!super::super::events::names_clash(
            "Shop Counts - postgres - tables",
            "Shop Counts - postgres_2 - tables"
        ));
    }

    /// The code of the sample data reads its secrets with the system API : the scan of the security report finds no
    /// secret written in it, in the steps of an account or of a database.
    #[test]
    fn the_code_of_the_sample_data_has_no_secret_written_in_it() {
        let place = SamplePlace { instance: "mongodb", database: "app_db", kind: am_ddl::Kind::MongoDb };
        let steps = sample_steps().iter().cloned().chain(database_steps().iter().map(|step| place.placed(step)));
        let mut codes = Vec::new();
        for step in steps {
            let mut texts = Vec::new();
            collect_texts(step.as_document().and_then(|step| step.get("body")).expect("a body"), &mut texts);
            codes.extend(texts.into_iter().filter(|text| text.contains("import * as T from 'types'")));
        }
        assert!(codes.len() > 20, "{}", codes.len());
        for code in codes {
            let found = crate::security::code::scanner::hard_coded(&code, am_sandbox::Family::JavaScript);
            assert!(found.is_empty(), "{found:?} in {code}");
            for written in ["sample-refresh-token", "sample-access-token", "secret123"] {
                assert!(!code.contains(written), "{written} in {code}");
            }
        }
    }

    fn collect_texts(value: &Bson, into: &mut Vec<String>) {
        match value {
            Bson::String(text) => into.push(text.clone()),
            Bson::Document(document) => document.values().for_each(|value| collect_texts(value, into)),
            Bson::Array(items) => items.iter().for_each(|value| collect_texts(value, into)),
            _ => {}
        }
    }

    /// The utility class of the sample data is declared without the compiler of TypeScript, as the compiler declares
    /// it : a new installation, and every new account, would load the compiler for it (some 100 MB for ten minutes).
    /// A change of the class in `assets/sample_data.json` is a change of [`SAMPLE_UTILITY_CLASS`] too : this test
    /// says what the compiler makes of the new code.
    #[test]
    fn the_sample_utility_class_is_declared_as_the_compiler_declares_it() {
        let steps = SAMPLE.get_array("steps").map(Vec::as_slice).unwrap_or_default();
        let codes: Vec<&str> = steps
            .iter()
            .filter_map(Bson::as_document)
            .filter(|step| step.get_str("model").ok() == Some(crate::app::collection::UTILITY_CLASSES))
            .filter_map(|step| step.get_document("body").ok()?.get_str("utilityClassCode").ok())
            .collect();
        assert_eq!(codes.len(), 1, "the sample data has one utility class");
        for code in codes {
            let compiled = am_tsc::to_declarations(code);
            let Some(known) = known_declarations(code) else {
                panic!(
                    "SAMPLE_UTILITY_CLASS is not the utility class of the sample data : {code:?} is declared {compiled:?}"
                )
            };
            assert_eq!(Ok(known.to_owned()), compiled);
        }
        // Code which is not exactly the sample's is the compiler's to declare.
        assert_eq!(known_declarations(&format!("{} ", SAMPLE_UTILITY_CLASS.0)), None);
        assert_eq!(known_declarations(""), None);
    }

    /// A new account gets its default secret, group and API user whatever its creation says, and the sample data
    /// unless the creation says `insertDefaultData: false` (the Add User dialog). Runs when `AM_TEST_MONGODB` and
    /// `AM_TEST_REDIS` name a scratch database and a Redis (`crate::testing::installation`).
    #[tokio::test]
    async fn a_new_account_gets_the_sample_data_unless_its_creation_says_no() {
        let Some((app, _root)) = crate::testing::installation("users_default_data").await else { return };
        let root = crate::testing::person(&app, "ROOT", "root@example.com", "the root password").await;
        // How many documents of each model the sample data makes.
        let mut sample: Vec<(Model, usize)> = Vec::new();
        let steps = SAMPLE.get_array("steps").map(Vec::as_slice).unwrap_or_default();
        for model in steps
            .iter()
            .filter_map(Bson::as_document)
            .filter_map(|step| Model::of_collection(step.get_str("model").unwrap_or_default()))
        {
            match sample.iter_mut().find(|(of, _)| *of == model) {
                Some((_, count)) => *count += 1,
                None => sample.push((model, 1)),
            }
        }
        assert!(sample.iter().any(|(model, _)| *model == Model::CustomApis), "{sample:?}");
        for (name, insert) in [("ada", None), ("bob", Some(true)), ("eve", Some(false))] {
            let email = format!("{name}@example.com");
            let mut body =
                doc! { "name": name, "email": email.as_str(), "apiPath": name, "userType": ADMIN, "active": true };
            if let Some(insert) = insert {
                body.insert("insertDefaultData", insert);
            }
            let mut call = Call::new(Model::Users, Operation::Create);
            call.person = Some(root.clone());
            call.body = Bson::Document(body);
            let answer = generic::run(&app, &mut call).await;
            let id = answer
                .get_document("data")
                .ok()
                .and_then(|person| person.get("_id"))
                .map(|id| Bson::String(to_text(id)))
                .unwrap_or_else(|| panic!("{name} is not made : {answer}"));
            for model in [Model::Secrets, Model::Groups, Model::ApiUsers] {
                let made = common::of_account(&app, model, &id).await.expect("read").len();
                assert_eq!(made, 1, "{name} : {model:?}");
            }
            for (model, count) in &sample {
                let made = common::of_account(&app, *model, &id).await.expect("read").len();
                assert_eq!(made, if insert == Some(false) { 0 } else { *count }, "{name} : {model:?}");
            }
            // The utility class of the sample data is saved with the declarations the compiler makes of it (trimmed, as
            // the model keeps its texts).
            let classes = common::of_account(&app, Model::UtilityClasses, &id).await.expect("read");
            let declared: Vec<Option<&str>> =
                classes.iter().map(|class| class.get_str("utilityClassCodeTD").ok()).collect();
            let expected = if insert == Some(false) { vec![] } else { vec![Some(SAMPLE_UTILITY_CLASS.1.trim())] };
            assert_eq!(declared, expected, "{name}");
            // A word of the creation : it is not kept with the person.
            let kept = app.meta.database().collection::<Document>(crate::app::collection::USERS);
            let kept = kept.find_one(doc! { "email": email.as_str() }).await.expect("read").expect("kept");
            assert!(!kept.contains_key("insertDefaultData"), "{kept}");
            // No instance, so no migration script : the panel offers at a sign in the active scripts of the account
            // which are not executed, and offers none.
            let executed = kept.get_document("executedMigrationScripts").cloned().unwrap_or_default();
            assert!(!sample.iter().any(|(model, _)| *model == Model::DatabasesMigrations), "{sample:?}");
            assert!(!sample.iter().any(|(model, _)| *model == Model::Instances), "{sample:?}");
            let instances = common::of_account(&app, Model::Instances, &id).await.expect("read");
            assert!(instances.is_empty(), "{name} : {instances:?}");
            let scripts = common::of_account(&app, Model::DatabasesMigrations, &id).await.expect("read");
            let offered: Vec<&str> = scripts
                .iter()
                .filter(|script| script.get("active").is_some_and(is_truthy))
                .filter_map(|script| script.get_str("name").ok())
                .filter(|script| !executed.get(*script).is_some_and(is_truthy))
                .collect();
            assert!(offered.is_empty(), "{name} : {offered:?}");
        }
        crate::testing::drop_database(&app).await;
    }

    /// The sample data of a second database of an engine (`postgres_2`, as the Database Installer names it) is made on
    /// an account which has the one of the first : its event is saved next to the first one, none refused. Runs when
    /// `AM_TEST_MONGODB` and `AM_TEST_REDIS` name a scratch database and a Redis (`crate::testing::installation`).
    #[tokio::test]
    async fn the_sample_data_of_a_second_database_of_an_engine_is_made_too() {
        let Some((app, _root)) = crate::testing::installation("users_sample_data_twice").await else { return };
        let admin = crate::testing::person(&app, ADMIN, "ada@example.com", "the password of ada").await;
        let user = admin.get("_id").cloned().expect("an id");
        // An account of 4.5.0-beta.1 keeps the event of its sample data under its former name.
        let mut call = Call::new(Model::AmEvents, Operation::Create);
        call.origin = Origin::Internal;
        call.body =
            Bson::Document(doc! { "name": "Shop Counts postgres_3", "eventListeners": [], "user": user.clone() });
        common::internal(&app, call).await.expect("the event of the former sample data");
        let mut made = vec!["Shop Counts postgres_3".to_owned()];
        for instance in ["postgres", "postgres_2", "my_postgres"] {
            let place = SamplePlace { instance, database: "app_db", kind: am_ddl::Kind::PostgreSql };
            let failed = database_sample_data(&app, &user, place).await;
            let labels: Vec<&str> = failed.iter().map(|(label, _)| label.as_str()).collect();
            assert!(!labels.contains(&"event:shop-counts"), "{instance} : {failed:?}");
            made.push(format!("Shop Counts - {instance} - tables"));
            let mut saved: Vec<String> = common::of_account(&app, Model::AmEvents, &user)
                .await
                .expect("read")
                .iter()
                .filter_map(|event| event.get_str("name").ok().map(str::to_owned))
                .collect();
            saved.sort();
            let mut wanted = made.clone();
            wanted.sort();
            assert_eq!(saved, wanted, "{instance}");
        }
        // The rule of the save stands : an event named as one held by the sample event is refused.
        let mut call = Call::new(Model::AmEvents, Operation::Create);
        call.origin = Origin::Internal;
        call.body = Bson::Document(doc! { "name": "Shop Counts", "eventListeners": [], "user": user.clone() });
        let refused = common::internal(&app, call).await.expect_err("a name held by another one");
        assert!(format!("{refused:?}").contains("Event name can not contain another event name"), "{refused:?}");
        assert_eq!(common::of_account(&app, Model::AmEvents, &user).await.expect("read").len(), made.len());
        crate::testing::drop_database(&app).await;
    }
}

#[cfg(test)]
mod sandbox_tests {
    use super::*;

    #[test]
    fn the_settings_of_the_sandboxes_are_read_from_a_save_in_every_form() {
        let environments = doc! { "javascript": { "runtime": "bun" } };
        assert_eq!(
            sandbox_sent(&doc! { "settings": { "sandbox": { "environments": environments.clone() } } }),
            Some(doc! { "environments": environments.clone() })
        );
        assert_eq!(
            sandbox_sent(&doc! { "settings.sandbox": { "environments": environments.clone() } }),
            Some(doc! { "environments": environments.clone() })
        );
        assert_eq!(
            sandbox_sent(
                &doc! { "settings.sandbox.environments": environments.clone(), "settings.sandbox.sandboxCount": 2, "settings.allowedOrigins": [] }
            ),
            Some(doc! { "environments": environments, "sandboxCount": 2 })
        );
        assert_eq!(sandbox_sent(&doc! { "settings.allowedOrigins": [] }), None);
        // What the page of the sandboxes saves of the servers : how many sandboxes and how long an idle one stays,
        // for every server and for each, checked before anything is saved.
        let servers = bson::bson!([{ "server": "one:48246", "name": "one", "sandboxCount": 4 }]);
        assert_eq!(
            sandbox_sent(&doc! {
                "settings.sandbox.sandboxCount": 0,
                "settings.sandbox.removeSandboxInactiveSinceMinutes": 30,
                "settings.sandbox.servers": servers.clone(),
                "settings.sandbox.servers.0.name": "a path of a path is no setting of its own",
            }),
            Some(doc! { "sandboxCount": 0, "removeSandboxInactiveSinceMinutes": 30, "servers": servers })
        );
    }
}
