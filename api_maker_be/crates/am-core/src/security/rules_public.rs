//! The rules of the custom APIs which ask for no token (`apiAccessType: IS_PUBLIC`). Some have to : a payment provider, a
//! marketplace or an installed program sends no token of API Maker, it signs what it sends or sends a key. Such an API says
//! so in its settings (`publicAccess`), and the report reads in its code that it is true
//! ([`super::super::code::scanner::CallerCheck`]). Some are open on purpose : a price list, the pixel of a mail. Then the
//! report reads that nothing in them is for somebody only.

use am_sandbox::Family;

use super::super::STORED_KEY;
use super::super::code::reader::norm;
use super::super::code::scanner::{CallerCheck, Checked, Context, StoredKey, Touched};
use super::*;

/// What the settings of a custom API say of its callers (`publicAccess`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PublicAccess {
    /// `SIGNATURE`, `SHARED_KEY`, `STORED_KEY` or `NONE`.
    check: String,
    /// Who calls it, and why it sends no token.
    reason: String,
    /// The table and the column the keys of its callers stand in (`STORED_KEY`).
    table: String,
    column: String,
}

impl PublicAccess {
    pub(super) fn of(given: &Document) -> Option<Self> {
        let said = given.get_document("publicAccess").ok()?;
        let text = |name: &str| text_at(said, name).trim().to_owned();
        Some(Self { check: text("check"), reason: text("reason"), table: text("table"), column: text("column") })
    }

    fn is_checked(&self) -> bool {
        self.check == "SIGNATURE" || self.check == "SHARED_KEY" || self.check == STORED_KEY
    }

    /// The table and the column of the keys of its callers.
    pub(super) fn stored_in(&self) -> Option<(&str, &str)> {
        let is_named = self.check == STORED_KEY && !self.table.is_empty() && !self.column.is_empty();
        is_named.then_some((self.table.as_str(), self.column.as_str()))
    }

    /// `a signature`
    fn by(&self) -> &'static str {
        match self.check.as_str() {
            "SIGNATURE" => "a signature",
            "SHARED_KEY" => "a shared key",
            _ => "a key of their own",
        }
    }
}

/// The checks of the custom APIs which ask for no token, by their ids : the ones of their hooks and of their code, in the
/// order they run in.
pub(super) fn checks_of<'s>(scanned: &ScannedCode<'s>) -> HashMap<&'s str, CallerCheck> {
    let mut checks: HashMap<&str, CallerCheck> = HashMap::new();
    for of_hooks in [true, false] {
        for (unit, found) in &scanned.units {
            let is_hook = unit.kind == "CUSTOM_API_HOOK" && unit.role == "PRE_HOOK";
            if (of_hooks && !is_hook) || (!of_hooks && unit.kind != "CUSTOM_API") {
                continue;
            }
            let known = checks.entry(unit.doc_id.as_str()).or_default();
            known.touched.extend(found.caller_check.touched.iter().cloned());
            if known.stored_key.is_none() {
                known.stored_key.clone_from(&found.caller_check.stored_key);
            }
            if known.checked.as_ref().is_some_and(|checked| checked.constant_time) {
                continue;
            }
            if known.database_first.is_none() {
                known.database_first = found.caller_check.database_first;
            }
            if let Some(checked) = &found.caller_check.checked {
                known.checked = Some(checked.clone());
            }
        }
    }
    checks
}

/// `line 12 checks a signature in constant time`
fn said(checked: &Checked) -> String {
    format!(
        "line {} {} {}",
        checked.line,
        if checked.is_signature { "checks a signature" } else { "compares a key" },
        if checked.constant_time { "in constant time" } else { "letter by letter" }
    )
}

/// Why the check the settings name does not hold, in a sentence : `None` when it does.
fn problem(said: &PublicAccess, check: &CallerCheck) -> Option<String> {
    if said.check == STORED_KEY { problem_of_a_stored_key(said, check) } else { problem_of_a_secret(check) }
}

/// The same for a key each caller has of their own : a row is found by it, and nobody goes on without one. A row which is found
/// by something else (the id of the key) and whose secret is compared then is as good.
fn problem_of_a_stored_key(said: &PublicAccess, check: &CallerCheck) -> Option<String> {
    if check.holds() && check.checked.as_ref().is_some_and(|checked| checked.from_a_table.is_some()) {
        return None;
    }
    let place = said.stored_in().map_or_else(String::new, |(table, column)| format!(" by \"{column}\" of \"{table}\""));
    let Some(key) = &check.stored_key else {
        return Some(format!(
            "No line of its code finds a row{place} with the key the caller sends : as a text (String(g.req.headers['x-api-key'])), or the hash of one."
        ));
    };
    if let Some((table, column)) = said.stored_in()
        && (norm(column) != norm(&key.column)
            || key.table.as_deref().is_some_and(|known| !same_collection(known, table)))
    {
        return Some(format!(
            "Line {} finds a row by \"{}\", and the settings name \"{column}\" of \"{table}\".",
            key.line, key.column
        ));
    }
    if let Some(line) = key.written_first {
        return Some(format!(
            "Line {line} writes into the database, and only line {} finds out who calls : whoever finds the URL makes the code write.",
            key.line
        ));
    }
    (!key.refuses)
        .then(|| format!("Line {} looks for the row of the key, and the code goes on when there is none.", key.line))
}

