//! The product tour of the admin panel : `POST /api/sites/product-tour/:apiPath/<name>`.
//!
//! What a person did of the tour (its marks, whether the tour is on, the table its steps use), what is true of its
//! account (the facts the steps read), the sample data of a new account : listed, and removed in one click, and the
//! tour data ([`tour_data`]) : a small shop made on an instance of the person for its kind of database, so the steps
//! have rows to show, and removed in one click too.
//!
//! The state is a field of the person of its own, `productTour`, next to `settings` : git stores `settings`, and a
//! finished step is no change of the account. It is written by [`crate::sites::users::write_user`], which runs none of
//! the steps of a save of a person : no sandbox is made anew and no local client is told. The save of a person drops
//! the field ([`crate::sites::hooks`]), so a page which sends back a person it read long ago leaves it as it is.
//!
//! A person asks for its own state : the root user has no `apiPath`, so the tour goes by the person of the token, and
//! the path only says which account the token of the process means.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

pub mod facts;
pub mod sample;
pub mod tour_data;

/// What the panel of the root user names as its `:apiPath` : it has none, and a person goes by its token.
pub const ROOT_PATH: &str = "root";

/// The most steps the state of a person holds : both tours together are far from it.
const MOST_STEPS: usize = 300;

/// The most closed suggestions the state of a person holds : the panel has a handful.
const MOST_DISMISSED: usize = 50;

/// The longest name of an instance, a database or a table of the pick.
const LONGEST_PICK: usize = 200;

/// The values of a mark of a step. `OPEN` : the person started the step again. It counts as not done, and what the
/// account holds does not tick it back.
const MARKS: [&str; 3] = ["DONE", "SKIPPED", "OPEN"];

/// A route of the tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// `state` : the state of the person, with the facts of its account when the body asks for them.
    State,
    /// `save` : the keys the body names, each by its own `$set`.
    Save,
    /// `sample-data` : the sample items of the account, marked changed or kept.
    SampleData,
    /// `clean-start` : the sample items removed. Says what went and what stayed.
    CleanStart,
    /// `tour-data` : what tour data would be on an instance, and the tour data of the account.
    TourData,
    /// `add-tour-data` : the tour data made on an instance.
    AddTourData,
    /// `remove-tour-data` : the tour data removed. Says what went and what stayed.
    RemoveTourData,
}

impl Route {
    /// The route of a request, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/product-tour/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let route = match name {
            "state" => Self::State,
            "save" => Self::Save,
            "sample-data" => Self::SampleData,
            "clean-start" => Self::CleanStart,
            "tour-data" => Self::TourData,
            "add-tour-data" => Self::AddTourData,
            "remove-tour-data" => Self::RemoveTourData,
            _ => return None,
        };
        Some((route, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::State => "POST /api/sites/product-tour/:apiPath/state",
            Self::Save => "POST /api/sites/product-tour/:apiPath/save",
            Self::SampleData => "POST /api/sites/product-tour/:apiPath/sample-data",
            Self::CleanStart => "POST /api/sites/product-tour/:apiPath/clean-start",
            Self::TourData => "POST /api/sites/product-tour/:apiPath/tour-data",
            Self::AddTourData => "POST /api/sites/product-tour/:apiPath/add-tour-data",
            Self::RemoveTourData => "POST /api/sites/product-tour/:apiPath/remove-tour-data",
        }
    }
}

/// The person a request is for, as the database has it now : the person of the token, else (the token of the process)
/// the account of the path. The appearance of the panel ([`crate::appearance`]) goes by it too.
pub(crate) async fn person_of(app: &App, person: Option<&Document>, api_path: &str) -> Result<Document, Thrown> {
    if let Some(id) = person.and_then(|person| person.get("_id")).filter(|id| !matches!(id, Bson::Null)) {
        return crate::sites::users::user_by_id_from_database(app, id, true)
            .await?
            .ok_or_else(|| Thrown::not_found("This person is not there any more."));
    }
    let account = app
        .account_of_path(api_path)
        .await?
        .ok_or_else(|| Thrown::not_found(format!("Invalid user path '{api_path}' provided.")))?;
    let id = account.get("_id").cloned().unwrap_or(Bson::Null);
    Ok(crate::sites::users::user_by_id_from_database(app, &id, true)
        .await?
        .unwrap_or_else(|| Document::clone(&account)))
}

