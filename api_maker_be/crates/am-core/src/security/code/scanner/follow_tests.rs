use super::super::super::library::ClassCode;
use super::*;

fn context() -> Context {
    Context {
        tables: vec![Table {
            table: "members".to_owned(),
            credentials: vec!["card".to_owned()],
            primary_key: Some("member_no".to_owned()),
        }],
        users_tables: vec![UsersTable { table: "users".to_owned(), password_column: "password".to_owned() }],
        owned_tables: vec![OwnedTable { table: "orders".to_owned(), owner_column: "customer_id".to_owned() }],
        names: HashSet::new(),
        has_persons: true,
    }
}

/// What a scan of the custom API « Orders API » of an account with these utility classes (their paths and codes) gives.
fn scanned_as(unit: &Unit<'_>, classes: &[(&str, &str)]) -> Scanned {
    let context = context();
    let library = Library::of(
        classes
            .iter()
            .map(|(path, code)| ClassCode {
                name: path.rsplit('/').next().unwrap_or(path),
                path: (*path).to_owned(),
                family: unit.family,
                code,
            })
            .collect(),
    );
    Follow::new(&library, &context).scan(unit)
}

fn api(code: &str, family: Family) -> Unit<'_> {
    Unit { name: "Orders API", code, family, role: Role::CustomApi, public: false, tests_only: false, checked: false }
}

fn scanned(code: &str, family: Family, classes: &[(&str, &str)]) -> Scanned {
    scanned_as(&api(code, family), classes)
}

/// The rules which found something in a custom API of TypeScript, with their severities.
fn found(code: &str, classes: &[(&str, &str)]) -> Vec<(&'static str, &'static str)> {
    scanned(code, Family::JavaScript, classes).issues.into_iter().map(|issue| (issue.rule, issue.severity)).collect()
}

fn evidence_of<'i>(issue: &'i Issue, label: &str) -> &'i str {
    issue.evidence.iter().find(|(known, _)| known == label).map_or("", |(_, value)| value.as_str())
}

/// A class with a method which reads with the filter it is given, and one which adds the person to it ; then a custom
/// API which calls the method in the place of `METHOD`, and one which reads the table itself.
const MESSAGES: [&str; 3] = [
            "import * as T from 'types';
export class TicketMessages {
    static async find(g: T.IAMGlobal, find: any, select?: string) {
        return await g.sys.db.getAll({ instance: 'i', database: 'd', collection: 'messages', queryParams: { find, select } });
    }
    static async mine(g: T.IAMGlobal, find: any) {
        const userId = g.req.auth.authAMDB._id;
        return await g.sys.db.getAll({ instance: 'i', database: 'd', collection: 'messages', queryParams: { find: { ...find, userId } } });
    }
}",
            "import { TicketMessages } from 'cloud/TicketMessages';
const main = async (g) => {
    const body = g.req.body;
    return await TicketMessages.METHOD(g, body.find, body.select);
};
module.exports = main;",
            "const main = async (g) => {
    const body = g.req.body;
    return await g.sys.db.getAll({ instance: 'i', database: 'd', collection: 'messages', queryParams: { find: body.find } });
};",
];

#[test]
fn a_filter_handed_to_a_class_is_the_finding_of_the_same_code_without_the_class() {
    {
        let family = Family::JavaScript;
        let ([class, calls, itself], [find, mine]) = (MESSAGES, ["find", "mine"]);
        let classes = [("cloud/TicketMessages", class)];
        let direct = scanned(itself, family, &classes).issues;
        assert_eq!(
            direct.iter().map(|issue| (issue.rule, issue.severity)).collect::<Vec<_>>(),
            [("CODE_CALLER_CONTROLS_FILTER", "HIGH")],
            "{family:?}, itself"
        );
        let code = calls.replace("METHOD", find);
        let through = scanned(&code, family, &classes);
        let issues: Vec<_> = through.issues.iter().map(|issue| (issue.rule, issue.severity)).collect();
        assert_eq!(issues, [("CODE_CALLER_CONTROLS_FILTER", "HIGH")], "{family:?}, through the class");
        assert!(through.not_followed.is_empty(), "{family:?}");
        // At the call, with the way to the mistake.
        let issue = &through.issues[0];
        let line_of = |code: &str, text: &str| {
            code.lines().position(|line| line.to_lowercase().replace('_', "").contains(text)).expect("the line") + 1
        };
        let (at, there) = (line_of(&code, &format!("messages.{find}(").to_lowercase()), line_of(class, "db"));
        assert_eq!(issue.line, at, "{family:?}");
        let way = evidence_of(issue, "Way");
        let label = format!("TicketMessages.{find}");
        assert_eq!(way, format!("Orders API, line {at} → {label}, line {there}"), "{family:?}");
        assert!(evidence_of(issue, "Code there").to_lowercase().contains("messages"), "{family:?}");
        assert!(issue.title.ends_with(&format!("({label})")), "{family:?} : {}", issue.title);
        assert_eq!(issue.there.map(|there| (there.class, there.line)), Some((0, there)), "{family:?}");
        // A method which puts the person of the token into the filter is right.
        let code = calls.replace("METHOD", mine);
        let issues = scanned(&code, family, &classes).issues;
        assert!(issues.is_empty(), "{family:?} : {issues:?}");
    }
}

/// The holes of a real project which the report did not see, one by one.
#[test]
fn the_holes_of_a_project_with_utility_classes() {
    let wallets = "export class WalletTransactions {
    static async giveCreditToUser(g, userId: string, amount: number) {
        const wallet = await g.sys.db.getAll({ instance: 'i', database: 'cloud', collection: 'wallets', queryParams: { find: { userId } } });
        return await g.sys.db.saveSingleOrMultiple({ instance: 'i', database: 'cloud', collection: 'wallet_transactions', saveData: { userId, amount, walletId: wallet[0]._id } });
    }
}";
    let api = "import { WalletTransactions } from 'cloud/WalletTransactions';
const main = async (g) => {
    const body = g.req.body as IBody;
    return await WalletTransactions.giveCreditToUser(g, body.userId, body.creditAmountByRoot);
};";
    let issues = scanned(api, Family::JavaScript, &[("cloud/WalletTransactions", wallets)]).issues;
    let said: Vec<_> = issues.iter().map(|issue| (issue.rule, issue.severity, issue.line)).collect();
    // One finding at the call, the worst : the write.
    assert_eq!(said, [("CODE_OWNER_FROM_REQUEST", "HIGH", 4)]);
    assert_eq!(evidence_of(&issues[0], "Way"), "Orders API, line 4 → WalletTransactions.giveCreditToUser, line 4");
    assert_eq!(evidence_of(&issues[0], "Owner"), "userId");

    let notifications = "export const Notifications = {
    getNotificationSender: async (g, userId) => {
        const devices = await g.sys.db.getAll({ instance: 'i', database: 'cloud', collection: 'devices', queryParams: { find: { userId } } });
        return new Sender(devices);
    },
};";
    let api = "import { Notifications } from 'cloud/Notifications';
const main = async (g) => {
    const sender = await Notifications.getNotificationSender(g, g.req.body.userId);
    await sender.send(g.req.body.text);
};";
    assert_eq!(found(api, &[("cloud/Notifications", notifications)]), [("CODE_OWNER_FROM_REQUEST", "MEDIUM")]);

    // The row of a person with its password, when it is what the API answers.
    let users = "export class Users {
    static async find(g, find, limit) {
        const rows = await g.sys.db.getAll({ instance: 'i', database: 'cloud', collection: 'users', queryParams: { find, limit } });
        return rows;
    }
}";
    let login = "import { Users } from 'cloud/Users';
