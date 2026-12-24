use bson::{bson, doc};

use super::*;
use crate::security::fix_templates::{RowScopeHook, row_scope_hook_code};

fn every_api() -> Vec<String> {
    crate::security::all_instance_api_ids().iter().map(|api| (*api).to_owned()).collect()
}

#[test]
fn apis_are_said_in_a_few_words() {
    let all = every_api();
    let schema: Vec<String> = all.iter().filter(|api| api.starts_with("SCHEMA_")).cloned().collect();
    let without =
        |of: &[String], end: &str| -> Vec<String> { of.iter().filter(|api| !api.ends_with(end)).cloned().collect() };
    let reads: Vec<String> =
        schema.iter().filter(|api| READS.contains(&api.trim_start_matches("SCHEMA_"))).cloned().collect();
    let writes: Vec<String> = schema.iter().filter(|api| !reads.contains(api)).cloned().collect();
    assert_eq!(apis_in_words(&all), format!("all {} APIs", all.len()));
    assert_eq!(apis_in_words(&schema), format!("all {} APIs with a schema", schema.len()));
    assert_eq!(apis_in_words(&without(&schema, "_AGGREGATE")), "all except aggregate");
    assert_eq!(apis_in_words(&reads), "all reads");
    assert_eq!(apis_in_words(&writes), "all writes");
    let mut more = reads.clone();
    more.push("SCHEMA_PUT_UPDATE_BY_ID".to_owned());
    assert_eq!(apis_in_words(&more), "all reads, and update by id");
    // Few names, and names which are no APIs of a table, stay as they are.
    assert_eq!(
        apis_in_words(&["SCHEMA_GET_ALL".to_owned(), "SCHEMA_POST_COUNT".to_owned()]),
        "SCHEMA_GET_ALL, SCHEMA_POST_COUNT"
    );
    assert_eq!(proof_in_words("a, b, c, d, e"), "a, b, c, d, e");
    assert_eq!(proof_in_words(&reads.join(", ")), "all reads");
}

/// A report like the one of a real account : many tables without a scope, each with the hook of the report and all its APIs.
fn a_long_report(count: usize) -> Document {
    let apis = every_api().join(", ");
    let findings: Vec<Document> = (0..count)
        .map(|at| {
            let table = format!("table_{at:03}");
            let code = row_scope_hook_code(&RowScopeHook {
                level: "COLLECTION".to_owned(),
                owner_column: format!("owner_{at}"),
                identity: "authAMDB".to_owned(),
                identity_field: "_id".to_owned(),
                deny_unscopable_apis: true,
                stamp_owner_on_writes: true,
                guard_internal_calls: true,
                generated_at: Some(0),
                ..RowScopeHook::default()
            });
            let mut finding = doc! {
                "key": format!("ROW_SCOPE_MISSING|mongodb:shop:{table}"), "type": "ROW_SCOPE_MISSING", "category": "ROW_GATE",
                "severity": if at % 3 == 0 { "CRITICAL" } else { "HIGH" },
                "title": format!("\"{table}\" is not scoped to the rows of the caller"), "status": "OPEN",
                "description": "Every person allowed on it reads and changes the rows of every other person.".repeat(3),
                "target": { "instanceName": "mongodb", "databaseName": "shop", "collectionName": &table, "apiIds": every_api() },
                "evidence": [{ "label": "Reachable APIs", "value": &apis }, { "label": "Granted through groups", "value": "app" }],
                "remediation": "Limit persons to their own rows.", "suggestedCode": &code, "suggestedCodeLanguage": "typescript",
                "actions": [
                    { "kind": "SET_ROW_ACCESS", "label": "Limit persons to their own rows", "isRecommended": true, "repository": { "changes": [
                        { "change": "CREATE", "file": format!("src/instance_api_settings/{table}/{table}.config.ts"), "language": "typescript", "content": "module.exports = {};" },
                    ] } },
                    { "kind": "ADD_ROW_SCOPE_HOOK", "label": "Add a row scoping pre-hook", "repository": { "changes": [
                        { "change": "CREATE", "file": format!("src/collection_hooks/Row_scope-{table}/Row_scope-{table}.ts"), "language": "typescript", "content": &code },
                    ] } },
                ],
            };
            if at > 0 && at < 30 {
                finding.insert("cause", doc! { "key": "ROW_SCOPE_MISSING|mongodb:shop:table_000", "title": "\"table_000\" is not scoped to the rows of the caller" });
            }
            finding
        })
        .collect();
    doc! {
        "name": "API Security Report", "generatedAt": bson::DateTime::from_millis(1_790_000_000_000), "generatedBy": "x",
        "summary": crate::security::report::summary(&findings), "findings": findings,
        "scope": { "databases": 1, "collections": 100, "databaseList": [
            { "instanceName": "mongodb", "databaseName": "shop", "tables": 100, "reached": 100, "purpose": "production" },
            { "instanceName": "mongodb", "databaseName": "old", "tables": 7, "reached": 0 },
        ] },
        "history": [{ "at": bson::DateTime::from_millis(0), "score": 5, "open": 100 }],
    }
}