/// The same for a secret of the account.
fn problem_of_a_secret(check: &CallerCheck) -> Option<String> {
    let Some(checked) = &check.checked else {
        return Some("No line of its code compares something the caller sends with a secret of the account, and goes by the answer.".to_owned());
    };
    if let Some(line) = check.database_first {
        return Some(format!(
            "Line {line} uses the database, and only line {} checks who calls : whoever finds the URL makes the server work, and learns from what it does.",
            checked.line
        ));
    }
    (!checked.constant_time).then(|| {
        format!(
            "Line {} compares letter by letter : the time it takes tells the caller how many letters are right, and the rest is a matter of patience.",
            checked.line
        )
    })
}

/// The action which writes who calls a public API into its settings (`SET_PUBLIC_ACCESS`).
fn say_who_calls(api: &CustomApi, check: &CallerCheck, recommended: bool) -> Document {
    let mut params = doc! { "customApiId": &api.id, "customApiName": &api.name };
    if let Some(checked) = check.checked.as_ref().filter(|_| check.holds()) {
        params.insert("check", if checked.is_signature { "SIGNATURE" } else { "SHARED_KEY" });
    } else if let Some(key) = holding_key(check) {
        params.insert("check", STORED_KEY);
        params.insert("column", &key.column);
        params.extend(key.table.as_ref().map(|table| ("table".to_owned(), Bson::from(table.as_str()))));
    }
    doc! {
        "kind": "SET_PUBLIC_ACCESS",
        "label": "Say who calls it",
        "description": "Writes publicAccess into the Basic Info of the custom API : how it knows its callers (a signature, a shared key, a key of their own, or nobody has to be known), and why they send no token. It is kept in git, and the report checks that the code does it.",
        "isRecommended": recommended,
        "params": params,
        "choices": { "checks": super::super::PUBLIC_CHECKS.to_vec() },
    }
}

/// The row an API finds by a key of the caller, when nobody goes on without one and nothing is written before.
fn holding_key(check: &CallerCheck) -> Option<&StoredKey> {
    check.stored_key.as_ref().filter(|key| key.refuses && key.written_first.is_none())
}

fn target_of(api: &CustomApi) -> Document {
    doc! {
        "customApiName": &api.name,
        "customApiId": &api.id,
        "pageRoute": PAGE_CUSTOM_APIS,
        "pageQuery": { "custom_api": &api.id },
        "gitPath": custom_api_settings_path(&api.name),
    }
}

/// The custom APIs which ask for no token : what each says of its callers, held to what its code does.
pub(super) fn custom_apis(
    snapshot: &Snapshot,
    checks: &HashMap<&str, CallerCheck>,
    context: &Context,
) -> Vec<Finding<'static>> {
    let none = CallerCheck::default();
    let public = snapshot.custom_apis.iter().filter(|api| api.api_access_type.as_deref() == Some(IS_PUBLIC));
    public
        .map(|api| {
            let check = checks.get(api.id.as_str()).unwrap_or(&none);
            match &api.public_access {
                Some(said) if said.is_checked() => match problem(said, check) {
                    Some(problem) => check_missing(snapshot, api, said, check, &problem),
                    None => knows_its_callers(api, said, check),
                },
                Some(said) => open_on_purpose(api, said, check, context),
                None => public_api(api, None, check, &[]),
            }
        })
        .collect()
}

/// What the report shows of a public API : its path, what its settings say, its check in the code.
fn proof_of(api: &CustomApi, declared: Option<&PublicAccess>, check: &CallerCheck) -> Vec<Bson> {
    let mut proof = vec![evidence("Path", api.path.clone().unwrap_or_default())];
    if let Some(said) = declared {
        proof.push(evidence("Its settings say", format!("check: '{}' : {}", said.check, said.reason)));
    }
    if let Some(checked) = &check.checked {
        proof.push(evidence("Check in the code", said(checked)));
    }
    if let Some(key) = &check.stored_key {
        let table = key.table.as_ref().map(|table| format!(" of \"{table}\"")).unwrap_or_default();
        proof.push(evidence("Key in a table", format!("line {} finds a row by \"{}\"{table}", key.line, key.column)));
    }
    proof
}

