//! Small pages of the dashboards of the admin panel : the counters of the APIs of an account
//! (`AdminDashboards.getAdminDashboard`), the addresses the deployment hook of an account was called from
//! (`DeploymentHooksMUtils`), and the packages of npm a sandbox can be given (`NpmUtils.searchRegistry`) and their
//! versions (`NpmUtils.getVersionsList`).

use std::sync::Arc;

use bson::{Bson, Document, doc};

use am_value::js::value::to_number;

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /api/sites/admin-dashboards/get-admin-dashboard/:adminId`
    AdminDashboard,
    /// `POST /api/sites/deployment-hooks/:apiPath/get-list-of-recent-hits-from-ips`
    DeploymentHits,
    /// `POST /api/sites/deployment-hooks/:apiPath/clear-list-of-recent-hits-from-ips`
    ClearDeploymentHits,
    /// `GET /api/sites/npm/search` : the packages of the registry of npm which a text finds.
    NpmSearch,
    /// `GET /api/sites/npm/package/versions` : the versions of a package of npm.
    NpmVersions,
}

impl Name {
    /// What these pages throw reaches the error handler of the server, but the pages of npm, which answer it.
    #[must_use]
    pub fn catches(self) -> bool {
        matches!(self, Self::NpmSearch | Self::NpmVersions)
    }
}

/// The registry of npm (`searchApiClient`, `searchApiPath`).
const NPM_SEARCH: &str = "https://registry.npmjs.org/-/v1/search";
/// How many packages a search finds (`searchSize`).
const NPM_SEARCH_SIZE: u32 = 50;
/// How long a request of the registry may take (`DEFAULT_UNDICI_TIMEOUT`).
const NPM_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// The registry of npm the versions of a package are read from (`getPackageInfoApiClient`).
const NPM_REGISTRY: &str = "https://registry.npmjs.org";
/// The longest description of a package read : it lists every release ever made.
const NPM_PACKAGE_MOST: usize = 64 * 1024 * 1024;
/// What `encodeURIComponent` leaves as it is : letters, digits and `-_.!~*'()`.
const URI_COMPONENT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// `searchRegistry` : the packages a text finds, as the page lists them. What fails is said as the Node.js
/// backend says it : `{ message, value: { message }, code: 500 }`.
async fn npm_search(request: &ApiRequest) -> Result<Bson, Thrown> {
    let asked = request
        .query
        .as_document()
        .and_then(|query| query.get("searchText"))
        .filter(|text| am_value::js::value::is_truthy(text));
    let text = asked.map(am_value::js::value::to_text).unwrap_or_default();
    let url = format!(
        "{NPM_SEARCH}?text={}&size={NPM_SEARCH_SIZE}",
        percent_encoding::utf8_percent_encode(&text, URI_COMPONENT)
    );
    let failed = |message: String| {
        Thrown::Errors(vec![
            doc! { "message": message.as_str(), "value": { "message": message.as_str() }, "code": 500 },
        ])
    };
    let fetched = crate::fetch::get(&url, NPM_TIMEOUT).await.map_err(|error| failed(error.to_string()))?;
    let answer =
        am_value::json::parse(&String::from_utf8_lossy(&fetched.body)).map_err(|error| failed(error.to_string()))?;
    let answer = answer.as_document().cloned().unwrap_or_default();
    if let Some(message) = registry_error(&answer) {
        return Err(failed(message));
    }
    let objects = answer.get_array("objects").cloned().unwrap_or_default();
    let found: Vec<Bson> = objects
        .iter()
        .map(|item| {
            let package =
                item.as_document().and_then(|item| item.get_document("package").ok()).cloned().unwrap_or_default();
            let links = package.get_document("links").ok();
            let link = |key: &str| {
                links
                    .and_then(|links| links.get(key))
                    .filter(|link| am_value::js::value::is_truthy(link))
                    .cloned()
                    .unwrap_or(Bson::Null)
            };
            let name = package.get("name").cloned().unwrap_or(Bson::Undefined);
            let mut out = doc! { "_id": name.clone(), "name": name };
            out.insert("description", package.get("description").cloned().unwrap_or(Bson::Undefined));
            out.insert("npmLink", link("npm"));
            out.insert("homePageLink", link("homepage"));
            out.insert("repoLink", link("repository"));
            out.insert("bugsLink", link("bugs"));
            Bson::Document(out)
        })
        .collect();
    Ok(Bson::Array(found))
}