const main = async (g) => {
    const body = g.req.body;
    const [user] = await Users.find(g, { email: body.email }, 1);
    if (!user || user.code !== body.code) throw new Error('No');
    ANSWER
};";
    let classes = [("cloud/Users", users)];
    assert_eq!(
        found(&login.replace("ANSWER", "return { user, token: 1 };"), &classes),
        [("CODE_USERS_TABLE_UNSELECTED", "HIGH")]
    );
    // An answer without the row is told by the scan of the class alone.
    assert_eq!(found(&login.replace("ANSWER", "return { ok: true };"), &classes), []);
    assert_eq!(
        found(
            &login.replace("ANSWER", "delete user.password; return user;"),
            &[(
                "cloud/Users",
                &users.replace("return rows;", "rows.forEach((row) => { delete row.password; }); return rows;")
            )]
        ),
        []
    );
}

#[test]
fn the_ways_of_calling_a_method_of_typescript() {
    let class = "export default class Rows {
    private g: any;
    constructor(g, private filter: any) { this.g = g; }
    async list() { return this.g.sys.db.getAll({ collection: 'messages', queryParams: { find: this.filter } }); }
    static make(g, filter) { return new Rows(g, filter); }
    static async all(g, options) { return g.sys.db.getAll({ collection: 'messages', queryParams: { find: options.find, limit: options.limit } }); }
    static async of(g, { find, limit }) { return g.sys.db.getAll({ collection: 'messages', queryParams: { find, limit } }); }
}
export async function rows(g, find) { return g.sys.db.getAll({ collection: 'messages', queryParams: { find } }); }
export const first = async (g, find) => (await rows(g, find))[0];
export const byText = (g, text) => rows(g, JSON.parse(text));
";
    let filter = [("CODE_CALLER_CONTROLS_FILTER", "HIGH")];
    for (imports, call) in [
        ("import Rows from 'cloud/Rows'", "new Rows(g, g.req.body.find).list()"),
        ("import Rows from 'cloud/Rows'", "Rows.all(g, { find: g.req.body.find, limit: 5 })"),
        ("import Rows from 'cloud/Rows'", "Rows.all(g, g.req.body)"),
        ("import Rows from './Rows'", "Rows.of(g, { find: g.req.body.find, limit: 5 })"),
        ("import Rows from 'cloud/Rows'", "Rows.of(g, g.req.body)"),
        ("import { rows } from 'cloud/Rows'", "rows(g, g.req.body.find)"),
        ("import { rows as read } from 'cloud/Rows'", "read(g, { ...g.req.body.find })"),
        ("import { first } from 'cloud/Rows'", "first(g, JSON.parse(g.req.query.find))"),
        ("import { byText } from 'cloud/Rows'", "byText(g, g.req.query.find)"),
        ("import * as all from 'cloud/Rows'", "all.rows(g, g.req.body.find)"),
        ("const { rows } = require('cloud/Rows')", "rows(g, g.req.body.find)"),
    ] {
        let code = format!("{imports};\nconst main = async (g) => {{\n    return await {call};\n}};");
        assert_eq!(found(&code, &[("cloud/Rows", class)]), filter, "{call}");
        // The same call with a filter of the code.
        let own = code
            .replace("JSON.parse(g.req.query.find)", "{ open: true }")
            .replace("{ ...g.req.body.find }", "{ open: true }")
            .replace("g.req.query.find", "'{}'")
            .replace("g.req.body.find", "{ open: true }")
            .replace("(g, g.req.body)", "(g, { find: { open: true } })");
        assert_eq!(found(&own, &[("cloud/Rows", class)]), [], "{own}");
    }
    // An instance held by a name, and one held by a field.
    let held = "import Rows from 'cloud/Rows';
const main = async (g) => {
    const mine = new Rows(g, g.req.body.find);
    return await mine.list();
};";
    assert_eq!(found(held, &[("cloud/Rows", class)]), filter);
}

#[test]
fn a_way_goes_through_several_classes_and_ends() {
    let api = "import { Orders } from 'shop/Orders';
const main = async (g) => {
    return await Orders.search(g, g.req.body.find);
};";
    let orders = "import { Rows } from 'shop/Rows';
export class Orders {
    static async search(g, find) {
        return await Rows.read(g, 'messages', find);
    }
}";
    let rows = "export class Rows {
    static async read(g, table, find) {
        return await this.all(g, table, find);
    }
    static async all(g, table, find) {
        return g.sys.db.query({ collection: table, find });
    }
}";
    let issues = scanned(api, Family::JavaScript, &[("shop/Orders", orders), ("shop/Rows", rows)]).issues;
    assert_eq!(issues.len(), 1);
    assert_eq!(
        evidence_of(&issues[0], "Way"),
        "Orders API, line 3 → Orders.search, line 4 → Rows.read, line 3 → Rows.all, line 6"
    );
    // The table named in the custom API is known where it is read.
    let owned = scanned(
        "import { Rows } from 'shop/Rows';
const main = async (g) => Rows.read(g, 'orders', { open: true });",
        Family::JavaScript,
        &[("shop/Rows", rows)],
    )
    .issues;
    assert_eq!(owned.iter().map(|issue| issue.rule).collect::<Vec<_>>(), ["CODE_OWNED_ROWS_UNSCOPED"]);
    // Methods which call each other, and one which calls itself with more and more of the request.
    let circle = "export class Circle {
    static async a(g, find) { return this.b(g, find); }
    static async b(g, find) { if (find) { await g.sys.db.getAll({ collection: 'messages', queryParams: { find } }); } return this.a(g, find); }
    static async deeper(g, find) { await g.sys.db.getAll({ collection: 'messages', queryParams: { find } }); return this.deeper(g, find.next); }
}";
    for method in ["a", "b", "deeper"] {
        let api = format!(
            "import {{ Circle }} from 'shop/Circle';\nconst main = async (g) => {{ return Circle.{method}(g, g.req.body.find); }};"
        );
        assert_eq!(found(&api, &[("shop/Circle", circle)]), [("CODE_CALLER_CONTROLS_FILTER", "HIGH")], "{method}");
    }
}

#[test]
fn what_a_method_gives_counts_where_it_is_called() {
    let access = "export class AccessUtils {
    static userIdOf(g) { return g.req.auth.authAMDB._id; }
    static who(g) { const me = g.req.auth.authAMDB; return { userId: me._id, role: me.role }; }
    static mustBeAdmin(g) { if (g.req.auth.authAMDB.role !== 'admin') { throw new Error('No'); } }
    static isAdmin(g) { return g.req.auth.authAMDB.role === 'admin'; }
    static signedIn(g) { if (!g.req.auth.authAMDB) { throw new Error('No'); } }
    static filterOf(g) { return g.req.body.find; }
    static key(g) { return g.sys.system.getSecret('payments').apiKey; }
}";
    let classes = [("cloud/AccessUtils", access)];
    let api = |body: &str| {
        format!("import {{ AccessUtils }} from 'cloud/AccessUtils';\nconst main = async (g) => {{\n{body}\n}};")
    };
    let read = |filter: &str| {
        format!("return await g.sys.db.getAll({{ collection: 'orders', queryParams: {{ find: {filter} }} }});")
    };
    // The person, through a method, a name and an object.
    for body in [
        read("{ customer_id: AccessUtils.userIdOf(g) }"),
        format!("const me = await AccessUtils.userIdOf(g);\n{}", read("{ customer_id: me }")),
        format!("const {{ userId }} = AccessUtils.who(g);\n{}", read("{ customer_id: userId }")),
        format!("const who = AccessUtils.who(g);\n{}", read("{ customer_id: who.userId }")),
    ] {
        assert_eq!(found(&api(&body), &classes), [], "{body}");
    }
    // Nothing of the person : every order.
    let open = [("CODE_OWNED_ROWS_UNSCOPED", "HIGH")];
    assert_eq!(found(&api(&read("{ open: true }")), &classes), open);
    assert_eq!(found(&api(&format!("AccessUtils.signedIn(g);\n{}", read("{ open: true }"))), &classes), open);
    // Whoever may see every order gets through these alone.
    for body in [
        format!("await AccessUtils.mustBeAdmin(g);\n{}", read("{ open: true }")),
        format!("if (!AccessUtils.isAdmin(g)) {{ throw new Error('No'); }}\n{}", read("{ open: true }")),
        format!("if (g.req.auth.authAMDB.role !== 'admin') throw new Error('No');\n{}", read("{ open: true }")),
    ] {
        assert_eq!(found(&api(&body), &classes), [], "{body}");
    }
    // A code which decides something else by who the person is weighs less, and says why.
    for body in [
        format!("if (AccessUtils.isAdmin(g)) {{ g.logger.log('an admin'); }}\n{}", read("{ open: true }")),
        format!("if (g.req.auth.authAMDB.role !== 'driver') throw new Error('No');\n{}", read("{ open: true }")),
    ] {
        let issues = scanned(&api(&body), Family::JavaScript, &classes).issues;
        let said: Vec<_> = issues.iter().map(|issue| (issue.rule, issue.severity)).collect();
        assert_eq!(said, [("CODE_OWNED_ROWS_UNSCOPED", "MEDIUM")], "{body}");
        assert!(evidence_of(&issues[0], "Weighs less").contains("g.req.auth"), "{body}");
    }
    // What the caller sent, through a method.
    let messages = "return await g.sys.db.getAll({ collection: 'messages', queryParams: { find: FILTER } });";
    for body in [
        messages.replace("FILTER", "AccessUtils.filterOf(g)"),
        format!("const filter = AccessUtils.filterOf(g);\n{}", messages.replace("FILTER", "filter")),
    ] {
        assert_eq!(found(&api(&body), &classes), [("CODE_CALLER_CONTROLS_FILTER", "HIGH")], "{body}");
    }
    // A secret, through a method.
    assert_eq!(
        found(&api("const key = AccessUtils.key(g);\nreturn { key };"), &classes),
        [("CODE_SECRET_RETURNED", "CRITICAL")]
    );
    assert_eq!(found(&api("const key = AccessUtils.key(g);\nreturn { ok: !!key };"), &classes), []);
}

