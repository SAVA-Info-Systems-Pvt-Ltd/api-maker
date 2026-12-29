//! [`super::caller_check`] : the check of a public API is read in the order the code runs in, and told apart from one which
//! comes too late, which tells the secret by its time, or whose answer nobody asks for.

use am_sandbox::Family;

use super::super::library::{ClassCode, Library};
use super::*;

fn check_with(code: &str, family: Family, classes: &[(&str, &str)]) -> CallerCheck {
    let classes =
        classes.iter().map(|(name, code)| ClassCode { name, path: (*name).to_owned(), family, code }).collect();
    let library = Library::of(classes);
    let context = Context { has_persons: true, ..Context::default() };
    let unit =
        Unit { name: "Webhook", code, family, role: Role::CustomApi, public: true, tests_only: false, checked: false };
    Follow::new(&library, &context).scan(&unit).caller_check
}

fn check(code: &str, family: Family) -> CallerCheck {
    check_with(code, family, &[])
}

/// `line 4, signature`, with what is wrong with it.
fn said(check: &CallerCheck) -> String {
    let Some(checked) = &check.checked else { return "none".to_owned() };
    let mut words = vec![format!("line {}", checked.line)];
    words.push(if checked.is_signature { "signature" } else { "key" }.to_owned());
    if !checked.constant_time {
        words.push("letter by letter".to_owned());
    }
    if let Some(line) = check.database_first {
        words.push(format!("after the database (line {line})"));
    }
    words.join(", ")
}

/// A webhook which works the signature out itself and compares it.
#[test]
fn a_signature_is_checked_before_the_database_in_every_language() {
    let webhooks = [(
        Family::JavaScript,
        "import * as crypto from 'crypto';\nasync function main(g) {\n  const secret = await g.sys.system.getSecret('shop.webhook');\n  const expected = crypto.createHmac('sha256', secret).update(Buffer.from(g.req.rawBody, 'base64')).digest();\n  const given = Buffer.from(g.req.headers['x-signature'] || '', 'hex');\n  if (given.length !== expected.length || !crypto.timingSafeEqual(given, expected)) throw new Error('Wrong signature.');\n  return g.sys.db.getAll({ instance: 'i', database: 'd', collection: 'orders' });\n}\nmodule.exports = main;",
        "line 6, signature",
    )];
    for (family, code, expected) in webhooks {
        let found = check(code, family);
        assert_eq!((said(&found).as_str(), found.holds()), (expected, true), "{family:?}");
    }
}

/// The call of API Maker which does it all.
#[test]
fn the_check_of_api_maker_is_one_call() {
    let code = "async function main(g) {\n  if (!(await g.sys.system.verifySignature({ secret: await g.sys.system.getSecret('s'), payload: g.req.rawBody, payloadEncoding: 'base64', signature: g.req.headers['x-sig'] }))) throw new Error('No');\n  return g.sys.db.getAll({});\n}";
    let found = check(code, Family::JavaScript);
    assert!(found.holds() && said(&found).ends_with("signature"), "{}", said(&found));
}

/// What is no check : a comparison which comes too late, one which tells the secret by its time, one nobody asks for the
/// answer of, one with nothing of the request, one with nothing which is secret.
#[test]
fn a_check_which_does_not_hold_says_why() {
    let api = |statements: &str| {
        format!(
            "import * as crypto from 'crypto';\nasync function main(g) {{\n  const key = await g.sys.system.getSecret('partner.key');\n  const given = String(g.req.headers['x-key'] || '');\n  {statements}\n}}\nmodule.exports = main;"
        )
    };
    for (statements, expected, holds) in [
        (
            "if (given !== key) throw new Error('No');\n  return g.sys.db.getAll({});",
            "line 5, key, letter by letter",
            false,
        ),
        (
            "if (!crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key))) throw new Error('No');\n  return g.sys.db.getAll({});",
            "line 5, key",
            true,
        ),
        (
            "const rows = await g.sys.db.getAll({});\n  if (!crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key))) throw new Error('No');\n  return rows;",
            "line 6, key, after the database (line 5)",
            false,
        ),
        (
            "await g.sys.system.executeQuery({ query: 'select 1' });\n  if (!(await g.sys.system.verifySignature({ secret: key, signature: given }))) throw new Error('No');",
            "line 6, key, after the database (line 5)",
            false,
        ),
        ("crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key));\n  return g.sys.db.getAll({});", "none", false),
        (
            "const same = crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key));\n  return g.sys.db.getAll({});",
            "none",
            false,
        ),
        (
            "const same = crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key));\n  if (!same) return;\n  return g.sys.db.getAll({});",
            "line 5, key",
            true,
        ),
        (
            "if (given.length !== key.length || !crypto.timingSafeEqual(Buffer.from(given), Buffer.from(key))) throw new Error('No');",
            "line 5, key",
            true,
        ),
        ("if (given.length !== key.length) throw new Error('No');\n  return g.sys.db.getAll({});", "none", false),
        ("if (!key || !given) throw new Error('No');\n  return g.sys.db.getAll({});", "none", false),
        ("if (given === 'x') return g.sys.db.getAll({});", "none", false),
        ("if (key === 'x') return g.sys.db.getAll({});", "none", false),
        ("return g.sys.db.getAll({});", "none", false),
    ] {
        let found = check(&api(statements), Family::JavaScript);
        assert_eq!((said(&found).as_str(), found.holds()), (expected, holds), "{statements}");
    }
    // Packages which throw for a wrong signature.
    for call in [
        "const event = stripe.webhooks.constructEvent(Buffer.from(g.req.rawBody, 'base64'), g.req.headers['stripe-signature'], key);",
        "const event = new Webhook(key).verify(g.req.rawBody, g.req.headers);",
        "if (!Razorpay.validateWebhookSignature(JSON.stringify(g.req.body), g.req.headers['x-razorpay-signature'], key)) throw new Error('No');",
    ] {
        let found = check(&api(&format!("{call}\n  return g.sys.db.getAll({{}});")), Family::JavaScript);
        assert_eq!((said(&found).as_str(), found.holds()), ("line 5, signature", true), "{call}");
    }
}