/// Answers the tour for a person.
///
/// # Errors
///
/// What a save refuses, in words, and what the database says.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    route: Route,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let user = person_of(app, person, api_path).await?;
    let body = request.body.as_document().cloned().unwrap_or_default();
    match route {
        Route::State => state(app, &user, &body).await,
        Route::Save => save(app, &user, &body).await,
        Route::SampleData => Ok(Bson::Document(sample::listed(app, &user).await?)),
        Route::CleanStart => Ok(Bson::Document(sample::clean_start(app, &user).await?)),
        Route::TourData => Ok(Bson::Document(tour_data::listed(app, &user, &body).await?)),
        Route::AddTourData => Ok(Bson::Document(crate::boxed(tour_data::add(app, &user, &body)).await?)),
        Route::RemoveTourData => Ok(Bson::Document(crate::boxed(tour_data::remove(app, &user, &body)).await?)),
    }
}

/// The state kept on a person, `{}` when it has none.
fn tour_of(user: &Document) -> Document {
    user.get_document("productTour").cloned().unwrap_or_default()
}

async fn state(app: &Arc<App>, user: &Document, body: &Document) -> Result<Bson, Thrown> {
    let mut answer = doc! { "productTour": tour_of(user) };
    if body.get("facts").is_some_and(am_value::js::value::is_truthy) {
        answer.insert("facts", facts::of(app, user).await?);
    }
    Ok(Bson::Document(answer))
}

/// A name of a step : what its progress is saved by. It goes into a path of a `$set`, so it holds no dot and no `$`.
fn is_step_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 60
        && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// A step, or nothing when the body sends `null`.
fn step_or_nothing(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    match value {
        Bson::Null => Ok(Bson::Null),
        Bson::String(id) if is_step_id(id) => Ok(value.clone()),
        _ => Err(Thrown::bad_request(format!("'{key}' is a name of small letters, digits and dashes, or null."))),
    }
}

fn yes_or_no(key: &str, value: &Bson) -> Result<Bson, Thrown> {
    match value {
        Bson::Boolean(_) => Ok(value.clone()),
        _ => Err(Thrown::bad_request(format!("'{key}' is true or false."))),
    }
}

/// How far the person is, for the ring of the top bar : the panel knows it, once it has read the steps this person sees.
fn percent_of(value: &Bson) -> Result<Bson, Thrown> {
    let percent = match value {
        Bson::Int32(percent) => f64::from(*percent),
        Bson::Int64(percent) => f64::from(i32::try_from(*percent).unwrap_or(-1)),
        Bson::Double(percent) => *percent,
        _ => -1.0,
    };
    if !(0.0..=100.0).contains(&percent) {
        return Err(Thrown::bad_request("'percent' is a number from 0 to 100."));
    }
    Ok(Bson::Double(percent))
}

/// The table later steps use : texts of an instance, a database and a table, or nothing.
fn pick_of(value: &Bson) -> Result<Bson, Thrown> {
    let Bson::Document(pick) = value else {
        return match value {
            Bson::Null => Ok(Bson::Null),
            _ => Err(Thrown::bad_request("'pick' is an object, or null.")),
        };
    };
    let mut kept = Document::new();
    for (key, part) in pick {
        if !matches!(key.as_str(), "instance" | "database" | "table") {
            return Err(Thrown::bad_request(format!("'pick' has no key '{key}'.")));
        }
        let Bson::String(text) = part else {
            return Err(Thrown::bad_request(format!("'pick.{key}' is a text.")));
        };
        if text.len() > LONGEST_PICK {
            return Err(Thrown::bad_request(format!("'pick.{key}' is too long.")));
        }
        kept.insert(key, text);
    }
    Ok(Bson::Document(kept))
}