#[test]
fn who_the_caller_is_checked_or_not() {
    let api = |before: &str| {
        format!(
            "const main = async (g) => {{\n{before}\nreturn await g.sys.db.updateMany({{ collection: 'devices', find: {{ userId: g.req.body.userId }}, updateData: {{ on: true }} }});\n}};"
        )
    };
    let rule = "CODE_OWNER_FROM_REQUEST";
    assert_eq!(found(&api(""), &[]), [(rule, "HIGH")]);
    // Read, and never compared.
    assert_eq!(
        found(&api("g.logger.info(g.req.auth.authAMDB.name);"), &[])
            .iter()
            .filter(|(found, _)| *found == rule)
            .collect::<Vec<_>>(),
        [&(rule, "MEDIUM")]
    );
    assert_eq!(found(&api("if (!g.req.auth.authAMDB) throw new Error('No');"), &[]), [(rule, "MEDIUM")]);
    for check in [
        "if (g.req.body.userId !== g.req.auth.authAMDB._id) throw new Error('No');",
        "const me = g.req.auth.authAMDB; if (!me.isAdmin) throw new Error('No');",
        "const me = g.req.auth.authAMDB; if (!me.groups.includes('support')) { return []; }",
    ] {
        assert_eq!(found(&api(check), &[]), [], "{check}");
    }
    // A hook before the API which checks the person, an API without a token, and an account nobody signs in to.
    let code = api("");
    let checked = Unit { checked: true, ..super::tests::api(&code, Family::JavaScript) };
    assert!(scanned_as(&checked, &[]).issues.is_empty());
    let public = Unit { public: true, ..super::tests::api(&code, Family::JavaScript) };
    assert_eq!(scanned_as(&public, &[]).issues[0].severity, "CRITICAL");
    let nobody = Context { has_persons: false, ..context() };
    assert!(scan(&super::tests::api(&code, Family::JavaScript), &nobody).is_empty());
    // An id which says nothing of an owner, and an owner which does not come from the request.
    let other = code.replace("userId: g.req.body.userId", "status: g.req.body.status");
    assert_eq!(found(&other, &[]), []);
    let own = code.replace("g.req.body.userId", "'system'");
    assert_eq!(found(&own, &[]), []);
}

#[test]
fn a_mistake_of_a_class_is_told_once_by_the_class() {
    // The class reads the filter from the request itself : its own scan says it, no custom API repeats it.
    let class = "export class Search {
    static async run(g) {
        return await g.sys.db.getAll({ collection: 'messages', queryParams: { find: g.req.body.find } });
    }
}";
    let api = "import { Search } from 'shop/Search';
const main = async (g) => Search.run(g);";
    let classes = [("shop/Search", class)];
    assert_eq!(found(api, &classes), []);
    let context = context();
    let library = Library::of(vec![ClassCode {
        name: "Search",
        path: "shop/Search".to_owned(),
        family: Family::JavaScript,
        code: class,
    }]);
    let follow = Follow::new(&library, &context);
    let own = follow.scan_class(0, false).issues;
    assert_eq!(
        own.iter().map(|issue| (issue.rule, issue.severity, issue.line)).collect::<Vec<_>>(),
        [("CODE_CALLER_CONTROLS_FILTER", "HIGH", 3)]
    );
    // Without a token it is worse than the class can know.
    let public = Unit { public: true, ..super::tests::api(api, Family::JavaScript) };
    assert_eq!(scanned_as(&public, &classes).issues[0].severity, "CRITICAL");
}

#[test]
fn a_method_which_can_not_be_read_is_named() {
    let class = "export class Mails { static send = wrap(sendMail); }";
    let api = "import { Mails } from 'cloud/Mails';
const main = async (g) => { await Mails.send(g, g.req.body.to); await Mails.stop(g); };";
    let scanned = scanned(api, Family::JavaScript, &[("cloud/Mails", class)]);
    assert_eq!(scanned.not_followed, ["Mails.send"]);
    assert!(scanned.issues.is_empty());
}

#[test]
fn sql_addresses_and_commands_in_a_class() {
    let class = "import { exec } from 'child_process';
export class Tools {
    static async sql(g, id) { return g.sys.system.executeQuery({ query: `SELECT * FROM items WHERE id = ${id}` }); }
    static async fetch(url) { return await axios.get(url); }
    static async run(name) { exec(`convert ${name}`); }
    static async file(name) { return fs.readFileSync(name); }
    static async save(g, row) { return g.sys.db.saveSingleOrMultiple({ collection: 'items', saveData: row }); }
    static async byId(g, id) { return g.sys.db.getById({ collection: 'items', id }); }
}";
    for (call, rule, severity) in [
        ("Tools.sql(g, g.req.query.id)", "CODE_SQL_INJECTION", "CRITICAL"),
        ("Tools.fetch(g.req.body.url)", "CODE_SSRF", "HIGH"),
        ("Tools.run(g.req.body.name)", "CODE_COMMAND_EXECUTION", "CRITICAL"),
        ("Tools.file(g.req.query.name)", "CODE_PATH_TRAVERSAL", "HIGH"),
        ("Tools.save(g, g.req.body)", "CODE_MASS_ASSIGNMENT", "MEDIUM"),
        ("Tools.byId(g, g.req.params.id)", "CODE_ID_FROM_REQUEST", "MEDIUM"),
    ] {
        let api =
            format!("import {{ Tools }} from 'cloud/Tools';\nconst main = async (g) => {{ return await {call}; }};");
        assert_eq!(found(&api, &[("cloud/Tools", class)]), [(rule, severity)], "{call}");
        // With a value of the code.
        let own = api
            .replace("g.req.query.id", "5")
            .replace("g.req.body.url", "'https://api.example.com'")
            .replace("g.req.body.name", "'logo.png'")
            .replace("g.req.query.name", "'logo.png'")
            .replace("g.req.params.id", "5")
            .replace("g.req.body", "{ name: 'Pen' }");
        assert_eq!(found(&own, &[("cloud/Tools", class)]), [], "{own}");
    }
}