/// The order is the one the code runs in, whatever stands first in the file : functions of the code, and methods of
/// utility classes.
#[test]
fn the_check_is_found_where_it_runs() {
    let helper = "async function allowed(g) {\n  const key = await g.sys.system.getSecret('k');\n  return crypto.timingSafeEqual(Buffer.from(String(g.req.headers['x-key'])), Buffer.from(key));\n}\n";
    let rows = "async function rows(g) {\n  return g.sys.db.getAll({});\n}\n";
    let api = |body: &str| format!("{rows}{helper}async function main(g) {{\n  {body}\n}}\nmodule.exports = main;");
    let first = check(&api("if (!(await allowed(g))) throw new Error('No');\n  return rows(g);"), Family::JavaScript);
    assert_eq!((said(&first).as_str(), first.holds()), ("line 9, key", true));
    let late = check(
        &api("const all = await rows(g);\n  if (!(await allowed(g))) throw new Error('No');\n  return all;"),
        Family::JavaScript,
    );
    assert_eq!((said(&late).as_str(), late.holds()), ("line 10, key, after the database (line 9)", false));

    let class = "import * as crypto from 'crypto';\nexport default class Webhooks {\n  static async check(g) {\n    const secret = await g.sys.system.getSecret('shop.webhook');\n    const expected = crypto.createHmac('sha256', secret).update(g.req.rawBody).digest('hex');\n    if (!crypto.timingSafeEqual(Buffer.from(expected), Buffer.from(String(g.req.headers['x-signature'])))) throw new Error('No');\n  }\n  static async rows(g) { return g.sys.db.getAll({}); }\n}";
    let api = |body: &str| {
        format!(
            "import Webhooks from 'classes/Webhooks';\nasync function main(g) {{\n  {body}\n}}\nmodule.exports = main;"
        )
    };
    let first = check_with(
        &api("await Webhooks.check(g);\n  return Webhooks.rows(g);"),
        Family::JavaScript,
        &[("Webhooks", class)],
    );
    assert_eq!((said(&first).as_str(), first.holds()), ("line 3, signature", true));
    let late = check_with(
        &api("const all = await Webhooks.rows(g);\n  await Webhooks.check(g);\n  return all;"),
        Family::JavaScript,
        &[("Webhooks", class)],
    );
    assert_eq!((said(&late).as_str(), late.holds()), ("line 4, signature, after the database (line 3)", false));
}

/// Callers with a key of their own : the row is found by the key, and nobody goes on without one, whichever way the code says
/// it (`if (!user) throw`, `users.length < 1`). A code which goes on without a row,
/// or refuses the ones who have one, is told apart. `None` : a missing key finds a row which has none, so it proves nothing.
#[test]
fn whoever_has_no_row_is_refused() {
    let codes = [
        (
            Family::JavaScript,
            "not",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const [user] = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (!user) throw new Error('Wrong key.'); }",
            Some(true),
        ),
        (
            Family::JavaScript,
            "length < 1",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const users = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (users.length < 1) throw new Error('Wrong key.'); }",
            Some(true),
        ),
        (
            Family::JavaScript,
            "length > 0 else",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const users = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (users.length > 0) { return go(g, users[0]); } else { throw new Error('Wrong key.'); } }",
            Some(true),
        ),
        (
            Family::JavaScript,
            "inside",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const users = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (users.length >= 1) { return go(g, users[0]); } return null; }",
            Some(true),
        ),
        (
            Family::JavaScript,
            "nobody refuses",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const users = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (users.length > 0) console.log('hello'); return g.sys.db.getAll({ instance: 'sql', database: 'shop', collection: 'orders' }); }",
            Some(false),
        ),
        (
            Family::JavaScript,
            "the wrong way round",
            "async function main(g) { const key = hash(g.req.headers['x-api-key']); const users = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { mail_link: key } }); if (users.length > 0) throw new Error('Taken.'); return g.sys.db.getAll({ instance: 'sql', database: 'shop', collection: 'orders' }); }",
            Some(false),
        ),
    ];
    let context = Context {
        tables: vec![Table { table: "users".to_owned(), credentials: vec!["mail_link".to_owned()], primary_key: None }],
        ..Context::default()
    };
    let library = Library::of(Vec::new());
    for (family, name, code, refuses) in codes {
        let unit = Unit { name, code, family, role: Role::CustomApi, public: true, tests_only: false, checked: false };
        let key = Follow::new(&library, &context).scan(&unit).caller_check.stored_key;
        assert_eq!(key.as_ref().map(|key| key.refuses), refuses, "{family:?}, {name}");
        assert!(
            key.is_none_or(|key| key.column == "mail_link" && key.table.as_deref() == Some("users")),
            "{family:?}, {name}"
        );
    }
}
