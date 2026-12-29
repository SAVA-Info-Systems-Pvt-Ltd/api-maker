//! The API Security Report & Actions : what the pre-hooks of an account do, the rules over its instance APIs, the
//! report, its fixes and the automatic scans (`src/utils/security` of the Node.js backend).
//!
//! The report looks at the two identities every request carries : the API user (`x-am-authorization`) with its
//! groups, which decide which APIs may be called, and the person behind the request (the token of an auth
//! provider), which the pre-hooks have to use to decide which rows that person may see or change.
//! The constants below are the ones of `ESecurityReport.ts`, shared by the backend and the admin panel.

mod actions;
pub mod auto_scan;
pub mod causes;
pub mod code;
mod combine;
pub mod fix_templates;
mod held_secrets;
pub mod hook_analyzer;
pub(crate) mod known;
mod live_catalog;
pub mod owner_column;
pub mod render;
pub mod report;
pub mod report_files;
pub mod routes;
pub mod rules;
pub mod scan;

/// The name of the one report every admin account has, and of its folder in git.
pub const REPORT_NAME: &str = "API Security Report";
/// Bumped whenever the shape of the findings or of the written files changes.
pub const REPORT_FORMAT_VERSION: i32 = 1;
/// How many scans are remembered for the trend of the score.
pub const HISTORY_LIMIT: usize = 60;
/// How many action records the log of the report keeps.
pub const ACTION_LOG_LIMIT: usize = 200;

/// The severities from the worst to the mildest, the order the report lists them in.
pub const SEVERITY_ORDER: [&str; 5] = ["CRITICAL", "HIGH", "MEDIUM", "LOW", "INFO"];

/// What an open finding takes away from the score ([`causes::score`] : the further ones of its cause and of its kind less).
#[must_use]
pub fn severity_weight(severity: &str) -> i64 {
    match severity {
        "CRITICAL" => 20,
        "HIGH" => 10,
        "MEDIUM" => 4,
        "LOW" => 1,
        _ => 0,
    }
}

/// How a custom API which asks for no token knows who calls it, as its settings say it (`publicAccess.check`).
pub const PUBLIC_CHECKS: [&str; 4] = ["SIGNATURE", "SHARED_KEY", STORED_KEY, "NONE"];
/// Each of its callers has a key of their own, kept in a table : the settings name the table and its column as well.
pub const STORED_KEY: &str = "STORED_KEY";

/// get-all, get-by-id, update-by-id ... : the filter is `g.req.query.find`. query, update-many, count ... : the
/// filter is `g.req.body.find`. save and master-save : the owner has to be stamped on the rows. The lists live with
/// the analysis of the hooks, which reads the APIs a hook picks by their id against them.
pub use am_code::hooks::{BODY_FIND_APIS, QUERY_FIND_APIS, STAMP_OWNER_APIS};
/// aggregate and distinct : the hook has to refuse them.
pub const UNSCOPABLE_APIS: [&str; 4] = hook_analyzer::UNSCOPABLE_IDS;

/// The families of instance APIs, in the order of `SECURITY_API_FAMILIES`.
pub const API_FAMILIES: [(&str, &[&str]); 4] = [
    ("QUERY_FIND", &QUERY_FIND_APIS),
    ("BODY_FIND", &BODY_FIND_APIS),
    ("STAMP_OWNER", &STAMP_OWNER_APIS),
    ("UNSCOPABLE", &UNSCOPABLE_APIS),
];

/// The family of an instance API id (`getSecurityApiFamily`).
#[must_use]
pub fn api_family(api_id: &str) -> Option<&'static str> {
    API_FAMILIES.iter().find(|(_, ids)| ids.contains(&api_id)).map(|(family, _)| *family)
}

/// Every instance API id the report reasons about (`getAllSecurityInstanceApiIds`).
#[must_use]
pub fn all_instance_api_ids() -> Vec<&'static str> {
    API_FAMILIES.iter().flat_map(|(_, ids)| ids.iter().copied()).collect()
}

/// The instance APIs only MongoDB has, by the ends of their ids : an SQL database answers them with an error.
const OF_MONGODB_ONLY: [&str; 3] = ["_POST_AGGREGATE", "_PUT_REPLACE_BY_ID", "_ARRAY_OPERATIONS"];

/// The ids of the instance APIs a table has, by the type of its instance : with a schema and without, 34 for MongoDB and 28 for
/// an SQL database.
#[must_use]
pub fn instance_api_ids_of(instance_type: &str) -> Vec<&'static str> {
    let is_there =
        |api: &&str| instance_type == "MONGO_DB" || !OF_MONGODB_ONLY.iter().any(|ending| api.ends_with(ending));
    all_instance_api_ids().into_iter().filter(is_there).collect()
}

/// Instance APIs which write or delete many rows in one call.
pub const BULK_WRITE_API_IDS: [&str; 4] =
    ["SCHEMA_POST_QUERY_DELETE", "SCHEMA_UPDATE_MANY", "GEN_POST_QUERY_DELETE", "GEN_UPDATE_MANY"];

