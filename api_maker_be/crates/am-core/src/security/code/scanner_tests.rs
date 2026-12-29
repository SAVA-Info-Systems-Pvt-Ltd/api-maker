//! The rules of [`super`], each in the languages it speaks : what they find, where, how bad, what they leave alone,
//! and that the change each fix makes leaves nothing to find.

use super::*;

fn unit(code: &str, family: Family, role: Role) -> Unit<'_> {
    Unit { name: "", code, family, role, public: false, tests_only: false, checked: false }
}

fn context() -> Context {
    Context {
        tables: Vec::new(),
        users_tables: vec![UsersTable { table: "customers".to_owned(), password_column: "password".to_owned() }],
        owned_tables: vec![OwnedTable { table: "orders".to_owned(), owner_column: "customer_id".to_owned() }],
        names: ["cloud_environment_secrets", "session_token", "Support", "payments", "stripeKey"]
            .map(str::to_owned)
            .into(),
        has_persons: true,
    }
}

pub(super) fn found(code: &str, family: Family, role: Role) -> Vec<Issue> {
    scan(&unit(code, family, role), &context())
}

/// The kinds of findings, in the order of the code.
pub(super) fn rules(code: &str, family: Family, role: Role) -> Vec<&'static str> {
    found(code, family, role).into_iter().map(|issue| issue.rule).collect()
}

/// The issue of one rule, which the code must have.
fn one(code: &str, family: Family, role: Role, rule: &str) -> Issue {
    let issues = found(code, family, role);
    issues
        .iter()
        .find(|issue| issue.rule == rule)
        .cloned()
        .unwrap_or_else(|| panic!("{rule} in {family:?} : {issues:#?}\n{code}"))
}

/// The code with the change of a fix made.
fn fixed(code: &str, fix: &Fix) -> String {
    format!("{}{}{}", &code[..fix.start], fix.replacement, &code[fix.end..])
}

pub(super) const API: Role = Role::CustomApi;

#[test]
fn secrets_written_in_the_code_are_found_in_every_language_and_masked() {
    let cases = [(
        "const stripe = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';",
        Family::JavaScript,
        "CRITICAL",
        "sk_live_51HABCDEFGHIJKLMNOPQRSTUV",
    )];
    for (code, family, severity, secret) in cases {
        let issue = one(code, family, API, "CODE_HARDCODED_SECRET");
        assert_eq!(issue.severity, severity, "{family:?}");
        assert_eq!((issue.line, issue.column > 0), (1, true), "{family:?}");
        assert!(!issue.snippet.contains(secret), "the snippet masks the secret : {}", issue.snippet);
        assert!(issue.evidence.iter().any(|(label, value)| label == "Value" && !value.contains(secret)), "{family:?}");
        assert!(issue.suggested.as_deref().is_some_and(|code| code.contains("common.")), "{family:?}");
        assert!(
            issue.remediation.contains("getSecret")
                || issue.remediation.contains("get_secret")
                || issue.remediation.contains("GetSecret"),
            "{family:?}"
        );
    }
    // What holds no secret : the name of a column, a header, a placeholder, a path of a secret, a variable.
    {
        let (code, family) =
            ("const settings = { passwordColumn: 'password', tokenHeader: 'x-am-authorization' };", Family::JavaScript);
        assert!(!rules(code, family, API).contains(&"CODE_HARDCODED_SECRET"), "{family:?} : {code}");
    }
    assert_eq!(mask("sk_live_51HABCDEFGHIJKLMNOPQRSTUV"), "sk_l…UV");
    assert_eq!(mask("short1"), "••••••");
}

#[test]
fn a_name_is_no_secret() {
    let is_found = |code: &str, family: Family| rules(code, family, API).contains(&"CODE_HARDCODED_SECRET");
    let typescript = |code: &str| is_found(code, Family::JavaScript);
    for code in [
        // The name of a table, of a column, of a group, of a secret and of a key in one.
        "const TABLES = { cloudEnvironmentSecrets: 'cloud_environment_secrets' };",
        "const TABLES = { environmentSecret: 'cloud_environment_secrets' };",
        "const columns = { token: 'session_token' };",
        "const accessKey = 'Support';",
        "const secret = 'payments';",
        "const API_KEY = 'stripeKey';",
        // The name of an algorithm, of a kind, of a way.
        "await client.query({ password_encryption: 'scram-sha-256' });",
        "const options = { tokenType: 'urn:ietf:params:oauth', secretsFolder: 'cloud-secrets' };",
        "fetch(url, { credentials: 'same-origin' });",
        "const environmentSecrets = 'the_place_of_secrets';",
        "const token = 'refresh_token';",
        // What `getSecret` is asked with, also when it is in no list of names.
        "const PAYMENT_SECRET = 'payment_provider';\nconst secret = await g.sys.system.getSecret(PAYMENT_SECRET);",
        // A regular expression which takes private keys out of a text, and a header alone.
        "const clean = text.replace(/-----BEGIN [A-Z ]*PRIVATE KEY-----[\\s\\S]*?-----END [A-Z ]*PRIVATE KEY-----/g, '');",
        "if (text.includes('-----BEGIN PRIVATE KEY-----')) throw new Error('no');",
        "const secretPattern = /sk_live_[a-z0-9]{24}/;",
    ] {
        assert!(!typescript(code), "{code}");
    }
    for (code, family) in [] {
        assert!(!is_found(code, family), "{family:?} : {code}");
    }
    // Still secrets : a password which is a word, the end of a name before the name of an environment, a random text
    // under a name which says it anywhere, a key in lines of its own.
    for code in [
        "const db = { password: 'Wint3r!' };",
        "const db = { password: 'my_password' };",
        "const DB_PASSWORD_PROD = 'winter';",
        "const API_KEY_2 = 'the-real-one';",
        "const STRIPE_SECRET_KEY = 'the-real-one';",
        "const apiToken = 'the-real-one';",
        "const tokenOfTheBank = '7f3a9c1b2d4e5f60718293a4';",
        "const aws = 'AKIAIOSFODNN7EXAMPLE';",
        "const url = 'postgres://app:Wint3r!@db.example.com/shop';",
        "const key = '-----BEGIN PRIVATE KEY-----\\nMIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp\\n-----END PRIVATE KEY-----';",
        "const key = '-----BEGIN PRIVATE KEY-----\\n' +\n    'MIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp\\n';",
        "const key = ['-----BEGIN PRIVATE KEY-----',\n    'MIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp'].join('\\n');",
        "const key = `-----BEGIN PRIVATE KEY-----\nMIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp\n`;",
    ] {
        assert!(typescript(code), "{code}");
    }
}