/// `hitCommonUndiciApi` : the errors of an answer of the registry, or its error, are thrown.
fn registry_error(answer: &Document) -> Option<String> {
    let error = answer
        .get("errors")
        .filter(|errors| am_value::js::value::is_truthy(errors))
        .or_else(|| answer.get("error").filter(|error| am_value::js::value::is_truthy(error)))?;
    Some(match error {
        Bson::Document(error) => error.get("message").map(am_value::js::value::to_text).unwrap_or_default(),
        other => am_value::js::value::to_text(other),
    })
}

/// `getVersionsList` : the versions of a package, in the order the registry lists them (`/<name>`; a missing name
/// is the text `undefined`, as in a template of JavaScript). The registry is asked for the short description of the
/// package, the one npm installs with : the same versions, a fraction of the size. What fails is said as the search
/// says it.
async fn npm_versions(request: &ApiRequest) -> Result<Bson, Thrown> {
    let asked = request.query.as_document().and_then(|query| query.get("packageName"));
    let name = asked.map_or_else(|| "undefined".to_owned(), am_value::js::value::to_text);
    // A scoped name keeps its `@`; its slash is escaped, as npm sends it.
    let escaped = match name.strip_prefix('@') {
        Some(rest) => format!("@{}", percent_encoding::utf8_percent_encode(rest, URI_COMPONENT)),
        None => percent_encoding::utf8_percent_encode(&name, URI_COMPONENT).to_string(),
    };
    let failed = |message: String| {
        Thrown::Errors(vec![
            doc! { "message": message.as_str(), "value": { "message": message.as_str() }, "code": 500 },
        ])
    };
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: format!("{NPM_REGISTRY}/{escaped}"),
        headers: vec![
            (
                "accept".to_owned(),
                "application/vnd.npm.install-v1+json; q=1.0, application/json; q=0.8, */*".to_owned(),
            ),
            ("user-agent".to_owned(), "api-maker".to_owned()),
        ],
        body: Vec::new(),
    };
    let fetched =
        crate::fetch::request(asked, NPM_TIMEOUT, NPM_PACKAGE_MOST).await.map_err(|error| failed(error.to_string()))?;
    let answer =
        am_value::json::parse(&String::from_utf8_lossy(&fetched.body)).map_err(|error| failed(error.to_string()))?;
    let answer = answer.as_document().cloned().unwrap_or_default();
    if let Some(message) = registry_error(&answer) {
        return Err(failed(message));
    }
    let versions = answer
        .get_document("versions")
        .map(|versions| versions.keys().map(|version| Bson::String(version.clone())).collect())
        .unwrap_or_default();
    Ok(Bson::Array(versions))
}