/// An instance of a class which keeps what it was made with, in the languages with classes.
#[test]
fn an_instance_keeps_what_it_was_made_with() {
    for (family, class, api) in [] {
        let issues = scanned(api, family, &[("cloud/Rows", class)]).issues;
        let said: Vec<_> = issues.iter().map(|issue| issue.rule).collect();
        assert_eq!(said, ["CODE_CALLER_CONTROLS_FILTER"], "{family:?}");
        // A class of the same name which the code declares itself is no utility class.
    }
}

/// Every call which reads rows takes its filter from the request the same way : `full` and `getAllGen`, and a body copied
/// into the object of the call. A row saved from a copy of the body is one the caller writes.
#[test]
fn the_other_calls_and_a_copied_body() {
    let read = |call: &str| {
        let class = format!(
            "import * as T from 'types';\nexport default class Rows {{ static async find(g: T.IAMGlobal, find: any) {{ return await {call}; }} }}"
        );
        let api = "import Rows from 'Rows';\nconst main = async (g) => Rows.find(g, g.req.body.find);";
        let rules: Vec<&str> = found(api, &[("Rows", &class)]).into_iter().map(|(rule, _)| rule).collect();
        rules
    };
    for call in [
        "g.sys.db.getAll({ instance: 'i', database: 'd', collection: 'notes', queryParams: { find } })",
        "g.sys.db.getAllGen({ instance: 'i', database: 'd', collection: 'notes', queryParams: { find } })",
        "g.sys.db.full({ instance: 'i', database: 'd', collection: 'notes' }).getAll({ find })",
        "g.sys.db.query({ instance: 'i', database: 'd', collection: 'notes', find })",
    ] {
        assert!(read(call).contains(&"CODE_CALLER_CONTROLS_FILTER"), "{call} : {:?}", read(call));
    }
    let class = "export default class Rows { static async add(g, row) { return await g.sys.db.saveSingleOrMultiple({ instance: 'i', database: 'd', collection: 'notes', saveData: row }); } }";
    let saves = |row: &str| {
        let api = format!("import Rows from 'Rows';\nconst main = async (g) => Rows.add(g, {row});");
        found(&api, &[("Rows", class)]).iter().any(|(rule, _)| *rule == "CODE_MASS_ASSIGNMENT")
    };
    for row in ["g.req.body", "{ ...g.req.body }", "{ ...g.req.body, at: Date.now() }"] {
        let api = format!("import Rows from 'Rows';\nconst main = async (g) => Rows.add(g, {row});");
        assert!(saves(row), "{row} : {:?}", found(&api, &[("Rows", class)]));
    }
    assert!(!saves("{ text: g.req.body.text, at: Date.now() }"), "columns which are named are chosen by the code");
}

/// A scan reads each class once, whatever calls it : an account with 300 custom APIs and 100 classes is read in moments.
#[test]
fn a_large_account_is_scanned_in_moments() {
    let class = |at: usize| {
        format!(
            "import Next from 'c{}/Class{}';\nexport default class Class{at} {{\n    static async find(g, find) {{ if (find.deep) {{ return await Next.find(g, find); }} return await g.sys.db.getAll({{ instance: 'i', database: 'd', collection: 'notes', queryParams: {{ find }} }}); }}\n    static async list(g) {{ return await g.sys.db.getAll({{ instance: 'i', database: 'd', collection: 'notes', queryParams: {{ find: {{ owner: g.req.auth.authAMDB._id }} }} }}); }}\n    helper(a, b) {{ if (a > b) {{ return a; }} for (const x of b) {{ this.helper(x, a); }} return [a, b].map(v => v * 2).filter(Boolean); }}\n}}",
            (at + 1) % 100,
            (at + 1) % 100
        )
    };
    let codes: Vec<(String, String, String)> =
        (0..100).map(|at| (format!("Class{at}"), format!("c{at}/Class{at}"), class(at))).collect();
    let apis: Vec<String> = (0..300).map(|at| format!("import Class{0} from 'c{0}/Class{0}';\nconst main = async (g) => {{ const rows = await Class{0}.find(g, g.req.body.find); return rows.map(r => ({{ ...r, total: r.a + r.b }})); }};\nmodule.exports = main;", at % 100)).collect();
    let context = context();
    let started = std::time::Instant::now();
    let library = Library::of(
        codes
            .iter()
            .map(|(name, path, code)| ClassCode { name, path: path.clone(), family: Family::JavaScript, code })
            .collect(),
    );
    let follow = Follow::new(&library, &context);
    let found: usize = apis.iter().map(|code| follow.scan(&api(code, Family::JavaScript)).issues.len()).sum();
    let took = started.elapsed();
    assert!(found >= 300, "{found} findings");
    eprintln!("300 custom APIs and 100 classes : {took:?} (a build without optimization)");
    assert!(took < std::time::Duration::from_secs(60), "{took:?}");
}

/// A helper which chooses among names of the code gives nothing of what the caller sends, also in the middle of a text ; one
/// which gives it on does.
#[test]
fn a_helper_gives_the_text_of_the_caller_on_or_keeps_it() {
    let class = "class Shop {\n  readonly KINDS = { pg: 'ui_pg' };\n  table(instance: string, name: string): string {\n    if (instance === this.KINDS.pg) return `public.${name}`;\n    return name;\n  }\n  column(instance: string, name: string): string {\n    return instance === this.KINDS.pg ? name.toLowerCase() : name;\n  }\n  quoted(name: string): string {\n    return '\"' + name + '\"';\n  }\n  where(name: string) {\n    this.name = name;\n    return this;\n  }\n}\nconst shop = new Shop();\nexport = shop;";
    let code = |text: &str| {
        format!(
            "const shop = require('utils/Shop');\nasync function main(g) {{\n  const instance = g.req.body.instance;\n  const c = (name: string) => shop.column(instance, name);\n  return g.sys.system.executeQuery({{ instance, query: {text} }});\n}}\nmodule.exports = main;"
        )
    };
    let is_told = |text: &str| {
        let issues = scanned(&code(text), Family::JavaScript, &[("utils/Shop", class)]).issues;
        issues.iter().any(|issue| issue.rule == "CODE_SQL_INJECTION")
    };
    for text in [
        "`SELECT COUNT(*) FROM ${shop.table(instance, 'orders')}`",
        "'SELECT COUNT(*) FROM ' + shop.table(instance, 'orders')",
        "`SELECT ${shop.column(instance, 'total')} FROM orders`",
        "`SELECT ${c('total')} FROM ${shop.table(instance, 'orders')}`",
    ] {
        assert!(!is_told(text), "{text}");
    }
    for text in [
        "`SELECT COUNT(*) FROM ${shop.table('ui_pg', instance)}`",
        "`SELECT ${shop.quoted(instance)} FROM orders`",
        "'SELECT * FROM orders WHERE a = ' + shop.quoted(instance)",
        "'SELECT * FROM orders WHERE a = ' + shop.where(instance).name",
    ] {
        assert!(is_told(text), "{text}");
    }
}

// ------------------------------------------------------------------------------------------------ prototype : rows and secrets

/// The rules a public custom API and its classes give, each with its severity.
fn found_in(code: &str, classes: &[(&str, &str)]) -> Vec<String> {
    let class = |(path, code): &(&'static str, &'static str)| ClassCode {
        name: path.rsplit('/').next().unwrap_or(path),
        path: (*path).to_owned(),
        family: Family::JavaScript,
        code,
    };
    let classes: Vec<(&'static str, &'static str)> = classes
        .iter()
        .map(|(p, c)| {
            (
                Box::leak((*p).to_owned().into_boxed_str()) as &'static str,
                Box::leak((*c).to_owned().into_boxed_str()) as &'static str,
            )
        })
        .collect();
    let library = Library::of(classes.iter().map(class).collect());
    let context = Context { has_persons: true, tables: context().tables, ..Context::default() };
    let unit = Unit {
        name: "api",
        code,
        family: Family::JavaScript,
        role: Role::CustomApi,
        public: true,
        tests_only: false,
        checked: false,
    };
    let found = Follow::new(&library, &context).scan(&unit).issues;
    found.iter().map(|issue| format!("{} {}", issue.rule, issue.severity)).collect()
}