#[test]
fn a_secret_of_code_only_test_cases_run_is_told_quietly() {
    let code = "const person = { password: 'Wint3r!' };";
    let of_tests = Unit { tests_only: true, ..unit(code, Family::JavaScript, Role::Internal) };
    let issues = scan(&of_tests, &context());
    assert_eq!(
        issues.iter().map(|issue| (issue.rule, issue.severity)).collect::<Vec<_>>(),
        [("CODE_HARDCODED_SECRET", "INFO")]
    );
    assert!(issues[0].evidence.iter().any(|(label, value)| label == "Runs" && value.contains("test cases only")));
    assert_eq!(one(code, Family::JavaScript, Role::Internal, "CODE_HARDCODED_SECRET").severity, "HIGH");
}

#[test]
fn no_line_of_the_report_shows_a_secret() {
    // Also one which is written with escapes, in lines of its own, or on the line of another finding.
    for (code, family, secret) in [
        ("const db = { password: 'Win\\'t3r!' };", Family::JavaScript, "t3r!"),
        ("const db = { password: \"Win\\\"t3r!\" };", Family::JavaScript, "t3r!"),
        (
            "const client = new Client({ password: 'Wint3r!', rejectUnauthorized: false });",
            Family::JavaScript,
            "Wint3r!",
        ),
        ("console.log('Wint3r!', password = 'Wint3r!s', token);", Family::JavaScript, "Wint3r!s"),
        (
            "const key = ['-----BEGIN PRIVATE KEY-----', 'MIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp', 'q3Zz=='].join('\\n');",
            Family::JavaScript,
            "MIIEpAIBAAKCAQEAz4c9",
        ),
        (
            "const key = '-----BEGIN PRIVATE KEY-----\\nMIIEpAIBAAKCAQEAz4c9Jm5r0T9vQb1sYk2nX7dWwE3uLh8fGqKp\\n';",
            Family::JavaScript,
            "MIIEpAIBAAKCAQEAz4c9",
        ),
    ] {
        let issues = found(code, family, API);
        assert!(!issues.is_empty(), "{family:?} : {code}");
        for issue in issues {
            assert!(!issue.snippet.contains(secret), "{family:?} : {}", issue.snippet);
            assert!(
                !format!("{:?} {:?} {}", issue.evidence, issue.suggested, issue.description).contains(secret),
                "{issue:#?}"
            );
        }
    }
    // Two secrets on one line, and the names on it stay readable.
    let issue = one(
        "const db = { user: 'app', password: 'Wint3r!', apiKey: 'the-real-one' };",
        Family::JavaScript,
        API,
        "CODE_HARDCODED_SECRET",
    );
    assert_eq!(issue.snippet, "const db = { user: 'app', password: '•••••••', apiKey: 'th…ne' };");
    // A finding is known again by its line as it is written : a mask which looks different makes no new one.
    let other = one(
        "const db = { user: 'app', password: 'Wint3r?', apiKey: 'the-real-one' };",
        Family::JavaScript,
        API,
        "CODE_HARDCODED_SECRET",
    );
    assert_ne!(issue.fingerprint, other.fingerprint);
}

#[test]
fn the_name_suggested_for_a_secret_keeps_its_words() {
    for (name, key) in [
        ("STRIPE_SECRET_KEY", "stripeSecretKey"),
        ("apiToken", "apiToken"),
        ("ApiToken", "apiToken"),
        ("APIToken", "apiToken"),
        ("api-token", "apiToken"),
        ("db_password", "dbPassword"),
        ("$dbPassword", "dbPassword"),
        ("password", "password"),
        ("smtp.password", "smtpPassword"),
        ("AWS_KEY_2", "awsKey2"),
        ("2nd_key", "secretKey"),
        ("", "secretKey"),
    ] {
        assert_eq!(secret_key_name(name), key, "{name}");
    }
    for (code, family, name) in [
        (
            "const STRIPE_SECRET_KEY = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';",
            Family::JavaScript,
            "common.stripeSecretKey",
        ),
        ("const apiToken = 'the-real-one';", Family::JavaScript, "common.apiToken"),
    ] {
        let issue = one(code, family, API, "CODE_HARDCODED_SECRET");
        assert!(issue.suggested.as_deref().is_some_and(|code| code.contains(name)), "{family:?} : {issue:#?}");
    }
}