/// What a save writes, as a `$set` of paths of the person : each key on its own, so two tabs of the panel do not take
/// back what the other wrote. Refused in words before anything is written.
fn set_of(body: &Document, stored: &Document) -> Result<Document, Thrown> {
    let mut set = Document::new();
    let mut steps: Vec<&str> =
        stored.get_document("steps").map(|steps| steps.keys().map(String::as_str).collect()).unwrap_or_default();
    let mut dismissed: Vec<&str> =
        stored.get_document("dismissed").map(|ids| ids.keys().map(String::as_str).collect()).unwrap_or_default();
    for (key, value) in body {
        match key.as_str() {
            "ask" | "off" => {
                set.insert(format!("productTour.{key}"), yes_or_no(key, value)?);
            }
            "current" | "goal" => {
                set.insert(format!("productTour.{key}"), step_or_nothing(key, value)?);
            }
            "pick" => {
                set.insert("productTour.pick", pick_of(value)?);
            }
            "percent" => {
                set.insert("productTour.percent", percent_of(value)?);
            }
            // The suggestions the person closed, by the name of each : `{ "security-report-tables": true }`.
            "dismissed" => {
                let Bson::Document(sent) = value else { return Err(Thrown::bad_request("'dismissed' is an object.")) };
                for (id, yes) in sent {
                    if !is_step_id(id) {
                        return Err(Thrown::bad_request(format!("'{id}' is no name of a suggestion.")));
                    }
                    if !matches!(yes, Bson::Boolean(true)) {
                        return Err(Thrown::bad_request(format!("A closed suggestion is true : '{id}' is not.")));
                    }
                    if !dismissed.contains(&id.as_str()) {
                        dismissed.push(id);
                    }
                    set.insert(format!("productTour.dismissed.{id}"), true);
                }
            }
            "steps" => {
                let Bson::Document(sent) = value else { return Err(Thrown::bad_request("'steps' is an object.")) };
                for (id, mark) in sent {
                    if !is_step_id(id) {
                        return Err(Thrown::bad_request(format!("'{id}' is no name of a step.")));
                    }
                    if !matches!(mark, Bson::String(mark) if MARKS.contains(&mark.as_str())) {
                        return Err(Thrown::bad_request(format!("A step is DONE, SKIPPED or OPEN : '{id}' is not.")));
                    }
                    if !steps.contains(&id.as_str()) {
                        steps.push(id);
                    }
                    set.insert(format!("productTour.steps.{id}"), mark.clone());
                }
            }
            _ => return Err(Thrown::bad_request(format!("The tour has no key '{key}'."))),
        }
    }
    if steps.len() > MOST_STEPS {
        return Err(Thrown::bad_request(format!("The tour keeps {MOST_STEPS} steps at most.")));
    }
    if dismissed.len() > MOST_DISMISSED {
        return Err(Thrown::bad_request(format!("The tour keeps {MOST_DISMISSED} closed suggestions at most.")));
    }
    Ok(set)
}

