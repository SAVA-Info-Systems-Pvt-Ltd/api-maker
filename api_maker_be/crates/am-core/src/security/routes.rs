//! The routes of the API Security Report page (`AmSecurityReportsMUtils`) : `POST
//! /api/sites/am-security-reports/:apiPath/<name>`. Every one works for the admin of the account of the path : the
//! report belongs to the admin, also when the path is the one of a developer.
//!
//! The scan, the report, the settings, the export, the actions on the findings (and what one would change in the
//! code, before it is applied) and a cycle of the automatic scans (`security::auto_scan`) are answered here. The
//! actions change other models (groups, hooks, settings of tables, auth providers, code, the account) through the
//! routes of those models.

use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::{report, scan};
use crate::app::{App, collection};
use crate::error::{Outcome, Thrown};
use crate::request::ApiRequest;

/// A route of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `scan`
    Scan,
    /// `report`
    Report,
    /// `action`
    Action,
    /// `export`
    Export,
    /// `settings`
    Settings,
    /// `preview` : what an action would change in the code, nothing saved.
    Preview,
    /// `auto-scan-status`
    AutoScanStatus,
    /// `auto-scan-run`
    AutoScanRun,
}

impl Name {
    /// The route of a path, with the path of the account.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/am-security-reports/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() {
            return None;
        }
        let name = match name {
            "scan" => Self::Scan,
            "report" => Self::Report,
            "action" => Self::Action,
            "export" => Self::Export,
            "settings" => Self::Settings,
            "preview" => Self::Preview,
            "auto-scan-status" => Self::AutoScanStatus,
            "auto-scan-run" => Self::AutoScanRun,
            _ => return None,
        };
        Some((name, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Scan => "POST /api/sites/am-security-reports/scan",
            Self::Report => "POST /api/sites/am-security-reports/report",
            Self::Action => "POST /api/sites/am-security-reports/action",
            Self::Export => "POST /api/sites/am-security-reports/export",
            Self::Settings => "POST /api/sites/am-security-reports/settings",
            Self::Preview => "POST /api/sites/am-security-reports/preview",
            Self::AutoScanStatus => "POST /api/sites/am-security-reports/auto-scan-status",
            Self::AutoScanRun => "POST /api/sites/am-security-reports/auto-scan-run",
        }
    }
}

/// The admin account of the path and who asks (`respond`).
struct Account {
    user: Arc<Document>,
    requested_by: String,
    /// The id of the person logged in : the one of the token, else the account of the path.
    requester: Option<String>,
}

fn shown(document: &Document, name: &str) -> String {
    document.get(name).map(to_text).unwrap_or_else(|| "undefined".to_owned())
}

/// The account of the API path of the URL (the admin, also when the path is the one of a developer), and the
/// person logged in as the author of what is done.
async fn account(app: &App, api_path: &str, person: Option<&Document>) -> Outcome<Account> {
    let users = app.meta.database().collection::<Document>(collection::USERS);
    let found = users
        .find_one(doc! { "apiPath": api_path, "active": true })
        .await
        .map_err(|error| Thrown::exception(error.to_string()))?;
    let Some(path_user) = found else {
        return Err(Thrown::exception(format!("Invalid user path '{api_path}' provided.")));
    };
    let admin = match path_user.get_str("userType").unwrap_or_default() {
        "ADMIN" => Some(path_user.clone()),
        "DEVELOPER" => users
            .find_one(doc! { "_id": path_user.get("user").cloned().unwrap_or(Bson::Null) })
            .await
            .map_err(|error| Thrown::exception(error.to_string()))?,
        _ => None,
    };
    let user = match admin {
        Some(admin) => admin,
        None if path_user.get_str("userType").ok() == Some("ROOT") => path_user.clone(),
        None => {
            return Err(Thrown::exception(format!(
                "Admin user not found for user having name '{}' and id '{}'.",
                shown(&path_user, "name"),
                path_user.get("_id").map(to_text).unwrap_or_default()
            )));
        }
    };
    let logged = person.unwrap_or(&path_user);
    let requested_by = match logged.get("email").filter(|email| is_truthy(email)) {
        Some(email) => {
            let name = logged.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
            format!("{name} ({})", to_text(email)).trim().to_owned()
        }
        None => match user.get("email").filter(|email| is_truthy(email)) {
            Some(email) => format!("{} ({})", shown(&user, "name"), to_text(email)),
            None => shown(&user, "name"),
        },
    };
    let requester = logged.get("_id").map(to_text);
    Ok(Account { user: Arc::new(user), requested_by, requester })
}

fn user_id(account: &Account) -> Outcome<bson::oid::ObjectId> {
    account.user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))
}

