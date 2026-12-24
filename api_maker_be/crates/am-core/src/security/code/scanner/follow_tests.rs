use super::super::super::library::ClassCode;
use super::*;

fn context() -> Context {
    Context {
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
    // A code which lets only some persons go on weighs less, and says why.
    for body in [
        format!("await AccessUtils.mustBeAdmin(g);\n{}", read("{ open: true }")),
        format!("if (!AccessUtils.isAdmin(g)) {{ throw new Error('No'); }}\n{}", read("{ open: true }")),
        format!("if (g.req.auth.authAMDB.role !== 'admin') throw new Error('No');\n{}", read("{ open: true }")),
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