async fn save(app: &Arc<App>, user: &Document, body: &Document) -> Result<Bson, Thrown> {
    let set = set_of(body, &tour_of(user))?;
    if set.is_empty() {
        return Ok(Bson::Document(doc! { "productTour": tour_of(user) }));
    }
    crate::sites::users::write_user(app, user, set).await?;
    let id = user.get("_id").cloned().unwrap_or(Bson::Null);
    let kept = crate::sites::users::user_by_id_from_database(app, &id, false).await?.unwrap_or_default();
    Ok(Bson::Document(doc! { "productTour": tour_of(&kept) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_found_by_its_name() {
        assert_eq!(
            Route::of_path("POST", "/api/sites/product-tour/admin/state"),
            Some((Route::State, "admin".to_owned()))
        );
        assert_eq!(
            Route::of_path("POST", "/api/sites/product-tour/root/clean-start"),
            Some((Route::CleanStart, "root".to_owned()))
        );
        assert_eq!(Route::of_path("GET", "/api/sites/product-tour/admin/state"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/product-tour//state"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/product-tour/admin/nothing"), None);
        assert_eq!(Route::of_path("POST", "/api/sites/product-tour/a/b/state"), None);
        assert_eq!(
            Route::of_path("POST", "/api/sites/product-tour/admin/add-tour-data"),
            Some((Route::AddTourData, "admin".to_owned()))
        );
        assert_eq!(
            Route::of_path("POST", "/api/sites/product-tour/admin/remove-tour-data"),
            Some((Route::RemoveTourData, "admin".to_owned()))
        );
        assert_eq!(
            Route::of_path("POST", "/api/sites/product-tour/admin/tour-data"),
            Some((Route::TourData, "admin".to_owned()))
        );
    }

    #[test]
    fn every_route_has_a_name_of_its_own() {
        let ids = [
            Route::State,
            Route::Save,
            Route::SampleData,
            Route::CleanStart,
            Route::TourData,
            Route::AddTourData,
            Route::RemoveTourData,
        ]
        .map(Route::id);
        for (at, id) in ids.iter().enumerate() {
            assert!(!ids[at + 1..].contains(id), "{id}");
        }
    }

    #[test]
    fn a_step_id_is_small_letters_digits_and_dashes() {
        assert!(is_step_id("first-call"));
        assert!(is_step_id("p1"));
        assert!(!is_step_id(""));
        assert!(!is_step_id("First"));
        assert!(!is_step_id("a.b"), "a dot would make another path of the $set");
        assert!(!is_step_id("$set"));
        assert!(!is_step_id(&"a".repeat(61)));
    }

    #[test]
    fn a_save_writes_each_key_on_its_own() {
        let set = set_of(
            &doc! {
                "ask": false,
                "off": true,
                "current": "first-call",
                "goal": "secure-api",
                "pick": { "instance": "mongodb", "database": "shop", "table": "products" },
                "steps": { "make-table": "DONE", "clean-start": "SKIPPED" },
                "percent": 12,
                "dismissed": { "security-report-tables": true },
            },
            &doc! {},
        )
        .expect("a good save");
        assert_eq!(
            set,
            doc! {
                "productTour.ask": false,
                "productTour.off": true,
                "productTour.current": "first-call",
                "productTour.goal": "secure-api",
                "productTour.pick": { "instance": "mongodb", "database": "shop", "table": "products" },
                "productTour.steps.make-table": "DONE",
                "productTour.steps.clean-start": "SKIPPED",
                "productTour.percent": 12.0,
                "productTour.dismissed.security-report-tables": true,
            }
        );
    }

    #[test]
    fn a_step_started_again_is_marked_open() {
        let set = set_of(&doc! { "steps": { "make-table": "OPEN", "first-call": "OPEN" } }, &doc! {}).expect("a save");
        assert_eq!(
            set,
            doc! {
                "productTour.steps.make-table": "OPEN",
                "productTour.steps.first-call": "OPEN",
            }
        );
    }

    #[test]
    fn nothing_can_be_cleared_by_null_but_what_is_no_mark() {
        let set =
            set_of(&doc! { "current": Bson::Null, "pick": Bson::Null, "goal": Bson::Null }, &doc! {}).expect("a save");
        assert_eq!(set.len(), 3);
        assert!(set_of(&doc! { "ask": Bson::Null }, &doc! {}).is_err());
        assert!(set_of(&doc! { "steps": { "a": Bson::Null } }, &doc! {}).is_err());
    }

    #[test]
    fn a_save_refuses_what_it_does_not_know() {
        let refused = |body: Document| set_of(&body, &doc! {}).is_err();
        assert!(refused(doc! { "password": "x" }));
        assert!(refused(doc! { "steps.first-call": "DONE" }));
        assert!(refused(doc! { "off": "yes" }));
        assert!(refused(doc! { "current": "a.b" }));
        assert!(refused(doc! { "goal": "A" }));
        assert!(refused(doc! { "steps": "DONE" }));
        assert!(refused(doc! { "steps": { "a.b": "DONE" } }));
        assert!(refused(doc! { "steps": { "$set": "DONE" } }));
        assert!(refused(doc! { "steps": { "first-call": "STARTED" } }));
        assert!(refused(doc! { "dismissed": "git" }));
        assert!(refused(doc! { "dismissed": { "a.b": true } }));
        assert!(refused(doc! { "dismissed": { "git": false } }));
        assert!(refused(doc! { "steps": { "first-call": "open" } }));
        assert!(refused(doc! { "steps": { "first-call": true } }));
        assert!(refused(doc! { "pick": "shop" }));
        assert!(refused(doc! { "pick": { "server": "x" } }));
        assert!(refused(doc! { "pick": { "table": 1 } }));
        assert!(refused(doc! { "pick": { "table": "t".repeat(201) } }));
        assert!(refused(doc! { "percent": "half" }));
        assert!(refused(doc! { "percent": 101 }));
        assert!(refused(doc! { "percent": -1 }));
    }

    #[test]
    fn the_state_keeps_a_limited_number_of_steps() {
        let mut stored = Document::new();
        for at in 0..MOST_STEPS {
            stored.insert(format!("s{at}"), "DONE");
        }
        let stored = doc! { "steps": stored };
        // A mark of a step it has can change. A new one is too many.
        assert!(set_of(&doc! { "steps": { "s1": "SKIPPED" } }, &stored).is_ok());
        assert!(set_of(&doc! { "steps": { "one-more": "DONE" } }, &stored).is_err());
    }
}