/// Does what a page asks.
///
/// # Errors
///
/// What the page throws.
pub async fn handle(app: &Arc<App>, request: &ApiRequest, name: Name) -> Result<Bson, Thrown> {
    match name {
        Name::NpmSearch => npm_search(request).await,
        Name::NpmVersions => npm_versions(request).await,
        Name::AdminDashboard => admin_dashboard(app, request.param("adminId").unwrap_or_default()).await,
        Name::DeploymentHits | Name::ClearDeploymentHits => {
            let api_path = request.param("apiPath").unwrap_or_default();
            let user = app
                .account_of_path(api_path)
                .await?
                .ok_or_else(|| Thrown::exception(format!("Invalid user path '{api_path}' provided.")))?;
            let id = user.get("_id").map(am_value::js::value::to_text).unwrap_or_default();
            // `getRedisKeyForDeploymentHooks`
            let key = format!("{}:{id}:deployment-hook-ips", crate::kv::TEMP_INTERNAL);
            if name == Name::ClearDeploymentHits {
                crate::kv::remove(app, &[key.as_str()]).await;
                return Ok(Bson::Array(vec![Bson::Document(doc! { "test": "Hello Word" })]));
            }
            let hits = crate::kv::members(app, &key).await;
            Ok(Bson::Array(
                hits.iter()
                    .map(|hit| {
                        let mut parts = hit.split("____");
                        let address = parts.next().unwrap_or_default();
                        let time = parts.next().map_or(Bson::Undefined, Bson::from);
                        Bson::Document(doc! { "_id": random_digits(), "hitReceivedFromIP": address, "time": time })
                    })
                    .collect(),
            ))
        }
    }
}

/// `Math.random().toString().substring(2)` : the digits of a number between 0 and 1 picked by chance.
fn random_digits() -> String {
    crate::chance::math_random_digits(2)
}

/// The counters of an account, with the totals the page shows (`calculateDashboardProperties`), counted as
/// JavaScript counts : a counter which is not there makes its totals `null`.
async fn admin_dashboard(app: &App, admin: &str) -> Result<Bson, Thrown> {
    let filter = super::generic::cast_filter(super::models::Model::AdminDashboards, &doc! { "user": admin })
        .map_err(super::instances::thrown_as_is)?;
    let found = super::generic::documents(app, super::models::Model::AdminDashboards)
        .await
        .find_one(filter)
        .await
        .map_err(crate::engine::mongo::exception)?;
    let Some(mut dashboard) = found else { return Ok(Bson::Null) };
    let field = |dashboard: &Document, name: &str| dashboard.get(name).map_or(f64::NAN, to_number);
    let sum = |dashboard: &Document, names: &[String]| names.iter().map(|name| field(dashboard, name)).sum::<f64>();
    let errors = |kind: &str| ["400", "401", "403", "404", "500"].map(|code| format!("errorCount{code}{kind}"));
    let successes = |kind: &str| ["200", "201"].map(|code| format!("successCount{code}{kind}"));
    let normal_errors = sum(&dashboard, &errors("Normal"));
    let normal_successes = sum(&dashboard, &successes("Normal"));
    let cache_errors = sum(&dashboard, &errors("Cache"));
    let cache_successes = sum(&dashboard, &successes("Cache"));
    // The order of the sums of JavaScript : the errors first, then the successes.
    let normal_total = normal_errors + normal_successes;
    let cache_total = cache_errors + cache_successes;
    let latencies = |kind: &str| {
        ["NormalSuccess", "NormalError", "CacheSuccess", "CacheError"]
            .map(|of| field(&dashboard, &format!("{kind}LatencyOf{of}Api")))
    };
    // `Math.min` / `Math.max` : `NaN` as soon as one of them is.
    let extreme = |values: [f64; 4], least: bool| {
        if values.iter().any(|value| value.is_nan()) {
            f64::NAN
        } else if least {
            values.iter().copied().fold(f64::INFINITY, f64::min)
        } else {
            values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        }
    };
    let number = am_value::json5::number_value;
    let computed = [
        ("apiTotalCountNormal", normal_total),
        ("apiTotalCountCache", cache_total),
        ("apiTotalCount", normal_total + cache_total),
        ("normalSuccessCount", normal_successes),
        ("normalMissCount", normal_errors),
        ("cacheSuccessCount", cache_successes),
        ("cacheMissCount", cache_errors),
        ("minLatencyOfAllApi", extreme(latencies("min"), true)),
        ("maxLatencyOfAllApi", extreme(latencies("max"), false)),
        ("avgLatencyOfAllApi", latencies("avg").iter().sum::<f64>() / 4.0),
    ];
    for (name, value) in computed {
        dashboard.insert(name, number(value));
    }
    Ok(Bson::Document(dashboard))
}
