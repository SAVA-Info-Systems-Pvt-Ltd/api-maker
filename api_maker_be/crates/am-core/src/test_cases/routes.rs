//! The routes of the test runs (`AmTestCasesMUtils`) : `/api/sites/am-test-cases/:apiPath/...`. Every one works
//! for the account of the path.

use std::sync::Arc;

use am_value::js::value::to_text;
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A route of the test runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `POST /run` : runs, answers the result.
    Run,
    /// `POST /run/:runId/cancel`
    Cancel,
    /// `GET /run/last`
    Last,
    /// `DELETE /run/last`
    ClearLast,
    /// `DELETE /run/last/coverage`
    ClearLastCoverage,
    /// `POST /test-all-selected-test-cases` : the route of before, the results of the files only.
    SelectedTestCases,
}

impl Name {
    /// The route of a path, with the path of the account and the id of the run.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, Document)> {
        let rest = path.strip_prefix("/api/sites/am-test-cases/")?;
        let parts: Vec<&str> = rest.split('/').collect();
        let (name, run_id) = match (method, parts.as_slice()) {
            ("POST", [_, "run"]) => (Self::Run, None),
            ("POST", [_, "run", run_id, "cancel"]) => (Self::Cancel, Some(*run_id)),
            ("GET", [_, "run", "last"]) => (Self::Last, None),
            ("DELETE", [_, "run", "last"]) => (Self::ClearLast, None),
            ("DELETE", [_, "run", "last", "coverage"]) => (Self::ClearLastCoverage, None),
            ("POST", [_, "test-all-selected-test-cases"]) => (Self::SelectedTestCases, None),
            _ => return None,
        };
        let api_path = parts.first().filter(|path| !path.is_empty())?;
        let mut params = doc! { "apiPath": *api_path };
        if let Some(run_id) = run_id {
            params.insert("runId", run_id);
        }
        Some((name, params))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Run => "POST /api/sites/am-test-cases/run",
            Self::Cancel => "POST /api/sites/am-test-cases/run/cancel",
            Self::Last => "GET /api/sites/am-test-cases/run/last",
            Self::ClearLast => "DELETE /api/sites/am-test-cases/run/last",
            Self::ClearLastCoverage => "DELETE /api/sites/am-test-cases/run/last/coverage",
            Self::SelectedTestCases => "POST /api/sites/am-test-cases/test-all-selected-test-cases",
        }
    }
}

/// Does what a route asks for the account of the path : the data of the answer, or the errors.
///
/// # Errors
///
/// What the work threw, as the errors of the answer.
pub async fn handle(app: &Arc<App>, request: &ApiRequest, name: Name, api_path: &str) -> Result<Bson, Thrown> {
    let user = app.account_of_path(api_path).await?;
    let Some(user) = user else {
        return Err(Thrown::Errors(vec![
            doc! { "message": format!("Invalid user path '{api_path}' provided."), "code": crate::consts::status::BAD_REQUEST },
        ]));
    };
    let user_id = user.get("_id").map(to_text).unwrap_or_default();
    Ok(match name {
        Name::Run => {
            let mut options = super::Options::of(request.body.as_document());
            if options.source != "BROWSER" {
                "API".clone_into(&mut options.source);
            }
            Bson::Document(super::run(app, &user, options).await?)
        }
        Name::Cancel => {
            let run_id = request.param("runId").unwrap_or_default().to_owned();
            let here = super::cancel(app, &run_id, &user_id).await;
            Bson::Document(doc! { "runId": run_id, "cancelled": true, "wasRunningHere": here })
        }
        Name::Last => Bson::Document(
            doc! { "last": super::last_result(app, &user_id).await, "running": app.test_runs.is_running(&user_id) },
        ),
        Name::ClearLast | Name::ClearLastCoverage => {
            if app.test_runs.is_running(&user_id) {
                return Err(Thrown::Errors(vec![doc! {
                    "message": "A run of the test cases is going on. Clear the results once it is over.",
                    "code": crate::consts::status::BAD_REQUEST,
                }]));
            }
            let coverage_only = name == Name::ClearLastCoverage;
            Bson::Document(
                doc! { "cleared": super::clear_last_result(app, &user_id, coverage_only).await, "coverageOnly": coverage_only },
            )
        }
        Name::SelectedTestCases => {
            let ids: Vec<Bson> = match &request.body {
                Bson::Array(ids) => ids.clone(),
                _ => Vec::new(),
            };
            if ids.is_empty() {
                return Ok(Bson::Array(Vec::new()));
            }
            let options = super::Options::of(Some(&doc! { "testCaseIds": ids, "coverage": false, "source": "API" }));
            let result = super::run(app, &user, options).await?;
            if let Ok(error) = result.get_str("error") {
                return Err(Thrown::exception(error));
            }
            result.get("results").cloned().unwrap_or(Bson::Array(Vec::new()))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_are_found_by_their_paths() {
        assert_eq!(Name::of_path("POST", "/api/sites/am-test-cases/shop/run").map(|(name, _)| name), Some(Name::Run));
        let (name, params) = Name::of_path("POST", "/api/sites/am-test-cases/shop/run/r-1/cancel").expect("the cancel");
        assert_eq!((name, params.get_str("runId").ok()), (Name::Cancel, Some("r-1")));
        assert_eq!(
            Name::of_path("DELETE", "/api/sites/am-test-cases/shop/run/last/coverage").map(|(name, _)| name),
            Some(Name::ClearLastCoverage)
        );
        assert_eq!(Name::of_path("GET", "/api/sites/am-test-cases/shop/run"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/am-test-cases//run"), None);
    }
}