/// An API which says how it knows its callers, and does it : told, and nothing to do.
fn knows_its_callers(api: &CustomApi, said: &PublicAccess, check: &CallerCheck) -> Finding<'static> {
    let (name, how) = (&api.name, said.by());
    let reason = said.reason.trim_end_matches('.');
    let description = if said.check == STORED_KEY {
        format!(
            "The API needs no token : {reason}. Its code finds the row of the caller by the key they send, and goes no further without one, as its settings say."
        )
    } else {
        format!(
            "The API needs no token : {reason}. Its code checks {how} before it uses the database, in a time which tells nothing, as its settings say."
        )
    };
    Finding {
        kind: "CUSTOM_API_PUBLIC",
        category: "PUBLIC_ACCESS",
        severity: "INFO",
        title: format!("Custom API \"{name}\" is public, and knows its callers by {how}"),
        description,
        target: target_of(api),
        evidence: proof_of(api, Some(said), check),
        remediation: if said.check == STORED_KEY {
            "Nothing to do. Keep the keys hashed, and give a caller a new one when somebody who knew the old one leaves."
        } else {
            "Nothing to do. Keep the secret in Secret Management, and change it when somebody who knew it leaves."
        },
        actions: vec![open_page("Open the custom API", PAGE_CUSTOM_APIS)],
        key: vec!["CUSTOM_API_PUBLIC".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    }
}

/// An API which nobody has to be known for (`check: 'NONE'`) : a price list, the pixel of a mail. Told, once nothing in it is
/// for somebody only ; else what it does which is.
fn open_on_purpose(api: &CustomApi, said: &PublicAccess, check: &CallerCheck, context: &Context) -> Finding<'static> {
    let missing = what_is_for_somebody(check, context);
    if !missing.is_empty() {
        return public_api(api, Some(said), check, &missing);
    }
    let name = &api.name;
    Finding {
        kind: "CUSTOM_API_PUBLIC",
        category: "PUBLIC_ACCESS",
        severity: "INFO",
        title: format!("Custom API \"{name}\" is public on purpose"),
        description: format!(
            "The API needs no token : {}. Its code changes nothing with what a caller sends, and it reads no rows which belong to somebody.",
            said.reason.trim_end_matches('.')
        ),
        target: target_of(api),
        evidence: proof_of(api, Some(said), check),
        remediation: "Nothing to do. The report asks again when its code reads or changes more than now.",
        actions: vec![open_page("Open the custom API", PAGE_CUSTOM_APIS)],
        key: vec!["CUSTOM_API_PUBLIC".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    }
}

/// Why an API is not only for everybody : each reason in a sentence.
fn what_is_for_somebody(check: &CallerCheck, context: &Context) -> Vec<String> {
    let mut missing = Vec::new();
    let is_of_persons = |table: &str| {
        context.owned_tables.iter().any(|owned| same_collection(&owned.table, table))
            || context.users_tables.iter().any(|users| same_collection(&users.table, table))
    };
    for Touched { table, line, writes, by_input, .. } in &check.touched {
        let named = table.as_ref().map_or_else(|| "a table".to_owned(), |table| format!("\"{table}\""));
        let said = match table {
            _ if *writes && *by_input => format!("Line {line} changes {named} with what the caller sends."),
            Some(table) if !writes && is_of_persons(table) => {
                format!("Line {line} reads {named}, whose rows belong to persons.")
            }
            None if !writes => format!("Line {line} reads a table whose name the report could not read."),
            _ => continue,
        };
        if !missing.contains(&said) {
            missing.push(said);
        }
    }
    missing
}

/// `CUSTOM_API_PUBLIC` : an API anybody may call, which says nothing of its callers, or that nobody has to be known and does
/// more than that (`missing`).
fn public_api(
    api: &CustomApi,
    declared: Option<&PublicAccess>,
    check: &CallerCheck,
    missing: &[String],
) -> Finding<'static> {
    let name = &api.name;
    let mut proof = proof_of(api, declared, check);
    // In its own code, or through the classes it calls.
    let used_at = check.uses_the_database_at();
    let uses_the_database = api.uses_sys_db || used_at.is_some();
    if let Some(line) = used_at {
        proof.push(evidence("Uses the database", format!("line {line}")));
    }
    for (at, said) in missing.iter().enumerate() {
        proof.push(evidence(&format!("More than public, {}", at + 1), said.clone()));
    }
    let is_open_on_purpose = declared.is_some();
    let holds = check.holds() || holding_key(check).is_some();
    let mut actions = Vec::new();
    if !is_open_on_purpose {
        actions.push(say_who_calls(api, check, holds));
    }
    actions.push(doc! {
        "kind": "REQUIRE_TOKEN_ACCESS",
        "label": "Require a token",
        "description": "Writes apiAccessType TOKEN_ACCESS into the Basic Info of the custom API : every caller needs the token of an API user.",
        "isRecommended": uses_the_database && !holds && !is_open_on_purpose,
        "params": { "customApiId": &api.id, "customApiName": name },
    });
    actions.push(open_page("Open the custom API", PAGE_CUSTOM_APIS));
    let description = match (missing, holds, uses_the_database) {
        ([_, ..], ..) => format!(
            "Its settings say that everybody may call it. It does more than what is for everybody : {}",
            missing.join(" ")
        ),
        (_, true, _) => "The API needs no token, and its code checks who calls it. Its settings do not say so : write it down (publicAccess), and the report goes on checking it.".to_owned(),
        (_, false, true) => "The API needs no token and its code uses the database. Make sure it only returns what anyone may see, and that its inputs cannot widen the query (a find or an id taken from the request).".to_owned(),
        (_, false, false) => "The API needs no token. Fine for a login or a health check, worth a look for anything else.".to_owned(),
    };
    Finding {
        kind: "CUSTOM_API_PUBLIC",
        category: "PUBLIC_ACCESS",
        severity: if uses_the_database && !holds { "MEDIUM" } else { "LOW" },
        title: format!(
            "Custom API \"{name}\" is public{}",
            if uses_the_database { " and uses the database" } else { "" }
        ),
        description,
        target: target_of(api),
        evidence: proof,
        remediation: if is_open_on_purpose {
            "Take out what is not for everybody, or ask for a token. An API with a reason and nothing of a person in it is only told."
        } else {
            "Keep public custom APIs few, small and explicit about what they return, and say in their settings who calls them (publicAccess). Everything else should be TOKEN_ACCESS."
        },
        actions,
        key: vec!["CUSTOM_API_PUBLIC".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    }
}

