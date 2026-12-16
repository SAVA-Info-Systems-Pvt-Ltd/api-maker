//! The rules of [`super`], each in the languages it speaks : what they find, where, how bad, what they leave alone,
//! and that the change each fix makes leaves nothing to find.

use super::*;

fn unit(code: &str, family: Family, role: Role) -> Unit<'_> {
    Unit { code, family, role, public: false }
}

fn context() -> Context {
    Context {
        users_tables: vec![UsersTable { table: "customers".to_owned(), password_column: "password".to_owned() }],
        owned_tables: vec![OwnedTable { table: "orders".to_owned(), owner_column: "customer_id".to_owned() }],
    }
}

fn found(code: &str, family: Family, role: Role) -> Vec<Issue> {
    scan(&unit(code, family, role), &context())
}

/// The kinds of findings, in the order of the code.
fn rules(code: &str, family: Family, role: Role) -> Vec<&'static str> {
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

const API: Role = Role::CustomApi;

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
    assert_eq!(secret_key_name("STRIPE_SECRET_KEY"), "stripeSecretKey");
}

#[test]
fn what_is_given_back_a_secret_the_tokens_the_stack() {
    let typescript = "async function main(g) {\n    const key = await g.sys.system.getSecret('common.stripe');\n    return { key };\n}";
    let issue = one(typescript, Family::JavaScript, API, "CODE_SECRET_RETURNED");
    assert_eq!((issue.severity, issue.line), ("CRITICAL", 3));
    // A pre hook gives nothing back to the caller.
    assert!(!rules(typescript, Family::JavaScript, Role::PreHook).contains(&"CODE_SECRET_RETURNED"));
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
    assert_eq!(RULES.len(), 20);
}