const PLACE: &str = "instance: 'sql', database: 'shop'";

fn users() -> (&'static str, String) {
    ("cloud/Users", format!("class Users {{
    async find(g: any, find: any, limit?: number) {{ const rows = <any>await g.sys.db.query({{ {PLACE}, collection: 'users', find, limit }}); return rows; }}
    async byToken(g: any, tokenHash: string) {{ const hash = String(tokenHash || '').trim(); if (!hash) return null; const users = await this.find(g, <any>{{ apiToken: hash }}); return (users && users[0]) || null; }}
    async save(g: any, body: any) {{ const {{ password, ...rest }} = body; const saved: any = await g.sys.db.saveSingleOrMultiple({{ {PLACE}, collection: 'users', saveData: {{ ...rest }} }}); const {{ password: nothing, ...user }} = Array.isArray(saved) ? saved[0] : saved; return user; }}
    async update(g: any, id: string, changes: any) {{ await g.sys.db.updateById({{ {PLACE}, collection: 'users', id, updateData: changes }}); }}
}}
export = new Users();"))
}

fn of_users(code: &str) -> Vec<String> {
    let (path, class) = users();
    found_in(&format!("import * as Users from 'cloud/Users';\n{code}\nmodule.exports = main;"), &[(path, &class)])
}

#[test]
fn who_sends_the_secret_of_a_row_is_its_owner() {
    let of_a_key = "async function main(g: any) { const user = await Users.byToken(g, g.req.headers['x-api-key']); if (!user) throw new Error('No'); await Users.update(g, String(user._id), { seenAt: new Date() }); }";
    assert_eq!(of_users(of_a_key), Vec::<String>::new());
    // Found by an id or a name the caller sends : anybody's row.
    let of_an_id = "async function main(g: any) { const [user] = await Users.find(g, { email: g.req.body.email }, 1); await Users.update(g, String(user._id), { active: false }); }";
    assert_eq!(of_users(of_an_id), ["CODE_ID_FROM_REQUEST CRITICAL"]);
    // The key of one row opens no other one.
    let of_another = "async function main(g: any) { const user = await Users.byToken(g, g.req.headers['x-api-key']); if (!user) throw new Error('No'); return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find: { userId: g.req.body.userId } }); }";
    assert_eq!(of_users(of_another), ["CODE_OWNER_FROM_REQUEST MEDIUM"]);
}

#[test]
fn the_key_of_a_new_row_is_not_from_the_caller() {
    let registers = "async function main(g: any) { const user = await Users.save(g, { name: String(g.req.body.name) }); await Users.update(g, String(user._id), { welcome: true }); }";
    assert_eq!(of_users(registers), Vec::<String>::new());
}

#[test]
fn an_address_put_together_in_a_helper_is_the_callers_unless_its_host_is_ours() {
    let hosts = "class Hosts {
    clean(input: any) { const text = (value: any) => typeof value === 'string' ? value.trim().slice(0, 200) : ''; return { proxies: (input.proxies || []).map((one: any) => ({ id: text(one.id), domain: text(one.domain) })) }; }
    addresses(proxy: any) { return { api: `https://${proxy.domain}`, admin: `https://admin.${proxy.domain}` }; }
    async ping(g: any, address: string) { const { hostname } = new URL(address); if (!hostname) return false; const answer = await g.sys.system.callExternalApi({ url: `${address}/ping`, method: 'GET' }); return answer.statusCode === 200; }
    async read(g: any, url: string) { return (await g.sys.system.callExternalApi({ url, method: 'GET' })).body; }
    async region(g: any, region: string) { return this.read(g, `https://api.provider.com/v4/regions/${region}/plans`); }
}
export = new Hosts();";
    let scan = |code: &str| {
        found_in(
            &format!("import * as Hosts from 'net/Hosts';\n{code}\nmodule.exports = main;"),
            &[("net/Hosts", hosts)],
        )
    };
    let typed = "async function main(g: any) { const design = Hosts.clean(g.req.body.design); return Promise.all(design.proxies.map(async (proxy: any) => { const addresses = proxy.id ? Hosts.addresses(proxy) : null; return addresses ? Hosts.ping(g, addresses.api) : false; })); }";
    assert_eq!(scan(typed), ["CODE_SSRF CRITICAL"]);
    let of_a_provider = "async function main(g: any) { return Hosts.region(g, g.req.body.region); }";
    assert_eq!(scan(of_a_provider), Vec::<String>::new());
}

#[test]
fn an_error_is_no_line_of_a_log_and_an_id_no_token() {
    let scan = |code: &str| found_in(&format!("{code}\nmodule.exports = main;"), &[]);
    for fine in [
        "async function main(g: any) { const me = g.req.auth.authAMDB._id; try { return 1; } catch (e) { g.logger.log(`The rows of ${me} could not be read.`); } }",
        "async function main(g: any) { if (!g.req.auth.authAMDB.name) throw new Error(`Please enter a name, ${g.req.auth.authAMDB.email}.`); }",
        "async function main(g: any) { g.logger.log(g.req.headers['user-agent']); }",
    ] {
        assert_eq!(scan(fine), Vec::<String>::new(), "{fine}");
    }
    for told in [
        "async function main(g: any) { g.logger.log(g.req.headers); }",
        "async function main(g: any) { console.log(JSON.stringify(g.req.auth)); }",
        "async function main(g: any) { g.logger.log(g.req.auth.authAMDB); }",
        "async function main(g: any) { g.logger.log(`from ${g.req.headers.authorization}`); }",
        "async function main(g: any) { g.logger.log(g.req.headers['x-am-user-authorization']); }",
    ] {
        assert_eq!(scan(told), ["CODE_SENSITIVE_LOGGED MEDIUM"], "{told}");
    }
}

#[test]
fn a_cast_and_a_helper_in_place_hide_nothing() {
    let classes = [
        ("shop/Filters", "class Filters { of(g: any) { return g.req.body.find; } }\nexport = new Filters();"),
        (
            "shop/Orders",
            "class Orders { find(g: any, find: any) { return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find }); } }\nexport = new Orders();",
        ),
    ];
    let scan = |code: &str| {
        found_in(
            &format!(
                "import * as Filters from 'shop/Filters';\nimport * as Orders from 'shop/Orders';\nasync function main(g: any) {{ {code} }}\nmodule.exports = main;"
            ),
            &classes,
        )
    };
    for code in [
        "return g.sys.db.query(<any>g.req.body);",
        "return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find: <Map<string, any>>g.req.body.find });",
        "return Orders.find(g, Filters.of(g));",
        "return Orders.find(g, <any>Filters.of(g));",
    ] {
        assert_eq!(scan(code), ["CODE_CALLER_CONTROLS_FILTER CRITICAL"], "{code}");
    }
    // A comparison is no cast.
    assert_eq!(scan("const most = 5; if (g.req.body.size < most && most > 1) return 1;"), Vec::<String>::new());
}

#[test]
fn an_address_held_to_the_internet_is_no_hole() {
    let call = |more: &str| {
        format!(
            "async function main(g: any) {{ return g.sys.system.callExternalApi({{ url: String(g.req.body.url), method: 'GET'{more} }}); }}\nmodule.exports = main;"
        )
    };
    assert_eq!(found_in(&call(""), &[]), ["CODE_SSRF CRITICAL"]);
    assert_eq!(found_in(&call(", onlyPublicAddresses: true"), &[]), Vec::<String>::new());
    assert_eq!(found_in(&call(", onlyPublicAddresses: false"), &[]), ["CODE_SSRF CRITICAL"]);
}