/// Does what a route asks : the data of the answer, or the errors.
///
/// # Errors
///
/// What the work threw, as the errors of the answer; [`Thrown::NotDone`] for what the Node.js backend does.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    api_path: &str,
    person: Option<&Document>,
) -> Outcome<Bson> {
    let empty = Document::new();
    let body = request.body.as_document().unwrap_or(&empty);
    let account = account(app, api_path, person).await?;
    Ok(match name {
        Name::Scan => {
            let settings =
                doc! { "includeLiveCatalog": body.get("includeLiveCatalog").cloned().unwrap_or(Bson::Undefined) };
            let scanned =
                scan::scan(app, &account.user, &account.requested_by, Some(&settings), Vec::new(), &Document::new())
                    .await?;
            Bson::Document(scanned.report)
        }
        Name::Report => scan::get_report(app, user_id(&account)?).await?.map_or(Bson::Null, Bson::Document),
        Name::Settings => {
            let mut changes = Document::new();
            for key in ["includeLiveCatalog", "autoScan"] {
                if let Some(Bson::Boolean(value)) = body.get(key) {
                    changes.insert(key, *value);
                }
            }
            Bson::Document(scan::update_settings(app, user_id(&account)?, &changes).await?)
        }
        Name::Export => Bson::Document(export(app, user_id(&account)?, body).await?),
        Name::Action => Bson::Document(super::actions::apply(app, &account.user, &account.requested_by, body).await?),
        Name::Preview => Bson::Document(super::actions::preview(app, &account.user, body).await?),
        Name::AutoScanStatus => Bson::Document(auto_scan_status(app, &account).await?),
        Name::AutoScanRun => {
            // `runCycle(user, { trigger: 'route', force: body.force === true })`
            let force = matches!(body.get("force"), Some(Bson::Boolean(true)));
            Bson::Document(
                super::auto_scan::run_cycle(app, &account.user, super::auto_scan::Trigger::Route { force }).await,
            )
        }
    })
}

/// What the page shows about the automatic scans (`getStatus`) : whether a local client of the admin (or of the
/// person asking) is connected on any server, the switches, and what the last cycle did.
async fn auto_scan_status(app: &App, account: &Account) -> Outcome<Document> {
    let admin_id = account.user.get("_id").map(to_text).unwrap_or_default();
    let report = scan::get_report(app, user_id(account)?).await?;
    let settings = report::effective_settings(report.as_ref().and_then(|report| report.get_document("settings").ok()));
    let mut ids = vec![admin_id.clone()];
    if let Some(requester) = account.requester.as_ref().filter(|requester| **requester != admin_id) {
        ids.push(requester.clone());
    }
    let mut connected = false;
    for id in &ids {
        if !crate::ws::registry::local_clients_of(app, id).await.is_empty() {
            connected = true;
            break;
        }
    }
    let flag = |name: &str| settings.get(name).cloned().unwrap_or(Bson::Boolean(true));
    Ok(doc! {
        "localClientConnected": connected,
        "autoScan": flag("autoScan"),
        "state": report.as_ref().and_then(|report| report.get("autoScan")).filter(|state| is_truthy(state)).cloned().unwrap_or(Bson::Null),
        "pace": {
            "tickMs": i64::try_from(super::AUTO_SCAN_TICK_MS).unwrap_or(i64::MAX),
            "factor": super::AUTO_SCAN_DURATION_FACTOR,
            "minIntervalMs": super::AUTO_SCAN_MIN_INTERVAL_MS,
            "maxIntervalMs": super::AUTO_SCAN_MAX_INTERVAL_MS,
        },
    })
}

/// The report as a file (`exportReport`) : Markdown, or the export object as YAML or JSON.
async fn export(app: &App, user_id: bson::oid::ObjectId, body: &Document) -> Outcome<Document> {
    let Some(report) = scan::get_report(app, user_id).await? else {
        return Err(Thrown::exception("Run a scan first."));
    };
    let millis = match report.get("generatedAt").filter(|value| is_truthy(value)) {
        Some(Bson::DateTime(date)) => date.timestamp_millis(),
        Some(Bson::String(text)) => {
            am_value::js::date::parse(text).unwrap_or_else(|| bson::DateTime::now().timestamp_millis())
        }
        _ => bson::DateTime::now().timestamp_millis(),
    };
    let stamp: String = am_value::js::date::iso_string(millis).unwrap_or_default().chars().take(10).collect();
    // The report as `lean()` reads it : the ids are texts.
    let row: Document = report.iter().map(|(key, value)| (key.clone(), lean(value))).collect();
    Ok(match body.get_str("format").unwrap_or_default() {
        "yaml" => {
            let content = am_value::yaml::write(&Bson::Document(super::render::export_object(&row)))
                .map_err(|_| Thrown::NotDone("a value the writer of YAML does not print"))?;
            doc! { "fileName": format!("api-security-report-{stamp}.yaml"), "content": content }
        }
        "json" => doc! {
            "fileName": format!("api-security-report-{stamp}.json"),
            "content": am_value::json::to_string_pretty(&Bson::Document(super::render::export_object(&row)), 4),
        },
        _ => doc! { "fileName": format!("api-security-report-{stamp}.md"), "content": super::render::markdown(&row) },
    })
}

fn lean(value: &Bson) -> Bson {
    match value {
        Bson::ObjectId(id) => Bson::String(id.to_hex()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_are_found_by_their_paths() {
        assert_eq!(
            Name::of_path("POST", "/api/sites/am-security-reports/admin/scan"),
            Some((Name::Scan, "admin".to_owned()))
        );
        assert_eq!(
            Name::of_path("POST", "/api/sites/am-security-reports/admin/auto-scan-run").map(|(name, _)| name),
            Some(Name::AutoScanRun)
        );
        assert_eq!(
            Name::of_path("POST", "/api/sites/am-security-reports/admin/preview"),
            Some((Name::Preview, "admin".to_owned()))
        );
        assert_eq!(Name::of_path("GET", "/api/sites/am-security-reports/admin/scan"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/am-security-reports//scan"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/am-security-reports/admin/nope"), None);
    }
}