/// The test of the notes : an account with 100 findings gives a `report.md` below 30 KB, and no file above 15 KB.
#[test]
fn a_hundred_findings_are_short_files() {
    let report = a_long_report(100);
    let files = of(&report).expect("files");
    let size =
        |name: &str| files.iter().find(|(file, _)| file == name).map(|(_, content)| content.len()).expect("the file");
    assert!(size("report.md") < 30_000, "{}", size("report.md"));
    for (file, content) in &files {
        assert!(content.len() <= 15_000 || file == "report.md", "{file} : {}", content.len());
    }
    let yaml = am_value::yaml::write(&Bson::Document(yaml_row(&report))).expect("YAML");
    assert!(yaml.len() < 15_000, "{}", yaml.len());
    // The code of the hook is there once, and each finding says its own lines.
    let of_findings: Vec<&(String, String)> = files.iter().filter(|(file, _)| file.starts_with("findings/")).collect();
    assert_eq!(of_findings.len(), 100);
    assert_eq!(
        files
            .iter()
            .filter(|(file, _)| file.starts_with("templates/"))
            .map(|(file, _)| file.as_str())
            .collect::<Vec<_>>(),
        ["templates/hook.ts"]
    );
    let (name, second) = of_findings[1];
    assert_eq!(name, "findings/ROW_SCOPE_MISSING/mongodb_shop_table_001.md");
    assert!(second.contains("Create `src/collection_hooks/Row_scope-table_001/Row_scope-table_001.ts` with the code of `templates/hook.ts`, with these lines"), "{second}");
    assert!(second.contains("const OWNER_COLUMN = 'owner_1';") && !second.contains("async function main"), "{second}");
    assert!(second.contains(&format!("- Reachable APIs : all {} APIs", every_api().len())), "{second}");
    assert!(second.contains("Goes with : [\"table_000\" is not scoped to the rows of the caller](../../findings/ROW_SCOPE_MISSING/mongodb_shop_table_000.md)."), "{second}");
}

/// The report lists what closes the most first, and links every finding.
#[test]
fn the_report_is_a_list_with_links() {
    let mut report = a_long_report(35);
    let fixed = doc! { "key": "x", "type": "X", "title": "An old one", "status": "FIXED", "statusAt": bson::DateTime::from_millis(1_790_000_000_000), "severity": "HIGH" };
    let skipped = doc! { "key": "y", "type": "Y", "title": "A public list", "status": "SKIPPED", "statusBy": "owner", "statusNote": "It is a price list", "statusAt": bson::DateTime::from_millis(1_790_000_000_000), "severity": "LOW" };
    report.get_array_mut("findings").expect("findings").extend([Bson::Document(fixed), Bson::Document(skipped)]);
    report.get_document_mut("scope").expect("a scope").insert("seesAllRows", bson!([{ "table": "shop.orders", "who": "persons whose role is ROOT (from the token)", "by": "the hook \"scope\"" }]));
    let files = of(&report).expect("files");
    let index = &files.iter().find(|(file, _)| file == "report.md").expect("report.md").1;
    let first = index.lines().find(|line| line.starts_with("- **CRITICAL**")).expect("a finding");
    assert_eq!(
        first,
        "- **CRITICAL** [\"table_000\" is not scoped to the rows of the caller](findings/ROW_SCOPE_MISSING/mongodb_shop_table_000.md) : closes 29 more"
    );
    assert!(index.contains("  - … and 21 more, listed in the finding"), "{index}");
    assert!(index.contains("### `mongodb` / `shop`"), "{index}");
    assert!(index.contains("- 2026-09-21 : An old one"), "{index}");
    assert!(index.contains("- LOW A public list : It is a price list (owner, 2026-09-21)"), "{index}");
    assert!(
        index.contains("| shop.orders | persons whose role is ROOT (from the token) | the hook \"scope\" |"),
        "{index}"
    );
    assert!(
        index.contains("- `mongodb` / `shop`, production : groups reach 100 of its 100 tables")
            && index.contains("- `mongodb` / `old` : no group reaches it"),
        "{index}"
    );
    // A finding which is fixed or skipped has no file.
    assert!(!files.iter().any(|(file, _)| file.contains("/X/") || file.contains("/Y/")));
    // Every link leads to a file.
    for link in
        index.split("](").skip(1).filter_map(|rest| rest.split(')').next()).filter(|link| link.starts_with("findings/"))
    {
        assert!(files.iter().any(|(file, _)| file == link), "{link}");
    }
}

/// A scan which finds the same writes the same files : nothing in them says when it ran.
#[test]
fn the_same_findings_are_the_same_files() {
    let report = a_long_report(5);
    let mut later = report.clone();
    later.insert("generatedAt", bson::DateTime::from_millis(1_800_000_000_000));
    later.insert("generatedBy", "somebody else");
    later
        .get_array_mut("history")
        .expect("the history")
        .push(bson!({ "at": bson::DateTime::from_millis(1), "score": 5, "open": 5 }));
    assert_eq!(of(&report).ok(), of(&later).ok());
    assert_eq!(yaml_row(&report), yaml_row(&later));
}

#[test]
fn a_file_too_long_is_cut_at_its_longest_line() {
    let lines = vec!["short".to_owned(), "x".repeat(50_000), "end".to_owned()];
    let text = fitted(lines, 15_000);
    assert!(text.len() <= 15_000 && text.starts_with("short\nxxx") && text.ends_with("\nend"), "{}", text.len());
    assert!(text.contains("characters more : the button of the page makes the whole change)"));
    let many = vec!["a line of a list".to_owned(); 5000];
    assert!(fitted(many, 15_000).len() <= 15_000);
    assert_eq!(fitted(vec!["a".to_owned(), "b".to_owned()], 100), "a\nb");
}

#[test]
fn names_of_files_are_told_apart() {
    let finding = |key: &str| doc! { "key": key, "type": "A" };
    let findings = [finding("A|x:y"), finding("A|x/y"), finding("A|X_Y"), finding("A|")];
    let files = files_of(&findings.iter().collect::<Vec<_>>());
    let mut names: Vec<&String> = files.values().collect();
    names.sort();
    assert_eq!(names, ["findings/A/X_Y_3.md", "findings/A/finding.md", "findings/A/x_y.md", "findings/A/x_y_2.md"]);
}
