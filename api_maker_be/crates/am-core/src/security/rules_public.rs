//! The rules of the custom APIs which ask for no token (`apiAccessType: IS_PUBLIC`). Some have to : a payment provider, a
//! marketplace or an installed program sends no token of API Maker, it signs what it sends or sends a key. Such an API says
//! so in its settings (`publicAccess`), and the report reads in its code that it is true
//! ([`super::super::code::scanner::CallerCheck`]).

use am_sandbox::Family;

use super::super::code::scanner::{CallerCheck, Checked};
use super::*;

/// What the settings of a custom API say of its callers (`publicAccess`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PublicAccess {
    /// `SIGNATURE`, `SHARED_KEY` or `NONE`.
    check: String,
    /// Who calls it, and why it sends no token.
    reason: String,
}

impl PublicAccess {
    pub(super) fn of(given: &Document) -> Option<Self> {
        let said = given.get_document("publicAccess").ok()?;
        Some(Self { check: text_at(said, "check"), reason: text_at(said, "reason").trim().to_owned() })
    }

    fn is_checked(&self) -> bool {
        matches!(self.check.as_str(), "SIGNATURE" | "SHARED_KEY")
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

/// Why a check does not hold, in a sentence : `None` when it does.
fn problem(check: &CallerCheck) -> Option<String> {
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
    }
    doc! {
        "kind": "SET_PUBLIC_ACCESS",
        "label": "Say who calls it",
        "description": "Writes publicAccess into the Basic Info of the custom API : how it knows its callers (a signature, a shared key, or nobody has to be known), and why they send no token. It is kept in git, and the report checks that the code does it.",
        "isRecommended": recommended,
        "params": params,
        "choices": { "checks": ["SIGNATURE", "SHARED_KEY", "NONE"] },
    }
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
pub(super) fn custom_apis(snapshot: &Snapshot, checks: &HashMap<&str, CallerCheck>) -> Vec<Finding<'static>> {
    let none = CallerCheck::default();
    let public = snapshot.custom_apis.iter().filter(|api| api.api_access_type.as_deref() == Some(IS_PUBLIC));
    public
        .map(|api| {
            let check = checks.get(api.id.as_str()).unwrap_or(&none);
            match (&api.public_access, problem(check)) {
                (Some(said), Some(problem)) if said.is_checked() => check_missing(api, said, check, &problem),
                (declared, _) => public_api(api, declared.as_ref(), check),
            }
        })
        .collect()
}

/// `CUSTOM_API_PUBLIC` : an API anybody may call. One which says who calls it, and checks it, is only told.
fn public_api(api: &CustomApi, declared: Option<&PublicAccess>, check: &CallerCheck) -> Finding<'static> {
    let name = &api.name;
    let mut proof = vec![evidence("Path", api.path.clone().unwrap_or_default())];
    if let Some(said) = declared {
        proof.push(evidence("Its settings say", format!("check: '{}' : {}", said.check, said.reason)));
    }
    if let Some(checked) = &check.checked {
        proof.push(evidence("Check in the code", said(checked)));
    }
    let is_verified = declared.is_some_and(PublicAccess::is_checked);
    if let (true, Some(said)) = (is_verified, declared) {
        let how = if said.check == "SIGNATURE" { "a signature" } else { "a shared key" };
        return Finding {
            kind: "CUSTOM_API_PUBLIC",
            category: "PUBLIC_ACCESS",
            severity: "INFO",
            title: format!("Custom API \"{name}\" is public, and knows its callers by {how}"),
            description: format!(
                "The API needs no token : {}. Its code checks {how} before it uses the database, in a time which tells nothing, as its settings say.",
                said.reason.trim_end_matches('.')
            ),
            target: target_of(api),
            evidence: proof,
            remediation: "Nothing to do. Keep the secret in Secret Management, and change it when somebody who knew it leaves.",
            actions: vec![open_page("Open the custom API", PAGE_CUSTOM_APIS)],
            key: vec!["CUSTOM_API_PUBLIC".to_owned(), name.clone()],
            docs: Some(DOCS_CUSTOM_API_SETTINGS),
            attack: None,
            code: None,
            reviews: None,
        };
    }
    let is_open_on_purpose = declared.is_some();
    let holds = check.holds();
    let mut actions = Vec::new();
    if !is_open_on_purpose {
        actions.push(say_who_calls(api, check, holds));
    }
    actions.push(doc! {
        "kind": "REQUIRE_TOKEN_ACCESS",
        "label": "Require a token",
        "description": "Writes apiAccessType TOKEN_ACCESS into the Basic Info of the custom API : every caller needs the token of an API user.",
        "isRecommended": api.uses_sys_db && !holds && !is_open_on_purpose,
        "params": { "customApiId": &api.id, "customApiName": name },
    });
    actions.push(open_page("Open the custom API", PAGE_CUSTOM_APIS));
    Finding {
        kind: "CUSTOM_API_PUBLIC",
        category: "PUBLIC_ACCESS",
        severity: if api.uses_sys_db && !holds { "MEDIUM" } else { "LOW" },
        title: format!("Custom API \"{name}\" is public{}", if api.uses_sys_db { " and reads the database" } else { "" }),
        description: match (holds, api.uses_sys_db) {
            (true, _) => "The API needs no token, and its code checks who calls it. Its settings do not say so : write it down (publicAccess), and the report goes on checking it.".to_owned(),
            (false, true) => "The API needs no token and its code calls g.sys.db. Make sure it only returns what anyone may see, and that its inputs cannot widen the query (a find or an id taken from the request).".to_owned(),
            (false, false) => "The API needs no token. Fine for a login or a health check, worth a look for anything else.".to_owned(),
        },
        target: target_of(api),
        evidence: proof,
        remediation: "Keep public custom APIs few, small and explicit about what they return, and say in their settings who calls them (publicAccess). Everything else should be TOKEN_ACCESS.",
        actions,
        key: vec!["CUSTOM_API_PUBLIC".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: None,
        code: None,
        reviews: None,
    }
}

/// `PUBLIC_CHECK_MISSING` : the settings say that the code knows its callers, and the code does not.
fn check_missing(api: &CustomApi, said_so: &PublicAccess, check: &CallerCheck, problem: &str) -> Finding<'static> {
    let name = &api.name;
    let is_signature = said_so.check == "SIGNATURE";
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
            if is_signature { "a signature" } else { "a shared key" }
        ),
        description: format!(
            "The API needs no token, and its settings say that its code knows who calls it (check: '{}'). {problem}",
            said_so.check
        ),
        target: target_of(api),
        evidence: proof,
        remediation: "Check the caller first, before anything else the code does, with g.sys.system.verifySignature : it compares in a time which tells nothing. Go on only when it answers true.",
        actions: vec![open_page("Open the custom API", PAGE_CUSTOM_APIS)],
        key: vec!["PUBLIC_CHECK_MISSING".to_owned(), name.clone()],
        docs: Some(DOCS_CUSTOM_API_SETTINGS),
        attack: Some(format!(
            "# a call of anybody, with a signature of nobody :\ncurl -X POST \"$BASE/api/custom-api/$ADMIN{path}\" -H \"content-type: application/json\" -H \"x-signature: 00\" -d '{{}}'"
        )),
        code: Some((fix_templates::caller_check_code(family, is_signature), family.language().0)),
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

        // Nobody has to be known : low, or worse when the database is read. Nobody asks again.
        let (_, kind, actions) = told(&account("async function main(g) { return { ok: true }; }", says("NONE")));
        assert_eq!((kind.as_str(), actions.as_str()), ("CUSTOM_API_PUBLIC LOW", "REQUIRE_TOKEN_ACCESS OPEN_PAGE"));
        let (_, kind, _) = told(&account("async function main(g) { return g.sys.db.getAll({}); }", says("NONE")));
        assert_eq!(kind, "CUSTOM_API_PUBLIC MEDIUM");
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