/// `PUBLIC_CHECK_MISSING` : the settings say that the code knows its callers, and the code does not.
fn check_missing(
    snapshot: &Snapshot,
    api: &CustomApi,
    said_so: &PublicAccess,
    check: &CallerCheck,
    problem: &str,
) -> Finding<'static> {
    let name = &api.name;
    let (is_signature, is_stored) = (said_so.check == "SIGNATURE", said_so.check == STORED_KEY);
    let mut proof = vec![
        evidence("Path", api.path.clone().unwrap_or_default()),
        evidence("Its settings say", format!("check: '{}' : {}", said_so.check, said_so.reason)),
        evidence("What is wrong", problem),
    ];
    if let Some(checked) = &check.checked {
        proof.push(evidence("Check in the code", said(checked)));
    }
    let family = Family::of_language(Some(api.language.as_str())).unwrap_or(Family::JavaScript);
    let path = api.path.as_deref().filter(|path| !path.is_empty()).unwrap_or("/<path>");
    Finding {
        kind: "PUBLIC_CHECK_MISSING",
        category: "PUBLIC_ACCESS",
        severity: "HIGH",
        title: format!(
            "Custom API \"{name}\" says that it checks {}, and the check does not hold",
            if is_stored { "a key of each caller" } else { said_so.by() }
        ),
        description: format!(
            "The API needs no token, and its settings say that its code knows who calls it (check: '{}'). {problem}",
            said_so.check
        ),
        target: target_of(api),
        evidence: proof,
        remediation: if is_stored {
            "Find the row of the caller first, by the hash of the key they send, and refuse when there is none. Write nothing before."
        } else {
            "Check the caller first, before anything else the code does, with g.sys.system.verifySignature : it compares in a time which tells nothing. Go on only when it answers true."
        },
        actions: vec![open_page("Open the custom API", PAGE_CUSTOM_APIS)],
        key: vec!["PUBLIC_CHECK_MISSING".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: Some(format!(
            "# a call of anybody, with a signature of nobody :\ncurl -X POST \"$BASE/api/custom-api/$ADMIN{path}\" -H \"content-type: application/json\" -H \"x-signature: 00\" -d '{{}}'"
        )),
        code: Some((
            match said_so.stored_in() {
                Some((table, column)) => {
                    // (With the place the table has, when the account knows it.)
                    let known =
                        snapshot.collections.iter().find(|known| same_collection(&known.collection_name, table));
                    let place = known.map_or(["sql", "shop", table], |known| {
                        [known.instance_name.as_str(), known.database_name.as_str(), known.collection_name.as_str()]
                    });
                    fix_templates::stored_key_code(family, place, column)
                }
                None => fix_templates::caller_check_code(family, is_signature),
            },
            family.language().0,
        )),
        reviews: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHECKED: &str = "import * as crypto from 'crypto';\nasync function main(g) {\n  const secret = await g.sys.system.getSecret('shop.webhook');\n  const expected = crypto.createHmac('sha256', secret).update(g.req.rawBody).digest();\n  if (!crypto.timingSafeEqual(expected, Buffer.from(String(g.req.headers['x-signature']), 'hex'))) throw new Error('No');\n  return g.sys.db.updateById({ instance: 'sql', database: 'shop', collection: 'orders', id: g.req.body.id, updateData: { paid: true } });\n}\nmodule.exports = main;";

    /// An account with one public custom API : its code, and what its settings say.
    fn account(code: &str, said: Document) -> Document {
        let mut api = doc! {
            "_id": "a1", "name": "Stripe", "path": "/stripe", "apiAccessType": "IS_PUBLIC", "usesSysDb": code.contains("g.sys.db"),
            "codeLanguage": "typescript", "basicInfo": "import * as T from 'types';\nmodule.exports = {\n    name: 'Stripe',\n};",
        };
        api.extend(said);
        doc! {
            "customApis": [api],
            "codeUnits": [{
                "kind": "CUSTOM_API", "role": "CUSTOM_API", "collection": "custom_apis", "docId": "a1", "name": "Stripe",
                "codeLanguage": "typescript", "public": true, "code": code, "place": { "field": "functionCode" },
                "pageRoute": PAGE_CUSTOM_APIS, "pageQuery": {},
            }],
        }
    }

    /// The finding about the API : its type, its severity, and the kinds of its actions, the recommended ones with a `*`.
    fn told(account: &Document) -> (Document, String, String) {
        let found = evaluate(&Snapshot::of(account));
        let of_the_api: Vec<&Document> =
            found.iter().filter(|finding| finding.get_str("category").ok() == Some("PUBLIC_ACCESS")).collect();
        let [finding] = of_the_api[..] else { panic!("one finding : {of_the_api:?}") };
        let actions = finding.get_array("actions").expect("actions");
        let kinds: Vec<String> = actions
            .iter()
            .filter_map(Bson::as_document)
            .map(|action| {
                let star = if action.get_bool("isRecommended").unwrap_or(false) { "*" } else { "" };
                format!("{}{star}", text_at(action, "kind"))
            })
            .collect();
        (finding.clone(), format!("{} {}", text_at(finding, "type"), text_at(finding, "severity")), kinds.join(" "))
    }

    fn says(check: &str) -> Document {
        doc! { "publicAccess": { "check": check, "reason": "Called by Stripe" } }
    }

    /// The test of the notes : a webhook which checks the signature before its first use of the database is told, the same
    /// code with the check after it is a hole.
    #[test]
    fn a_webhook_is_held_to_what_its_settings_say() {
        let (finding, kind, actions) = told(&account(CHECKED, says("SIGNATURE")));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC INFO", "OPEN_PAGE"));
        assert_eq!(text_at(&finding, "title"), "Custom API \"Stripe\" is public, and knows its callers by a signature");
        assert!(text_at(&finding, "description").starts_with("The API needs no token : Called by Stripe."));

        let late = CHECKED.replace("const secret", "const before = await g.sys.db.getAll({ instance: 'sql', database: 'shop', collection: 'orders' });\n  const secret");
        let (finding, kind, _) = told(&account(&late, says("SIGNATURE")));
        assert_eq!(kind, "PUBLIC_CHECK_MISSING HIGH");
        assert!(
            text_at(&finding, "description").contains("Line 3 uses the database, and only line 6 checks who calls"),
            "{finding}"
        );
        assert!(text_at(&finding, "suggestedCode").contains("g.sys.system.verifySignature({"), "{finding}");

        // Letter by letter, and no check at all.
        let slow = CHECKED.replace(
            "!crypto.timingSafeEqual(expected, Buffer.from(String(g.req.headers['x-signature']), 'hex'))",
            "expected !== g.req.headers['x-signature']",
        );
        let (finding, kind, _) = told(&account(&slow, says("SIGNATURE")));
        assert_eq!(kind, "PUBLIC_CHECK_MISSING HIGH");
        assert!(text_at(&finding, "description").contains("compares letter by letter"), "{finding}");
        let (finding, kind, _) =
            told(&account("async function main(g) { return g.sys.db.getAll({}); }", says("SHARED_KEY")));
        assert_eq!(kind, "PUBLIC_CHECK_MISSING HIGH");
        assert!(text_at(&finding, "title").contains("says that it checks a shared key"), "{finding}");

        // Nobody has to be known : only told, or worse when the database is read. Nobody asks again who calls.
        let (_, kind, actions) = told(&account("async function main(g) { return { ok: true }; }", says("NONE")));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC INFO", "OPEN_PAGE"));
        let (_, kind, _) = told(&account("async function main(g) { return g.sys.db.getAll({}); }", says("NONE")));
        assert_eq!(kind, "CUSTOM_API_PUBLIC MEDIUM");
    }

    /// The tables of a shop : its products are for everybody, its orders and its users are not.
    fn with_tables(mut account: Document) -> Document {
        let table = |name: &str, columns: &[&str]| {
            doc! { "instanceName": "sql", "instanceType": "POSTGRESQL", "databaseName": "shop", "collectionName": name, "hasSchema": true, "columns": columns.to_vec(), "primaryKey": "id" }
        };
        account.insert(
            "instances",
            vec![doc! { "_id": "i1", "name": "sql", "type": "POSTGRESQL", "reachable": true, "databases": ["shop"] }],
        );
        account.insert(
            "collections",
            vec![
                table("products", &["id", "name", "price"]),
                table("orders", &["id", "user_id", "total"]),
                table("users", &["id", "email", "password", "mail_link"]),
            ],
        );
        account.insert("authProviders", vec![doc! { "_id": "p1", "name": "people", "active": true, "generatorType": "DB_TOKEN_GENERATOR", "instance": "sql", "database": "shop", "collection": "users", "usernameColumn": "email", "passwordColumn": "password" }]);
        account
    }

    /// An API whose callers have a key of their own : its settings name the column, and its code has to find the row by it,
    /// refuse everybody without one, and write nothing before.
    #[test]
    fn a_key_of_each_caller_is_held_to_what_the_settings_say() {
        let stored = |column: &str| doc! { "publicAccess": { "check": "STORED_KEY", "table": "users", "column": column, "reason": "Called by programs of our customers" } };
        let code = |before: &str, find: &str, refuses: &str| {
            format!(
                "import * as crypto from 'crypto';\nasync function main(g) {{\n  {before}\n  const key = crypto.createHash('sha256').update(String(g.req.headers['x-api-key'])).digest('hex');\n  const [user] = await g.sys.db.query({{ instance: 'sql', database: 'shop', collection: 'users', find: {{ {find}: key }} }});\n  {refuses}\n  return g.sys.db.query({{ instance: 'sql', database: 'shop', collection: 'orders', find: {{ user_id: user.id }} }});\n}}\nmodule.exports = main;"
            )
        };
        let refuses = "if (!user) throw new Error('Wrong key.');";
        // The name of the column says nothing (`mail_link`). The settings do.
        let (finding, kind, actions) =
            told(&with_tables(account(&code("", "mail_link", refuses), stored("mail_link"))));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC INFO", "OPEN_PAGE"), "{finding}");
        assert_eq!(
            text_at(&finding, "title"),
            "Custom API \"Stripe\" is public, and knows its callers by a key of their own"
        );
        // Nobody is refused, something is written before, no row is found by the key, by another column.
        let writes = "await g.sys.db.saveSingleOrMultiple({ instance: 'sql', database: 'shop', collection: 'products', saveData: { name: 'call' } });";
        for (code, says) in [
            (code("", "mail_link", ""), "the code goes on when there is none"),
            (code(writes, "mail_link", refuses), "Line 3 writes into the database, and only line 5 finds out who calls"),
            ("async function main(g) { return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'products' }); }".to_owned(), "No line of its code finds a row by \"mail_link\" of \"users\""),
            (code("", "apiToken", refuses), "Line 5 finds a row by \"apiToken\", and the settings name \"mail_link\" of \"users\""),
        ] {
            let (finding, kind, _) = told(&with_tables(account(&code, stored("mail_link"))));
            assert_eq!(kind, "PUBLIC_CHECK_MISSING HIGH", "{code}");
            assert!(text_at(&finding, "description").contains(says), "{says} : {}", text_at(&finding, "description"));
            assert!(text_at(&finding, "suggestedCode").contains("instance: 'sql', database: 'shop', collection: 'users'"), "{finding}");
        }
        // An API which does it and says nothing : the column is proposed.
        let (finding, kind, _) = told(&with_tables(account(&code("", "apiToken", refuses), doc! {})));
        assert_eq!(kind, "CUSTOM_API_PUBLIC LOW");
        let action = finding.get_array("actions").expect("actions")[0].as_document().cloned().expect("an action");
        assert_eq!(
            action.get_document("params").expect("params"),
            &doc! { "customApiId": "a1", "customApiName": "Stripe", "check": "STORED_KEY", "column": "apiToken", "table": "users" }
        );
    }

    /// The secret of a webhook can stand in a table : each shop has one of its own. The read which gives it is part of the check.
    #[test]
    fn the_secret_of_a_check_can_come_from_the_database() {
        let code = "async function main(g) {\n  const [shop] = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'products', find: { id: String(g.req.headers['x-shop']) } });\n  const isRight = shop && await g.sys.system.verifySignature({ secret: shop.webhook_secret, payload: g.req.rawBody, signature: g.req.headers['x-signature'] });\n  if (!isRight) throw new Error('No');\n  return g.sys.db.updateById({ instance: 'sql', database: 'shop', collection: 'orders', id: g.req.body.id, updateData: { paid: true } });\n}\nmodule.exports = main;";
        let (finding, kind, actions) = told(&with_tables(account(code, says("SIGNATURE"))));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC INFO", "OPEN_PAGE"), "{finding}");
        // Any other use of the database before the check stays a hole.
        let late = code.replace(
            "  const [shop]",
            "  await g.sys.db.getAll({ instance: 'sql', database: 'shop', collection: 'orders' });\n  const [shop]",
        );
        assert_eq!(told(&with_tables(account(&late, says("SIGNATURE")))).1, "PUBLIC_CHECK_MISSING HIGH");
    }

    /// A price list is public on purpose : with a reason, and nothing in it which is for somebody only.
    #[test]
    fn an_api_which_is_open_on_purpose_is_only_told() {
        let reads = |table: &str, more: &str| {
            format!(
                "async function main(g) {{\n  {more}\n  return g.sys.db.query({{ instance: 'sql', database: 'shop', collection: '{table}', find: {{}} }});\n}}\nmodule.exports = main;"
            )
        };
        let (finding, kind, actions) = told(&with_tables(account(&reads("products", ""), says("NONE"))));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC INFO", "OPEN_PAGE"), "{finding}");
        assert_eq!(text_at(&finding, "title"), "Custom API \"Stripe\" is public on purpose");
        let counts = "await g.sys.db.saveSingleOrMultiple({ instance: 'sql', database: 'shop', collection: 'products', saveData: { name: 'seen' } });";
        assert_eq!(told(&with_tables(account(&reads("products", counts), says("NONE")))).1, "CUSTOM_API_PUBLIC INFO");
        let saves = counts.replace("'seen'", "g.req.body.name");
        for (code, missing) in [
            (reads("products", &saves), "Line 2 changes \"products\" with what the caller sends."),
            (reads("orders", ""), "Line 3 reads \"orders\", whose rows belong to persons."),
            (reads("users", ""), "Line 3 reads \"users\", whose rows belong to persons."),
            (
                reads("products", "").replace("'products'", "g.req.body.table"),
                "Line 3 reads a table whose name the report could not read.",
            ),
        ] {
            let (finding, kind, _) = told(&with_tables(account(&code, says("NONE"))));
            assert_eq!(kind, "CUSTOM_API_PUBLIC MEDIUM", "{code}");
            assert!(
                text_at(&finding, "description").contains(missing),
                "{missing} : {}",
                text_at(&finding, "description")
            );
        }
    }

    /// What a public API does counts, wherever it does it : in its own code or through a class.
    #[test]
    fn an_api_which_uses_the_database_through_a_class_uses_it() {
        let call = "g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find: { open: true } })";
        let itself = with_tables(account(
            &format!("async function main(g) {{ return {call}; }}\nmodule.exports = main;"),
            doc! {},
        ));
        let mut through = with_tables(account(
            "import * as Orders from 'shop/Orders';\nasync function main(g) { return Orders.open(g); }\nmodule.exports = main;",
            doc! {},
        ));
        through.get_array_mut("codeUnits").expect("units").push(Bson::Document(doc! {
            "kind": "UTILITY_CLASS", "role": "INTERNAL", "collection": "utility_classes", "docId": "u1", "name": "shop/Orders",
            "codeLanguage": "typescript", "public": false, "place": { "field": "utilityClassCode" }, "pageRoute": "", "pageQuery": {},
            "code": format!("class Orders {{ async open(g) {{ return {call}; }} }}\nexport = new Orders();"),
        }));
        assert_eq!(told(&itself).1, "CUSTOM_API_PUBLIC MEDIUM");
        let (finding, kind, _) = told(&through);
        assert_eq!(kind, "CUSTOM_API_PUBLIC MEDIUM", "{finding}");
        assert_eq!(text_at(&finding, "title"), "Custom API \"Stripe\" is public and uses the database");
    }

    /// An API which says nothing : who calls it is asked, and proposed where the code tells.
    #[test]
    fn a_public_api_is_asked_who_calls_it() {
        let (finding, kind, actions) = told(&account(CHECKED, doc! {}));
        assert_eq!(kind, "CUSTOM_API_PUBLIC LOW");
        assert_eq!(actions, "SET_PUBLIC_ACCESS* REQUIRE_TOKEN_ACCESS OPEN_PAGE");
        let asked = finding.get_array("actions").expect("actions")[0].as_document().expect("an action");
        assert_eq!(
            asked.get_document("params").map(|params| text_at(params, "check")).ok().as_deref(),
            Some("SIGNATURE")
        );
        let reads = "async function main(g) { return g.sys.db.getAll({}); }";
        let (_, kind, actions) = told(&account(reads, doc! {}));
        assert_eq!(kind, "CUSTOM_API_PUBLIC MEDIUM");
        assert_eq!(actions, "SET_PUBLIC_ACCESS REQUIRE_TOKEN_ACCESS* OPEN_PAGE");
    }

    /// The check of a hook before the API counts : it runs first.
    #[test]
    fn a_hook_before_the_api_can_check_the_caller() {
        let mut with_hook = account("async function main(g) { return g.sys.db.getAll({}); }", says("SIGNATURE"));
        assert_eq!(told(&with_hook).1, "PUBLIC_CHECK_MISSING HIGH");
        let mut hook = with_hook.get_array("codeUnits").expect("units")[0].as_document().cloned().expect("a unit");
        hook.extend(doc! { "kind": "CUSTOM_API_HOOK", "role": "PRE_HOOK", "name": "Stripe : check", "public": false, "code": CHECKED.replace("return g.sys.db.updateById({ instance: 'sql', database: 'shop', collection: 'orders', id: g.req.body.id, updateData: { paid: true } });", "") });
        with_hook.get_array_mut("codeUnits").expect("units").push(Bson::Document(hook));
        assert_eq!(told(&with_hook).1, "CUSTOM_API_PUBLIC INFO");
    }

    /// The button writes what the settings of the API need, and nothing else of them.
    #[test]
    fn who_calls_is_written_into_the_settings() {
        let code = "import * as T from 'types';\n\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'Stripe', // kept\n    path: '/stripe',\n};\nmodule.exports = customApi;";
        let written = |kind: &str, params: Document, given: Document| {
            let changes = fix_templates::settings_of_action(kind, &params, Some(&given))?;
            fix_templates::table_settings_code("", Some(code), None, &changes).ok_or_else(|| "no object".to_owned())
        };
        let said = written("SET_PUBLIC_ACCESS", doc! { "check": "SIGNATURE", "reason": "Called by Stripe" }, doc! {})
            .expect("written");
        assert_eq!(
            said,
            code.replace(
                "path: '/stripe',",
                "path: '/stripe',\n    publicAccess: { check: 'SIGNATURE', reason: 'Called by Stripe' },"
            )
        );
        assert_eq!(
            written("SET_PUBLIC_ACCESS", doc! { "check": "SIGNATURE" }, doc! {}).unwrap_err(),
            "Please say who calls the API, and why it sends no token."
        );
        assert_eq!(
            written("SET_PUBLIC_ACCESS", doc! { "check": "x", "reason": "y" }, doc! {}).unwrap_err(),
            "Please choose how the API knows who calls it."
        );
        // Keys which stand in a table : which one has to be said.
        let stored =
            doc! { "check": "STORED_KEY", "reason": "Called by programs", "table": "users", "column": "apiTokenHash" };
        assert!(written("SET_PUBLIC_ACCESS", stored, doc! {}).expect("written").contains(
            "publicAccess: { check: 'STORED_KEY', reason: 'Called by programs', table: 'users', column: 'apiTokenHash' },"
        ));
        assert_eq!(
            written("SET_PUBLIC_ACCESS", doc! { "check": "STORED_KEY", "reason": "y", "table": "users" }, doc! {})
                .unwrap_err(),
            "Please say in which table the keys of its callers stand, and in which column."
        );
        // The repository says the same change, once it is said who calls the API.
        let snapshot = Snapshot::of(&account(CHECKED, doc! {}));
        let action = |reason: &str| doc! { "kind": "SET_PUBLIC_ACCESS", "params": { "customApiId": "a1", "check": "SIGNATURE", "reason": reason } };
        let mut findings = [doc! { "target": {}, "actions": [action("Called by Stripe"), action("")] }];
        fixes::attach(&snapshot, &mut findings);
        let of_action = |at: usize| {
            findings[0].get_array("actions").expect("actions")[at]
                .as_document()
                .and_then(|action| action.get_document("repository").ok())
                .cloned()
                .expect("a repository")
        };
        let change = of_action(0).get_array("changes").expect("a change")[0].as_document().cloned().expect("a change");
        assert_eq!(
            (text_at(&change, "change"), text_at(&change, "file")),
            ("EDIT".to_owned(), "src/custom_apis/Stripe/Stripe.config.ts".to_owned())
        );
        assert!(text_at(&of_action(1), "note").starts_with("Please say who calls the API"), "{}", of_action(1));
    }

    /// The code the report shows for the callers with a key of their own finds the row, and refuses without one.
    #[test]
    fn the_code_for_a_key_of_each_caller_holds() {
        use crate::security::code::library::Library;
        use crate::security::code::scanner::{Context, Follow, Role, Table, Unit};
        let context = Context {
            tables: vec![Table {
                table: "users".to_owned(),
                credentials: vec!["mail_link".to_owned()],
                primary_key: None,
            }],
            ..Context::default()
        };
        let library = Library::of(Vec::new());
        for family in Family::ALL {
            let code = fix_templates::stored_key_code(family, ["sql", "shop", "users"], "mail_link");
            let unit = Unit {
                name: "x",
                code: &code,
                family,
                role: Role::CustomApi,
                public: true,
                tests_only: false,
                checked: false,
            };
            let scanned = Follow::new(&library, &context).scan(&unit);
            let key = holding_key(&scanned.caller_check)
                .unwrap_or_else(|| panic!("{family:?} : {:?}\n{code}", scanned.caller_check));
            assert_eq!((key.column.as_str(), key.table.as_deref()), ("mail_link", Some("users")), "{family:?}");
            assert!(scanned.issues.is_empty(), "{family:?} : {:?}", scanned.issues);
        }
    }

    /// The code the report shows holds what it is shown for.
    #[test]
    fn the_code_the_report_shows_checks_the_caller() {
        use crate::security::code::library::Library;
        use crate::security::code::scanner::{Context, Follow, Role, Unit};
        for family in Family::ALL {
            for is_signature in [true, false] {
                let code = fix_templates::caller_check_code(family, is_signature);
                let (library, context) = (Library::of(Vec::new()), Context::default());
                let unit = Unit {
                    name: "x",
                    code: &code,
                    family,
                    role: Role::CustomApi,
                    public: true,
                    tests_only: false,
                    checked: false,
                };
                let scanned = Follow::new(&library, &context).scan(&unit);
                let checked = scanned.caller_check.checked.clone().unwrap_or_else(|| panic!("{family:?} : {code}"));
                assert!(
                    scanned.caller_check.holds() && checked.is_signature == is_signature,
                    "{family:?} {is_signature} : {code}"
                );
                assert!(scanned.issues.is_empty(), "{family:?} : {:?}", scanned.issues);
            }
        }
    }
}