#[test]
fn what_is_given_back_a_secret_the_tokens_the_stack() {
    let typescript = "async function main(g) {\n    const key = await g.sys.system.getSecret('common.stripe');\n    return { key };\n}";
    let issue = one(typescript, Family::JavaScript, API, "CODE_SECRET_RETURNED");
    assert_eq!((issue.severity, issue.line), ("CRITICAL", 3));
    // A pre hook gives nothing back to the caller.
    assert!(!rules(typescript, Family::JavaScript, Role::PreHook).contains(&"CODE_SECRET_RETURNED"));
    // The secret, a part of it, a text of it, also through other names.
    for code in [
        "const secret = await g.sys.system.getSecret('payments');\nreturn secret;",
        "const secret = await g.sys.system.getSecret('payments');\nreturn { key: secret.key };",
        "const secret = await g.sys.system.getSecret('payments');\nreturn JSON.stringify(secret);",
        "const { key } = await g.sys.system.getSecret('payments');\nreturn { key };",
        "const secret = await g.sys.system.getSecret('payments');\nconst token = secret.token;\nreturn { token };",
        "const secret = await g.sys.system.getSecret('payments');\nconst headers = { Authorization: `Bearer ${secret.key}` };\nreturn { url, headers };",
        "g.res.output = await g.sys.system.getSecret('payments');",
    ] {
        assert!(rules(code, Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
    // A client which was built with it, and what it answers.
    for code in [
        "const client = new Payments(await g.sys.system.getSecret('payments'));\nreturn client.orders.create({ amount });",
        "const secret = await g.sys.system.getSecret('payments');\nconst client = new Payments(secret);\nreturn client.orders.create({ amount });",
        "const secret = await g.sys.system.getSecret('payments');\nconst client = new Payments({ key: secret.key });\nconst order = await client.orders.create({ amount });\nreturn order;",
        "const secret = await g.sys.system.getSecret('payments');\nreturn { ok: verify(g.req.body, secret.key) };",
        "const secret = await g.sys.system.getSecret('payments');\nreturn { ok: secret.key === g.req.body.key };",
        "const secret = await g.sys.system.getSecret('payments');\nif (!secret) return { message: 'no secret' };\nreturn { done: true };",
        "const secret = await g.sys.system.getSecret('payments');\nconst answer = await fetch(url, { headers: { Authorization: `Bearer ${secret.key}` } });\nreturn await answer.json();",
    ] {
        assert!(!rules(code, Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
    for (code, family) in [] {
        assert!(!rules(code, family, API).contains(&"CODE_SECRET_RETURNED"), "{family:?} : {code}");
    }
    for (code, family) in [] {
        assert!(rules(code, family, API).contains(&"CODE_SECRET_RETURNED"), "{family:?} : {code}");
    }
    assert_eq!(one("return g.req.headers;", Family::JavaScript, API, "CODE_TOKEN_ECHOED").severity, "LOW");
    assert!(!rules("return g.req.auth.authAMDB._id;", Family::JavaScript, API).contains(&"CODE_TOKEN_ECHOED"));
    let stack = "try { await work(); } catch (e) { return { error: e.stack }; }";
    assert_eq!(one(stack, Family::JavaScript, API, "CODE_ERROR_DETAILS_RETURNED").severity, "LOW");
}

#[test]
fn tokens_and_secrets_written_to_the_logs() {
    for (code, family) in [
        ("console.log(g.req.headers);", Family::JavaScript),
        ("g.logger.log('key', await g.sys.system.getSecret('common.stripe'));", Family::JavaScript),
    ] {
        assert_eq!(one(code, family, Role::Internal, "CODE_SENSITIVE_LOGGED").severity, "MEDIUM", "{family:?}");
    }
    assert!(!rules("console.log('saved', g.req.body.id);", Family::JavaScript, API).contains(&"CODE_SENSITIVE_LOGGED"));
}

#[test]
fn the_users_table_read_with_its_passwords_and_the_fix_of_each_language() {
    let cases = [
        (
            "const rows = await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'customers' });",
            Family::JavaScript,
            "queryParams: { select: '-password' }",
        ),
        (
            "const row = await g.sys.db.getById({ instance: 'mongodb', database: 'shop', collection: 'customers', id: 5 });",
            Family::JavaScript,
            "select: '-password'",
        ),
    ];
    for (code, family, added) in cases {
        let issue = one(code, family, API, "CODE_USERS_TABLE_UNSELECTED");
        assert_eq!(issue.severity, "HIGH", "{family:?}");
        let fix = issue.fix.unwrap_or_else(|| panic!("a fix in {family:?}"));
        let after = fixed(code, &fix);
        assert!(after.contains(added), "{family:?} : {after}");
        assert!(!rules(&after, family, API).contains(&"CODE_USERS_TABLE_UNSELECTED"), "{family:?} : {after}");
    }
    // Through a constant ; elsewhere than an answer : milder ; answering without a token : worse.
    let constant = "const USERS = 'customers';\nconst rows = await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: USERS });";
    assert_eq!(one(constant, Family::JavaScript, API, "CODE_USERS_TABLE_UNSELECTED").line, 2);
    assert_eq!(one(constant, Family::JavaScript, Role::Internal, "CODE_USERS_TABLE_UNSELECTED").severity, "MEDIUM");
    let public = Unit { public: true, ..unit(constant, Family::JavaScript, API) };
    assert!(
        scan(&public, &context())
            .iter()
            .any(|issue| issue.rule == "CODE_USERS_TABLE_UNSELECTED" && issue.severity == "CRITICAL")
    );
    // A select which names the password : found, without a fix (the code chose its columns).
    let selects = "const rows = await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'customers', queryParams: { select: 'email,password' } });";
    assert_eq!(one(selects, Family::JavaScript, API, "CODE_USERS_TABLE_UNSELECTED").fix, None);
    for code in [
        "const rows = await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'customers', queryParams: { select: 'email,name' } });",
        "const rows = await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'products' });",
    ] {
        assert!(!rules(code, Family::JavaScript, API).contains(&"CODE_USERS_TABLE_UNSELECTED"), "{code}");
    }
}

#[test]
fn a_filter_the_caller_writes() {
    for (code, family) in [
        (
            "await g.sys.db.query({ instance: 'm', database: 'shop', collection: 'products', find: g.req.body.find });",
            Family::JavaScript,
        ),
        (
            "await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'products', queryParams: { find: JSON.parse(g.req.query.find) } });",
            Family::JavaScript,
        ),
        (
            "await g.sys.db.query({ instance: 'm', database: 'shop', collection: 'products', queryParams: g.req.query });",
            Family::JavaScript,
        ),
        ("await g.sys.db.query(g.req.body);", Family::JavaScript),
    ] {
        assert_eq!(one(code, family, API, "CODE_CALLER_CONTROLS_FILTER").severity, "HIGH", "{family:?} : {code}");
    }
    let public = Unit { public: true, ..unit("await g.sys.db.query(g.req.body);", Family::JavaScript, API) };
    assert!(
        scan(&public, &context())
            .iter()
            .any(|issue| issue.rule == "CODE_CALLER_CONTROLS_FILTER" && issue.severity == "CRITICAL")
    );
    let narrowed = "await g.sys.db.query({ instance: 'm', database: 'shop', collection: 'products', find: { status: g.req.body.status } });";
    assert!(!rules(narrowed, Family::JavaScript, API).contains(&"CODE_CALLER_CONTROLS_FILTER"));
}

/// The pipeline of an aggregate, or stages of it, as the caller sent them : any table of the database is read and written.
#[test]
fn neither_a_cast_nor_a_copy_hides_the_filter() {
    let js = |find: &str| {
        format!(
            "async function main(g: any) {{ return g.sys.db.query({{ instance: 'i', database: 'd', collection: 'notes', find: {find} }}); }}\nmodule.exports = main;"
        )
    };
    let told = [
        (Family::JavaScript, js("<any>g.req.body.find")),
        (Family::JavaScript, js("<Map<string, any>>g.req.body.find")),
        (Family::JavaScript, js("Object.assign({}, g.req.body.find)")),
        (Family::JavaScript, js("structuredClone(g.req.body.find)")),
        (Family::JavaScript, js("typeof g.req.body.find === 'object' ? g.req.body.find : {}")),
    ];
    for (family, code) in told {
        assert_eq!(rules(&code, family, API), ["CODE_CALLER_CONTROLS_FILTER"], "{code}");
    }
    let fine = [
        (Family::JavaScript, js("Object.assign({}, { open: true })")),
        // One of the two is for whom the code knows.
        (
            Family::JavaScript,
            js("g.req.auth.authAMDB.role === 'admin' ? g.req.body.find : { me: g.req.auth.authAMDB._id }"),
        ),
        (Family::JavaScript, js("{ name: <string>g.req.body.name, me: g.req.auth.authAMDB._id }")),
    ];
    for (family, code) in fine {
        assert!(!rules(&code, family, API).contains(&"CODE_CALLER_CONTROLS_FILTER"), "{code}");
    }
}

#[test]
fn the_caller_writes_the_pipeline() {
    for (code, family) in [
        (
            "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: g.req.body.pipeline });",
            Family::JavaScript,
        ),
        ("return await g.sys.db.aggregate(g.req.body);", Family::JavaScript),
        (
            "const pipeline = g.req.body.pipeline;\nreturn await g.sys.db.gen.aggregateGen({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: pipeline });",
            Family::JavaScript,
        ),
        // The person of a stage of the code does not hold the ones of the caller.
        (
            "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ $match: { owner_id: g.req.auth.authAMDB._id } }, ...g.req.body.stages] });",
            Family::JavaScript,
        ),
        (
            "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ $match: { a: 1 } }, g.req.body.stage] });",
            Family::JavaScript,
        ),
    ] {
        let issue = one(code, family, API, "CODE_CALLER_CONTROLS_FILTER");
        assert_eq!(issue.severity, "CRITICAL", "{family:?} : {code}");
        assert_eq!(issue.title, "The caller writes the pipeline of the database", "{family:?} : {code}");
        assert!(issue.attack.as_ref().is_some_and(|attack| attack.contains("$unionWith")), "{family:?} : {code}");
    }
}

/// The filter of a stage is a filter as any other, and the values the code puts into its own stages are fine.
#[test]
fn the_caller_writes_the_filter_of_a_stage() {
    for code in [
        "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ $match: g.req.body.find }, { $limit: 5 }] });",
        "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ '$match': g.req.body.find }] });",
    ] {
        let issue = one(code, Family::JavaScript, API, "CODE_CALLER_CONTROLS_FILTER");
        assert_eq!(
            (issue.severity, issue.title.as_str()),
            ("HIGH", "The caller writes the filter of the database"),
            "{code}"
        );
    }
    for code in [
        "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ $match: { status: g.req.body.status } }, { $limit: 5 }] });",
        "return await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: [{ $match: { owner_id: g.req.auth.authAMDB._id } }, { $match: g.req.body.find }] });",
        "const pipeline = [{ $group: { _id: '$city' } }];\nreturn await g.sys.db.aggregate({ instance: 'm', database: 'shop', collection: 'products', aggregateQuery: pipeline });",
    ] {
        assert!(!rules(code, Family::JavaScript, API).contains(&"CODE_CALLER_CONTROLS_FILTER"), "{code}");
    }
}

#[test]
fn rows_of_persons_read_without_the_person() {
    let read = "const rows = await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'orders' });";
    let issue = one(read, Family::JavaScript, API, "CODE_OWNED_ROWS_UNSCOPED");
    assert_eq!(issue.severity, "HIGH");
    assert!(issue.description.contains("skipHookRunning"));
    assert!(issue.evidence.iter().any(|(label, value)| label == "Owner column" && value == "customer_id"));
    // The person in the filter, directly or through a name.
    let scoped = "const rows = await g.sys.db.getAll({ instance: 'm', database: 'shop', collection: 'orders', queryParams: { find: { customer_id: g.req.auth.authAMDB._id } } });";
    assert!(!rules(scoped, Family::JavaScript, API).contains(&"CODE_OWNED_ROWS_UNSCOPED"));
    // Hooks and internal code are not the API of a person.
    assert!(!rules(read, Family::JavaScript, Role::Internal).contains(&"CODE_OWNED_ROWS_UNSCOPED"));
    // An id from the request, and nothing knows who calls.
    let by_id =
        "await g.sys.db.removeById({ instance: 'm', database: 'shop', collection: 'tickets', id: g.req.body.id });";
    assert_eq!(one(by_id, Family::JavaScript, API, "CODE_ID_FROM_REQUEST").severity, "HIGH");
    let checked = "const me = g.req.auth.authAMDB._id;\nawait g.sys.db.removeById({ instance: 'm', database: 'shop', collection: 'tickets', id: g.req.body.id, queryParams: { find: { owner: me } } });";
    assert!(!rules(checked, Family::JavaScript, API).contains(&"CODE_ID_FROM_REQUEST"));
}

#[test]
fn the_body_written_as_it_is() {
    let typescript = "await g.sys.db.saveSingleOrMultiple({ instance: 'm', database: 'shop', collection: 'products', saveData: g.req.body });";
    assert_eq!(one(typescript, Family::JavaScript, API, "CODE_MASS_ASSIGNMENT").severity, "MEDIUM");
    let picked = "await g.sys.db.saveSingleOrMultiple({ instance: 'm', database: 'shop', collection: 'products', saveData: { name: g.req.body.name } });";
    assert!(!rules(picked, Family::JavaScript, API).contains(&"CODE_MASS_ASSIGNMENT"));
}

#[test]
fn sql_put_together_from_the_request() {
    {
        let (code, family) = (
            "await g.sys.system.executeQuery({ instance: 'pg', query: `SELECT * FROM users WHERE id = ${g.req.query.id}` });",
            Family::JavaScript,
        );
        assert_eq!(one(code, family, API, "CODE_SQL_INJECTION").severity, "CRITICAL", "{family:?} : {code}");
    }
    {
        let (code, family) =
            ("await g.sys.system.executeQuery({ instance: 'pg', query: 'SELECT 1' });", Family::JavaScript);
        assert!(!rules(code, family, API).contains(&"CODE_SQL_INJECTION"), "{code}");
    }
}

#[test]
fn commands_and_code_run_from_the_request() {
    {
        let (code, family) = ("execSync('convert ' + g.req.body.file);", Family::JavaScript);
        assert_eq!(one(code, family, API, "CODE_COMMAND_EXECUTION").severity, "CRITICAL", "{family:?} : {code}");
    }
    assert_eq!(one("execSync('ls /tmp');", Family::JavaScript, API, "CODE_COMMAND_EXECUTION").severity, "MEDIUM");
    {
        let (code, family) = ("const value = eval(g.req.body.expression);", Family::JavaScript);
        assert_eq!(one(code, family, API, "CODE_DYNAMIC_EVAL").severity, "CRITICAL", "{family:?}");
    }
    assert!(
        !rules("const total = items.reduce((sum, item) => sum + item.price, 0);", Family::JavaScript, API)
            .contains(&"CODE_DYNAMIC_EVAL")
    );
}

#[test]
fn a_function_is_no_eval_and_a_method_of_the_code_no_command() {
    let runs = |code: &str, family: Family| {
        rules(code, family, API)
            .into_iter()
            .filter(|rule| ["CODE_DYNAMIC_EVAL", "CODE_COMMAND_EXECUTION"].contains(rule))
            .collect::<Vec<_>>()
    };
    for code in [
        // A function without a name, in every way it is written.
        "s3.upload({ Body: g.req.body.file }, function (s3Err, data) { done(s3Err, data, g.req.body.id); });",
        "s3.upload(params, async function (error, data) { return g.req.body; });",
        "const handler = function (id = g.req.query.id) { return id; };",
        "const handler = async function* (id = g.req.query.id) { yield id; };",
        "const handler = function\n(id = g.req.query.id) { return id; };",
        // Methods of the code which have the name of a function of the system, and their types.
        "class Ssh {\n    async exec(command: string): Promise<string> {\n        return run(g.req.body.id);\n    }\n}",
        "class Ssh {\n    public static async exec(command = g.req.body.command) {\n        return command;\n    }\n}",
        "interface IShell {\n    exec(command: string): Promise<string>;\n    spawn(name: string): void\n}",
        "type Shell = { exec(command: string): Promise<string>, spawn(name: string): void };",
        "const shell = { exec(command) { return command; }, spawn(name) { return name; } };",
        "function exec(command: string) { return command; }\nexec(g.req.body.command);",
        "const exec = (command: string) => command;\nreturn exec(g.req.body.command);",
        "const exec = async function (command: string) { return command; };\nreturn exec(g.req.body.command);",
        "import { exec } from './shell';\nexec(g.req.body.command);",
        "const { exec } = require('./shell');\nexec(g.req.body.command);",
        "async function main(g, exec) { return exec(g.req.body.command); }",
        "const ssh = new Ssh();\nawait ssh.exec(g.req.body.command);",
        "const found = /a(b)/.exec(g.req.body.text);",
        "const rows = await collection.find(g.req.query.filter).exec();",
    ] {
        assert_eq!(runs(code, Family::JavaScript), Vec::<&str>::new(), "{code}");
    }
    for code in [
        "const total = new Function('a', g.req.body.code);",
        "const total = Function(g.req.body.code);",
        "const total = globalThis.Function(g.req.body.code);",
        "const total = window.eval(g.req.body.code);",
        "const total = eval(g.req.body.code);",
    ] {
        assert_eq!(runs(code, Family::JavaScript), ["CODE_DYNAMIC_EVAL"], "{code}");
    }
    for code in [
        "exec(g.req.body.command);",
        "import { exec } from 'child_process';\nexec(g.req.body.command);",
        "import { exec } from 'node:child_process';\nexec(g.req.body.command);",
        "import { exec as run } from 'child_process';\nrun(g.req.body.command);",
        "import * as shell from 'child_process';\nshell.exec(g.req.body.command);",
        "import shell from 'node:child_process';\nshell.spawnSync(g.req.body.command);",
        "const { exec } = require('child_process');\nexec(g.req.body.command);",
        "const { exec: run } = require('child_process');\nrun(g.req.body.command);",
        "const run = require('child_process').exec;\nrun(g.req.body.command);",
        "const shell = require('child_process');\nshell.execFile(g.req.body.command);",
        "const { spawn } = await import('node:child_process');\nspawn(g.req.body.command);",
        "require('child_process').exec(g.req.body.command);",
        "import { exec } from 'child_process';\nimport { promisify } from 'util';\nconst run = promisify(exec);\nawait run(g.req.body.command);",
        "import * as shell from 'child_process';\nconst exec = util.promisify(shell.exec);\nawait exec(g.req.body.command);",
        "const ready = true\nexec(g.req.body.command)",
        "if (ready) exec(g.req.body.command);",
        "const out = ready ? exec(g.req.body.command) : null;",
    ] {
        assert_eq!(runs(code, Family::JavaScript), ["CODE_COMMAND_EXECUTION"], "{code}");
    }
}

#[test]
fn addresses_and_files_the_caller_names() {
    for (code, family) in [
        ("const answer = await fetch(g.req.query.url);", Family::JavaScript),
        ("await g.sys.system.callExternalApi({ url: g.req.body.url, method: 'GET' });", Family::JavaScript),
    ] {
        assert_eq!(one(code, family, API, "CODE_SSRF").severity, "HIGH", "{family:?}");
    }
    assert!(
        !rules(
            "await g.sys.system.callExternalApi({ url: 'https://api.example.com/rates' });",
            Family::JavaScript,
            API
        )
        .contains(&"CODE_SSRF")
    );
    {
        let (code, family) = ("const text = fs.readFileSync('/data/' + g.req.query.file);", Family::JavaScript);
        assert_eq!(one(code, family, API, "CODE_PATH_TRAVERSAL").severity, "HIGH", "{family:?}");
    }
}

#[test]
fn the_checks_of_tls_turned_off_and_the_fix_which_turns_them_on() {
    let cases = [
        (
            "const agent = new https.Agent({ rejectUnauthorized: false });",
            Family::JavaScript,
            Some("rejectUnauthorized: true"),
        ),
        ("process.env.NODE_TLS_REJECT_UNAUTHORIZED = '0';", Family::JavaScript, None),
    ];
    for (code, family, after) in cases {
        let issue = one(code, family, API, "CODE_TLS_VERIFY_DISABLED");
        assert_eq!(issue.severity, "HIGH", "{family:?}");
        match after {
            Some(after) => {
                let fix = issue.fix.unwrap_or_else(|| panic!("a fix in {family:?}"));
                let changed = fixed(code, &fix);
                assert!(changed.contains(after), "{changed}");
                assert!(!rules(&changed, family, API).contains(&"CODE_TLS_VERIFY_DISABLED"), "{changed}");
            }
            None => assert_eq!(issue.fix, None, "{family:?}"),
        }
    }
}

#[test]
fn weak_hashes_of_passwords_and_guessable_tokens() {
    {
        let (code, family) =
            ("const hashed = crypto.createHash('md5').update(password).digest('hex');", Family::JavaScript);
        assert_eq!(one(code, family, Role::Internal, "CODE_WEAK_PASSWORD_HASH").severity, "MEDIUM", "{family:?}");
    }
    assert!(
        !rules("const etag = crypto.createHash('md5').update(body).digest('hex');", Family::JavaScript, API)
            .contains(&"CODE_WEAK_PASSWORD_HASH")
    );
    {
        let (code, family) = ("const resetToken = Math.random().toString(36).slice(2);", Family::JavaScript);
        assert_eq!(one(code, family, API, "CODE_INSECURE_RANDOM").severity, "MEDIUM", "{family:?} : {code}");
    }
    assert!(!rules("const jitter = Math.random() * 100;", Family::JavaScript, API).contains(&"CODE_INSECURE_RANDOM"));
}

#[test]
fn hooks_which_change_who_the_caller_is_or_let_the_caller_turn_the_scoping_off() {
    let forged = "async function main(g) {\n    g.req.auth.authAMDB = { _id: g.req.headers['x-user'] };\n}";
    let issue = one(forged, Family::JavaScript, Role::PreHook, "CODE_HOOK_FORGES_IDENTITY");
    assert_eq!((issue.severity, issue.line), ("CRITICAL", 2));
    let bypass = "async function main(g) {\n    if (g.req.headers['x-admin'] === 'yes') return;\n    g.req.query.find = { $and: [g.req.query.find || {}, { owner: g.req.auth.authAMDB._id }] };\n}";
    let issue = one(bypass, Family::JavaScript, Role::PreHook, "CODE_HOOK_CALLER_BYPASS");
    assert_eq!((issue.severity, issue.line), ("HIGH", 2));
    // The guard of the internal calls and the choice of the table are no values of the caller.
    let guarded = "async function main(g) {\n    if (!g.req.isApiRequestFromUser) return;\n    if (g.req.params.collection !== 'orders') return;\n    g.req.query.find = { $and: [g.req.query.find || {}, { owner: g.req.auth.authAMDB._id }] };\n}";
    assert!(!rules(guarded, Family::JavaScript, Role::PreHook).contains(&"CODE_HOOK_CALLER_BYPASS"));
}

#[test]
fn every_issue_says_where_it_is_and_keeps_its_fingerprint_when_lines_move() {
    let code = "const a = 1;\nconst stripe = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';";
    let moved = "// a comment\n\nconst a = 1;\nconst stripe = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';";
    let first = one(code, Family::JavaScript, API, "CODE_HARDCODED_SECRET");
    let second = one(moved, Family::JavaScript, API, "CODE_HARDCODED_SECRET");
    assert_eq!((first.line, second.line), (2, 4));
    assert_eq!(first.fingerprint, second.fingerprint);
    assert_eq!(first.column, 16);
    assert!(first.evidence.iter().any(|(label, value)| label == "Language" && value == "JavaScript / TypeScript"));
    // Two issues of one kind on one line are one ; the same line twice gets two fingerprints.
    let twice = "console.log(g.req.headers, g.req.auth);\nconsole.log(g.req.headers, g.req.auth);";
    let issues: Vec<Issue> = found(twice, Family::JavaScript, API)
        .into_iter()
        .filter(|issue| issue.rule == "CODE_SENSITIVE_LOGGED")
        .collect();
    assert_eq!(issues.len(), 2);
    assert_ne!(issues[0].fingerprint, issues[1].fingerprint);
    assert_eq!(RULES.len(), 21);
}

/// A bucket, a region, a host : what stands beside the keys of a secret is no secret, whichever way it is read.
#[test]
fn a_setting_beside_the_keys_of_a_secret_may_be_given_back() {
    let s3 = "const s3 = await g.sys.system.getSecret('s3');\n";
    for code in [
        "return (s3.endpoint ? s3.endpoint + '/' + s3.bucket + '/' : '') + key;",
        "const key = (s3.filePath ? s3.filePath + '/' : '') + fileName;\nreturn { uploaded: true, key };",
        "return { region: s3['region'], bucketName: s3.bucketName };",
        "return `https://${s3.host}/${name}`;",
    ] {
        assert!(!rules(&format!("{s3}{code}"), Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
    for code in [
        "const { bucket, region } = await g.sys.system.getSecret('s3');\nreturn { bucket, region };",
        "return { email: await g.sys.system.getSecret('demo.supportEmail') };",
    ] {
        assert!(!rules(code, Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
    for code in [
        "return { bucket: s3.bucket, key: s3.secretAccessKey };",
        "return { ...s3 };",
        "return s3;",
        "return s3.username;",
        "return s3.passport;",
        "return s3.webhookUrl;",
        "return s3[name];",
    ] {
        assert!(rules(&format!("{s3}{code}"), Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
    for code in [
        "const { bucket, secretAccessKey } = await g.sys.system.getSecret('s3');\nreturn { bucket, secretAccessKey };",
        "const { secretAccessKey: bucket } = await g.sys.system.getSecret('s3');\nreturn { bucket };",
    ] {
        assert!(rules(code, Family::JavaScript, API).contains(&"CODE_SECRET_RETURNED"), "{code}");
    }
}

/// A call which is given types is a call : `getAll<Order[]>(…)`. `a < b` compares.
#[test]
fn a_call_which_is_given_types_is_a_call() {
    for code in [
        "return g.sys.db.getAll<IOrder[]>({ instance: 'i', database: 'd', collection: 'notes', find: g.req.body.find });",
        "return g.sys.db.query<{ id: number; tags: string[] }>({ instance: 'i', database: 'd', collection: 'notes', find: g.req.body.find });",
        "return g.sys.db.query<Map<string, Array<any>>>({ instance: 'i', database: 'd', collection: 'notes', find: g.req.body.find });",
    ] {
        assert!(rules(code, Family::JavaScript, API).contains(&"CODE_CALLER_CONTROLS_FILTER"), "{code}");
    }
    let calls = |code: &str| -> Vec<String> {
        Source::read(code, Family::JavaScript).calls().into_iter().map(|call| call.written).collect()
    };
    assert_eq!(calls("const x = rows.map<string>((row) => row.id);"), ["map"]);
    assert_eq!(calls("const x = load<Row>(id);"), ["load"]);
    for compared in [
        "const y = a < b && c > (d);",
        "x += i < n ? 1 : n > (m) ? 2 : 3;",
        "const x = a < b ? c : d > (e);",
        "const z = a < b;\nconst w = c > (d);",
    ] {
        assert_eq!(calls(compared), Vec::<String>::new(), "{compared}");
    }
    // What the code declares is no call.
    assert_eq!(calls("async function load<T>(id: string): Promise<T> { return get<T>(id); }"), ["get"]);
}

/// A row of a users table without its password may be given back, whichever way the column goes.
#[test]
fn the_password_is_taken_out_of_a_row_of_a_users_table() {
    let code = |rest: &str| {
        format!(
            "const rows = await g.sys.db.query<any>({{ instance: 'i', database: 'd', collection: 'customers', find: {{ email }} }});\nconst user = rows[0];\n{rest}"
        )
    };
    for rest in [
        "const { password: _password, ...safe } = user;\nreturn safe;",
        "const { password, ...safe } = user;\nreturn safe;",
        "return rows.map(({ password, ...row }) => row);",
        "user.password = undefined;\nreturn user;",
        "delete user.password;\nreturn user;",
        "return _.omit(user, ['password']);",
    ] {
        assert!(!rules(&code(rest), Family::JavaScript, API).contains(&"CODE_USERS_TABLE_UNSELECTED"), "{rest}");
    }
    for rest in [
        "return user;",
        "const { email, ...safe } = user;\nreturn safe;",
        "return { password: hash, ...user };",
        "user.password = hash;\nreturn user;",
    ] {
        assert!(rules(&code(rest), Family::JavaScript, API).contains(&"CODE_USERS_TABLE_UNSELECTED"), "{rest}");
    }
}

/// What API Maker gives a new account shows how it is done : its code gives no secret back, opens no file and calls no
/// address the caller names. (The samples of a query take the find of the caller : that is what they show.)
#[test]
fn the_samples_of_a_new_account_are_good_examples() {
    const SHOWN: [&str; 2] = ["CODE_CALLER_CONTROLS_FILTER", "CODE_OWNED_ROWS_UNSCOPED"];
    let samples: serde_json::Value =
        serde_json::from_str(include_str!("../../../assets/sample_data.json")).expect("the samples");
    let steps = ["steps", "databaseSteps"].iter().flat_map(|part| samples[*part].as_array().expect("steps"));
    let mut read = 0;
    for body in steps.map(|step| &step["body"]) {
        for (key, role) in [
            ("functionCode", Role::CustomApi),
            ("customTokenGeneratorFunCode", Role::Internal),
            ("customTokenValidatorFunCode", Role::Internal),
            ("dbMigrationScriptCode", Role::Internal),
        ] {
            let Some(code) = body[key].as_str() else { continue };
            read += 1;
            let mut told = rules(code, Family::JavaScript, role);
            told.retain(|rule| !SHOWN.contains(rule));
            assert_eq!(told, Vec::<&str>::new(), "{}\n{code}", body["functionBasicInfo"].as_str().unwrap_or(key));
        }
    }
    assert!(read > 15, "{read} samples");
}