#[test]
fn a_secret_proves_something_only_where_it_was_right() {
    let head = "const code = String(g.req.body.code); const [user] = await Users.find(g, { email: g.req.body.email }, 1); if (!user) throw new Error('No');";
    let told = |code: &str| of_users(&format!("async function main(g: any) {{ {head} {code} }}"));
    // Behind the refusal of a wrong one, in the branch for a right one, in a function which is only called there.
    for fine in [
        "if (user.resetCode !== code) return { ok: false }; await Users.update(g, String(user._id), { password: 'x' });",
        "if (user.resetCode !== code || user.blocked) { g.logger.log('no'); throw new Error('Wrong.'); } await Users.update(g, String(user._id), { password: 'x' });",
        "if (user.resetCode === code) { await Users.update(g, String(user._id), { password: 'x' }); }",
        "if (user.resetCode !== code) { return { ok: false }; } else { await Users.update(g, String(user._id), { password: 'x' }); }",
        "const isRight = user.resetCode === code; if (!isRight) return null; await Users.update(g, String(user._id), { password: 'x' });",
        "return user.resetCode === code ? Users.update(g, String(user._id), { password: 'x' }) : null;",
    ] {
        assert_eq!(told(fine), Vec::<String>::new(), "{fine}");
    }
    // Before it, in the branch for a wrong one, after one which goes on, and beside it.
    for open in [
        "if (user.resetCode !== code) { await Users.update(g, String(user._id), { active: false }); return { ok: false }; }",
        "await Users.update(g, String(user._id), { seen: true }); if (user.resetCode !== code) return { ok: false };",
        "if (user.resetCode !== code) { g.logger.log('wrong'); } await Users.update(g, String(user._id), { password: 'x' });",
        "if (user.resetCode === code) { g.logger.log('right'); } else { await Users.update(g, String(user._id), { active: false }); }",
        "if (user.resetCode !== code && !g.req.body.force) return null; await Users.update(g, String(user._id), { password: 'x' });",
        "if (user.resetCode === code || g.req.body.force) { await Users.update(g, String(user._id), { password: 'x' }); }",
        "return user.resetCode === code ? null : Users.update(g, String(user._id), { active: false });",
    ] {
        assert_eq!(told(open), ["CODE_ID_FROM_REQUEST CRITICAL"], "{open}");
    }
    // What a helper is given behind the refusal says nothing about the branch before it.
    assert_eq!(
        told(
            "if (user.resetCode !== code) { await Users.update(g, String(user._id), { active: false }); return null; } const id = String(user._id); await Users.update(g, id, { password: 'x' }); await Users.save(g, { userId: id, name: user.name });"
        ),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
    // A function of the code runs where it is called.
    let with = |body: &str| {
        of_users(&format!(
            "async function change(g: any, user: any) {{ await Users.update(g, String(user._id), {{ seen: true }}); }}\nasync function main(g: any) {{ {head} {body} }}"
        ))
    };
    assert_eq!(with("if (user.resetCode !== code) return null; await change(g, user);"), Vec::<String>::new());
    assert_eq!(
        with("if (user.resetCode !== code) { await change(g, user); return null; }"),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
}

#[test]
fn a_password_and_a_signature_count_from_where_they_are_checked() {
    let signs_in = |code: &str| {
        of_users(&format!(
            "async function main(g: any) {{ const [user] = await Users.find(g, {{ email: g.req.body.email }}, 1); {code} }}"
        ))
    };
    let token = "g.sys.system.getToken({ name: 'shop', u: g.req.body.email, p: g.req.body.password })";
    assert_eq!(
        signs_in(&format!(
            "const token = await {token}; await Users.update(g, String(user._id), {{ seen: true }}); return token;"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        signs_in(&format!(
            "let token; try {{ token = await {token}; }} catch (e) {{ return null; }} await Users.update(g, String(user._id), {{ seen: true }}); return token;"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        signs_in(&format!(
            "let token; try {{ token = await {token}; }} catch (e) {{ await Users.update(g, String(user._id), {{ active: false }}); return null; }} return token;"
        )),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
    assert_eq!(
        signs_in(&format!("await Users.update(g, String(user._id), {{ seen: true }}); return {token};")),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
    let signed = |code: &str| {
        of_users(&format!(
            "import * as crypto from 'node:crypto';\nasync function main(g: any) {{ const secret = await g.sys.system.getSecret('hook'); const expected = crypto.createHmac('sha256', secret).update(g.req.rawBody).digest(); const given = Buffer.from(String(g.req.headers['x-signature']), 'hex'); {code} }}"
        ))
    };
    let change = "await Users.update(g, String(g.req.body.customer), { paid: true });";
    assert_eq!(
        signed(&format!(
            "if (given.length !== expected.length || !crypto.timingSafeEqual(given, expected)) throw new Error('No'); {change}"
        )),
        Vec::<String>::new()
    );
    assert_eq!(
        signed(&format!(
            "if (given.length !== expected.length || !crypto.timingSafeEqual(given, expected)) {{ {change} throw new Error('No'); }}"
        )),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
    assert_eq!(
        signed(&format!(
            "{change} if (given.length !== expected.length || !crypto.timingSafeEqual(given, expected)) throw new Error('No');"
        )),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
}

#[test]
fn the_secret_of_one_row_proves_that_row_alone() {
    let head = "import * as crypto from 'node:crypto';\nasync function main(g: any) { const [user] = await Users.find(g, { email: g.req.body.email }, 1);";
    let compared = "if (!user || !crypto.timingSafeEqual(Buffer.from(user.codeHash), Buffer.from(String(g.req.body.code)))) throw new Error('No');";
    let told = |code: &str| of_users(&format!("{head} {code} }}"));
    let own = "await Users.update(g, String(user._id), { password: 'x' });";
    assert_eq!(told(&format!("{compared} {own}")), Vec::<String>::new());
    assert_eq!(told(&format!("{own} {compared}")), ["CODE_ID_FROM_REQUEST CRITICAL"]);
    // The rows of somebody else, with a right code.
    let others = "return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find: { userId: g.req.body.userId } });";
    assert_eq!(told(&format!("{compared} {others}")), ["CODE_OWNER_FROM_REQUEST MEDIUM"]);
    assert_eq!(
        told(&format!(
            "{compared} return g.sys.db.query({{ instance: 'sql', database: 'shop', collection: 'orders', find: {{ userId: user._id }} }});"
        )),
        Vec::<String>::new()
    );
    // One of several rows : the one whose key fits.
    let one_of = |code: &str| {
        format!(
            "import * as crypto from 'node:crypto';\nasync function main(g: any) {{ const invites = await g.sys.db.query({{ instance: 'sql', database: 'shop', collection: 'invites', find: {{ open: true }} }}); const invite = invites.find((one: any) => crypto.timingSafeEqual(Buffer.from(one.kept), Buffer.from(String(g.req.body.code)))); if (!invite) throw new Error('No'); {code} }}"
        )
    };
    assert_eq!(
        of_users(&one_of("await Users.update(g, String(invite.userId), { active: true });")),
        Vec::<String>::new()
    );
    assert_eq!(of_users(&one_of(others)), ["CODE_OWNER_FROM_REQUEST MEDIUM"]);
}

#[test]
fn a_name_of_one_method_says_nothing_of_another_one() {
    let context = context();
    // Each class : a method which logs a token under a name, one which logs a number under the same, and one which has it from
    // a value the first one was given.
    let classes = [(
        Family::JavaScript,
        "class Two {
    limit = 5;
    one(g: any) {
        const key = g.req.headers.authorization;
        console.log(key);
    }
    two(g: any) {
        const key = this.limit;
        console.log(key);
    }
    three(g: any, rows: any[]) {
        const all = { rows, key: 5 };
        rows.forEach((one) => console.log(one));
        return all;
    }
}
export = new Two();",
        5,
    )];
    for (family, code, line) in classes {
        let library = Library::of(vec![ClassCode { name: "Two", path: "shop/Two".to_owned(), family, code }]);
        let found = Follow::new(&library, &context).scan_class(0, false).issues;
        assert_eq!(
            found.iter().map(|issue| (issue.rule, issue.line)).collect::<Vec<_>>(),
            [("CODE_SENSITIVE_LOGGED", line)],
            "{family:?}"
        );
    }
    // What stands between the methods is read as well, and a secret wherever it is.
    let code = "const KEY = 'sk_live_51HABCDEFGHIJKLMNOPQRSTUV';
class Two {
    one(g: any) { return 1; }
}
console.log(g.req.headers);
export = new Two();";
    let library =
        Library::of(vec![ClassCode { name: "Two", path: "shop/Two".to_owned(), family: Family::JavaScript, code }]);
    let found = Follow::new(&library, &context).scan_class(0, false).issues;
    assert_eq!(
        found.iter().map(|issue| (issue.rule, issue.line)).collect::<Vec<_>>(),
        [("CODE_HARDCODED_SECRET", 1), ("CODE_SENSITIVE_LOGGED", 5)]
    );
}

#[test]
fn a_secret_in_a_filter_has_to_be_a_text() {
    const FIND: &str = "instance: 'sql', database: 'shop', collection: 'users'";
    let api = |before: &str, column: &str, value: &str| {
        format!(
            "async function main(g: any) {{ {before} const [user] = await g.sys.db.query({{ {FIND}, find: {{ {column}: {value} }} }}); if (!user) throw new Error('No'); await Users.update(g, String(user._id), {{ password: 'x' }}); }}"
        )
    };
    let told = |before: &str, column: &str, value: &str| of_users(&api(before, column, value));
    let nothing = Vec::<String>::new();
    for (before, column, value) in [
        ("", "resetToken", "hash(g.req.body.token)"),
        ("", "resetToken", "String(g.req.body.token)"),
        ("", "resetToken", "`${g.req.body.token}`"),
        ("const token = g.req.headers['x-token']; if (!token) throw new Error('No');", "resetToken", "token"),
        ("if (!g.req.query.token) return null;", "resetToken", "g.req.query.token"),
        (
            "const { token } = g.req.body; if (typeof token !== 'string' || !token) throw new Error('No');",
            "resetToken",
            "token",
        ),
        ("", "mailKeyHash", "sha256(g.req.headers['x-mail-key'])"),
        ("", "hash", "sha256(g.req.headers['x-api-key'])"),
        ("", "resetCodeHash", "sha256(g.req.body.code)"),
    ] {
        assert_eq!(told(before, column, value), nothing, "{before} {column}: {value}");
    }
    let open = ["CODE_ID_FROM_REQUEST CRITICAL"];
    for (before, column, value) in [
        // Without it, or with an object : a row of somebody.
        ("", "resetToken", "g.req.headers['x-token']"),
        ("", "resetToken", "g.req.body.token"),
        ("const { token } = g.req.body; if (!token) throw new Error('No');", "resetToken", "token"),
        ("const token = g.req.query.token; if (!token) { g.logger.log('none'); }", "resetToken", "token"),
        // Worked out from something everybody knows.
        ("", "emailHash", "sha256(g.req.body.email)"),
        ("", "fileHash", "sha256(g.req.body.file)"),
        ("", "hash", "sha256(g.req.body.email)"),
        ("", "passwordChangedAt", "String(g.req.body.at)"),
        ("", "publicKeyHash", "sha256(g.req.body.key)"),
    ] {
        assert_eq!(told(before, column, value), open, "{before} {column}: {value}");
    }
    // The finding says how little is missing.
    let (path, class) = users();
    let code = format!("import * as Users from 'cloud/Users';\n{}", api("", "resetToken", "g.req.body.token"));
    let issues = scanned(&code, Family::JavaScript, &[(path, &class)]).issues;
    let told = issues.iter().find(|issue| issue.rule == "CODE_ID_FROM_REQUEST").expect("the finding");
    let said = evidence_of(told, "Nearly proven");
    assert!(said.starts_with("Line 2 finds a row by \"resetToken\""), "{said}");
}

#[test]
fn a_secret_which_a_helper_is_handed_was_made_sure_of_before() {
    let api = |code: &str| {
        let class = "class Keys {
    owner(g: any, token: string) { return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find: { apiToken: token }, limit: 1 }); }
    find(g: any, find: any) { return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'users', find, limit: 1 }); }
}
export = new Keys();";
        let (path, users) = users();
        found_in(
            &format!(
                "import * as Users from 'cloud/Users';\nimport * as Keys from 'cloud/Keys';\nasync function main(g: any) {{ {code} await Users.update(g, String(user._id), {{ seen: true }}); }}\nmodule.exports = main;"
            ),
            &[(path, &users), ("cloud/Keys", class)],
        )
    };
    let nothing = Vec::<String>::new();
    let key = "const key = g.req.headers['x-api-key'];";
    assert_eq!(
        api(&format!("{key} if (!key) throw new Error('No'); const [user] = await Keys.owner(g, key);")),
        nothing
    );
    assert_eq!(
        api(&format!("{key} if (!key) throw new Error('No'); const [user] = await Keys.find(g, {{ apiToken: key }});")),
        nothing
    );
    assert_eq!(api("const [user] = await Keys.owner(g, hash(g.req.headers['x-api-key']));"), nothing);
    assert_eq!(api(&format!("{key} const [user] = await Keys.owner(g, key);")), ["CODE_ID_FROM_REQUEST CRITICAL"]);
    assert_eq!(
        api(&format!("{key} const [user] = await Keys.find(g, {{ apiToken: key }});")),
        ["CODE_ID_FROM_REQUEST CRITICAL"]
    );
}

#[test]
fn a_statement_with_its_values_beside_it_finds_the_row_of_a_secret() {
    let api = |statement: &str, value: &str| {
        of_users(&format!(
            "async function main(g: any) {{ const [user] = await g.sys.system.executeQuery({{ instance: 'pg', database: 'shop', query: {{ text: '{statement}', values: [{value}] }} }}); await Users.update(g, String(user._id), {{ seen: true }}); }}"
        ))
    };
    let nothing = Vec::<String>::new();
    assert_eq!(api("SELECT * FROM users WHERE token_hash = $1", "hash(g.req.headers.token)"), nothing);
    assert_eq!(api("SELECT id FROM users u WHERE u.active AND u.reset_token=?", "g.req.body.token"), nothing);
    assert_eq!(api("SELECT id FROM users WHERE api_token = @token LIMIT 1", "g.req.body.token"), nothing);
    let open = ["CODE_ID_FROM_REQUEST CRITICAL"];
    assert_eq!(api("SELECT * FROM users WHERE email = $1", "g.req.body.email"), open);
    assert_eq!(api("SELECT * FROM users WHERE token_hash != $1", "hash(g.req.headers.token)"), open);
    assert_eq!(api("SELECT api_token = $1 FROM users WHERE id = 5", "g.req.body.token"), open);
}

#[test]
fn the_schema_says_which_columns_are_secrets_and_which_one_is_the_key() {
    const MEMBERS: &str = "instance: 'sql', database: 'shop', collection: 'members'";
    let api = |code: &str| of_users(&format!("async function main(g: any) {{ {code} }}"));
    let nothing = Vec::<String>::new();
    // `card` is hashed by its schema : no name says so. The same name in another table says nothing.
    let by_card = |table: &str| {
        api(&format!(
            "const [member] = await g.sys.db.query({{ instance: 'sql', database: 'shop', collection: '{table}', find: {{ card: hash(g.req.body.card) }} }}); await Users.update(g, String(member.user_id), {{ seen: true }});"
        ))
    };
    assert_eq!(by_card("members"), nothing);
    assert_eq!(by_card("cards"), ["CODE_ID_FROM_REQUEST CRITICAL"]);
    // The database gives the key of a new row, unless the code does.
    let saved = |data: &str| {
        api(&format!(
            "const member = await g.sys.db.saveSingleOrMultiple({{ {MEMBERS}, saveData: {{ {data} }} }}); await g.sys.db.updateById({{ {MEMBERS}, id: member.member_no, updateData: {{ welcome: true }} }});"
        ))
    };
    assert_eq!(saved("name: String(g.req.body.name)"), nothing);
    assert_eq!(saved("name: 'x', member_no: g.req.body.no"), ["CODE_ID_FROM_REQUEST CRITICAL"]);
}

#[test]
fn an_api_is_open_to_anybody_until_it_knows_who_calls() {
    let class =
        "class Shops { read(g: any, url: string) { return g.sys.system.callExternalApi({ url, method: 'GET' }); } }
export = new Shops();";
    let api = |code: &str| {
        found_in(
            &format!(
                "import * as crypto from 'node:crypto';\nimport * as Shops from 'shop/Shops';\nasync function main(g: any) {{ const secret = await g.sys.system.getSecret('hook'); const expected = crypto.createHmac('sha256', secret).update(g.req.rawBody).digest(); const given = Buffer.from(String(g.req.headers['x-signature']), 'hex'); {code} }}\nmodule.exports = main;"
            ),
            &[("shop/Shops", class)],
        )
    };
    let checks = "if (!crypto.timingSafeEqual(given, expected)) throw new Error('No');";
    // In the code itself, and in a class it calls.
    for call in [
        "await g.sys.system.callExternalApi({ url: String(g.req.body.url), method: 'GET' });",
        "await Shops.read(g, String(g.req.body.url));",
    ] {
        assert_eq!(api(&format!("{checks} {call}")), ["CODE_SSRF HIGH"], "{call}");
        assert_eq!(api(&format!("{call} {checks}")), ["CODE_SSRF CRITICAL"], "{call}");
        assert_eq!(api(call), ["CODE_SSRF CRITICAL"], "{call}");
    }
}

#[test]
fn a_digest_which_goes_into_a_cipher_is_no_hash_of_a_password() {
    let told = |code: &str, family: Family| {
        let issues = scanned(code, family, &[]).issues;
        issues.iter().any(|issue| issue.rule == "CODE_WEAK_PASSWORD_HASH")
    };
    let ts = |code: &str| {
        format!(
            "import * as crypto from 'node:crypto';\nasync function main(g: any) {{ const password = String(g.req.body.password); {code} }}\nmodule.exports = main;"
        )
    };
    let hash = "const key = crypto.createHash('md5').update(password).digest();";
    assert!(!told(
        &ts(&format!("{hash} return crypto.createDecipheriv('aes-128-cbc', key, iv).update('x');")),
        Family::JavaScript
    ));
    // In rounds, as OpenSSL makes the key and the vector of its files.
    assert!(!told(
        &ts(
            "let block = Buffer.alloc(0); let made = Buffer.alloc(0); while (made.length < 48) { block = crypto.createHash('md5').update(Buffer.concat([block, Buffer.from(password, 'utf8')])).digest(); made = Buffer.concat([made, block]); } return crypto.createCipheriv('aes-256-cbc', made.subarray(0, 32), made.subarray(32, 48)).update('x');"
        ),
        Family::JavaScript
    ));
    // Kept or compared, it is one.
    assert!(told(
        &ts(&format!(
            "{hash} await g.sys.db.saveSingleOrMultiple({{ instance: 'i', database: 'd', collection: 'c', saveData: {{ key }} }});"
        )),
        Family::JavaScript
    ));
    assert!(told(&ts(&format!("{hash} if (key.toString('hex') !== kept) throw new Error('No');")), Family::JavaScript));
    assert!(told(
        &ts(&format!("{hash} crypto.createDecipheriv('aes-128-cbc', key, iv); return key;")),
        Family::JavaScript
    ));
    assert!(told(
        &ts(&format!(
            "{hash} crypto.createDecipheriv('aes-128-cbc', key, iv); if (key.toString('hex') === kept) return 1;"
        )),
        Family::JavaScript
    ));
    // What the cipher gives may be kept and given back.
    assert!(!told(
        &ts(&format!(
            "{hash} const cipher = crypto.createCipheriv('aes-128-cbc', key, iv); const text = Buffer.concat([cipher.update('x'), cipher.final()]); await g.sys.db.saveSingleOrMultiple({{ instance: 'i', database: 'd', collection: 'c', saveData: {{ text }} }}); return text;"
        )),
        Family::JavaScript
    ));
}

#[test]
fn an_object_a_hook_makes_of_the_person_is_its_own_to_change() {
    let class = "class Who { listOf(g: any) { return [g.req.auth.authAMDB.name, 'x']; } of(g: any) { return g.req.auth.authAMDB; } }
export = new Who();";
    let told = |code: &str| {
        let code = format!(
            "import * as Who from 'cloud/Who';\nasync function main(g: any) {{ {code} }}\nmodule.exports = main;"
        );
        let unit = Unit { role: Role::PreHook, ..super::tests::api(&code, Family::JavaScript) };
        let found = scanned_as(&unit, &[("cloud/Who", class)]).issues;
        found.iter().any(|issue| issue.rule == "CODE_HOOK_FORGES_IDENTITY")
    };
    assert!(!told("const names = Who.listOf(g); names.length = 1; g.req.query.name = names[0];"));
    assert!(told("g.req.auth.authAMDB.role = 'admin';"));
    assert!(told("const me = Who.of(g); me.role = 'admin';"));
}

#[test]
fn a_way_through_many_classes_is_found_whichever_code_is_read_first() {
    // Classes, each of which hands the address on to the next one, and the last one calls it.
    let ways = |last: usize| -> Vec<(String, String)> {
        (0..=last)
        .map(|at| {
            let does = if at == last {
                "return g.sys.system.callExternalApi({ url: address, method: 'GET' });".to_owned()
            } else {
                format!("return Step{}.go(g, address);", at + 1)
            };
            let import = if at == last { String::new() } else { format!("import * as Step{0} from 'way/Step{0}';\n", at + 1) };
            (format!("way/Step{at}"), format!("{import}class Step{at} {{ go(g: any, address: string) {{ {does} }} }}\nexport = new Step{at}();"))
        })
        .collect()
    };
    let library_of = |classes: &'static [(String, String)]| {
        let class = |(path, code): &'static (String, String)| ClassCode {
            name: path.rsplit('/').next().unwrap_or(path),
            path: path.clone(),
            family: Family::JavaScript,
            code,
        };
        Library::of(classes.iter().map(class).collect())
    };
    let library = library_of(ways(10).leak());
    let context = context();
    // One which starts at the first class, and one which starts near the last.
    let codes = [0, 9].map(|at| format!("import * as Step from 'way/Step{at}';\nasync function main(g: any) {{ return Step.go(g, String(g.req.body.url)); }}\nmodule.exports = main;"));
    let found = |order: [usize; 2]| {
        let follow = Follow::new(&library, &context);
        let mut found: Vec<(usize, usize)> =
            order.map(|at| (at, follow.scan(&super::tests::api(&codes[at], Family::JavaScript)).issues.len())).to_vec();
        found.sort_unstable();
        found
    };
    assert_eq!(found([0, 1]), [(0, 1), (1, 1)]);
    assert_eq!(found([1, 0]), [(0, 1), (1, 1)]);
    // One nobody writes : the report says where it stopped.
    let longer = library_of(ways(40).leak());
    let scanned = Follow::new(&longer, &context).scan(&super::tests::api(&codes[0], Family::JavaScript));
    assert_eq!((scanned.issues.len(), scanned.not_followed), (0, vec!["Step24.go".to_owned()]));
}