/// System APIs which hand out secrets, run raw SQL, read or touch the cache of the whole account, change the tables,
/// or make the server itself call an address the caller chooses (another service of its network, the metadata of
/// the cloud, a database).
pub const DANGEROUS_SYSTEM_API_IDS: [&str; 13] = [
    "EXECUTE_PLAIN_QUERY",
    "GET_SECRET",
    "GET_REDIS_KEY",
    "SET_REDIS_KEY",
    "REMOVE_REDIS_KEY",
    "CUSTOM_USER_CACHING",
    "RESET_REDIS_CACHE_DB",
    "RESET_REDIS_CACHE_CUSTOM_APIS",
    "RESET_REDIS_CACHE_SYSTEM_APIS",
    "CREATE_INDEXES",
    "DROP_INDEXES",
    "CALL_EXTERNAL_API",
    "IS_VALID_CONNECTION_STRING",
];

/// A person token which lives longer than this is worth a warning.
pub const MAX_TOKEN_EXPIRY_SECONDS: i32 = 30 * 24 * 3600;

/// Column names which usually say who owns a row, best first.
pub const OWNER_COLUMN_HINTS: [&str; 35] = [
    "user_id",
    "userid",
    "owner_id",
    "ownerid",
    "owner",
    "created_by",
    "createdby",
    "customer_id",
    "customerid",
    "account_id",
    "accountid",
    "member_id",
    "memberid",
    "client_id",
    "clientid",
    "author_id",
    "authorid",
    "author",
    "employee_id",
    "employeeid",
    "seller_id",
    "sellerid",
    "buyer_id",
    "buyerid",
    "assigned_to",
    "assignedto",
    "tenant_id",
    "tenantid",
    "uid",
    "user",
    "customer",
    "created_by_id",
    "createdbyid",
    "submitted_by",
    "submittedby",
];

/// The place of a severity in [`SEVERITY_ORDER`].
#[must_use]
pub fn severity_index(severity: &str) -> Option<usize> {
    SEVERITY_ORDER.iter().position(|known| *known == severity)
}

/// `A` to `F` (`getSecurityGrade`).
#[must_use]
pub fn grade(score: i64) -> &'static str {
    match score {
        90.. => "A",
        75..=89 => "B",
        60..=74 => "C",
        40..=59 => "D",
        _ => "F",
    }
}

/// The line under the score (`getSecurityGradeLabel`).
#[must_use]
pub fn grade_label(grade: &str) -> &'static str {
    match grade {
        "A" => "Well protected",
        "B" => "Good, a few gaps",
        "C" => "Needs attention",
        "D" => "Data at risk",
        _ => "Unprotected",
    }
}

/// How often the loop of the automatic scans looks at the connected local clients.
pub const AUTO_SCAN_TICK_MS: u64 = 20_000;
/// The next automatic scan is this many times the duration of the last one after it ...
pub const AUTO_SCAN_DURATION_FACTOR: i64 = 100;
/// ... never closer than this ...
pub const AUTO_SCAN_MIN_INTERVAL_MS: i64 = 60_000;
/// ... never further than this.
pub const AUTO_SCAN_MAX_INTERVAL_MS: i64 = 30 * 60_000;
/// A scan whose inputs look unchanged still runs after this long.
pub const AUTO_SCAN_FORCE_AFTER_MS: i64 = 30 * 60_000;
/// After a failed automatic scan the next try waits this long.
pub const AUTO_SCAN_RETRY_AFTER_MS: i64 = 5 * 60_000;

/// The delay before the next automatic scan, from the duration of the last one (`computeSecurityAutoScanDelay`).
#[must_use]
pub fn auto_scan_delay(last_duration_ms: i64) -> i64 {
    (last_duration_ms.max(0) * AUTO_SCAN_DURATION_FACTOR).clamp(AUTO_SCAN_MIN_INTERVAL_MS, AUTO_SCAN_MAX_INTERVAL_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grade_and_delay() {
        assert_eq!((grade(90), grade(89), grade(60), grade(40), grade(39)), ("A", "B", "C", "D", "F"));
        assert_eq!(grade_label("C"), "Needs attention");
        assert_eq!(
            (auto_scan_delay(300), auto_scan_delay(20_000), auto_scan_delay(1_000)),
            (60_000, 1_800_000, 100_000)
        );
        assert_eq!(api_family("GEN_POST_COUNT"), Some("BODY_FIND"));
        assert_eq!(api_family("EXECUTE_PLAIN_QUERY"), None);
        assert_eq!(all_instance_api_ids().len(), 34);
        assert_eq!((instance_api_ids_of("MONGO_DB").len(), instance_api_ids_of("MYSQL").len()), (34, 28));
        assert!(instance_api_ids_of("POSTGRESQL").contains(&"GEN_GET_ALL"));
        assert!(!instance_api_ids_of("POSTGRESQL").iter().any(|api| api.ends_with("AGGREGATE")));
    }
}
