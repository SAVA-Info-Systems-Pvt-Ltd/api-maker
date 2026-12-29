//! Rows of persons which a code of the account reads and changes : told unless the code keeps to the person, asks whose a row
//! is, or lets nobody else on. Each way to do that, and beside it the ones which look like it and open the rows all the same.

use super::super::library::{ClassCode, Library};
use super::*;

const OWNED: &str = "CODE_OWNED_ROWS_UNSCOPED";

fn context() -> Context {
    Context {
        tables: vec![Table {
            table: "orders".to_owned(),
            primary_key: Some("order_no".to_owned()),
            ..Table::default()
        }],
        owned_tables: vec![OwnedTable { table: "orders".to_owned(), owner_column: "userId".to_owned() }],
        has_persons: true,
        ..Context::default()
    }
}

/// How the account keeps the names of its tables, and what its classes do for its APIs.
const CLASSES: [(&str, &str); 3] = [
    (
        "shop/Constants",
        "class Constants { place = { instance: 'sql', database: 'shop' }; tables = { orders: 'orders', shops: 'shops' }; ordersTable = 'orders'; }
export = new Constants();",
    ),
    (
        "shop/Orders",
        "import * as Constants from 'shop/Constants';
class Orders {
    async find(g: any, find: any) { return g.sys.db.query({ ...Constants.place, collection: Constants.tables.orders, find }); }
    async get(g: any, id: string) { return (await this.find(g, { _id: id }))[0]; }
    async byNumber(g: any, no: string) { return g.sys.db.getById({ ...Constants.place, collection: Constants.tables.orders, id: no }); }
    async update(g: any, id: string, updateData: any) { return g.sys.db.updateById({ ...Constants.place, collection: Constants.tables.orders, id, updateData }); }
    async add(g: any, saveData: any) { const [saved] = await g.sys.db.saveSingleOrMultiple({ ...Constants.place, collection: Constants.tables.orders, saveData }); return saved; }
    async free(g: any) { const token = crypto.randomUUID(); return (await this.find(g, { shareToken: token })).length === 0; }
}
export = new Orders();",
    ),
    (
        "shop/Access",
        "class Access {
    person(g: any) { const me = g.req.auth?.authAMDB; if (!me?._id) throw new Error('Please sign in.'); return me; }
    id(g: any): string { return String(this.person(g)._id); }
    isAdmin(g: any): boolean { return this.person(g).role === 'ADMIN'; }
    assertAdmin(g: any) { const me = this.person(g); if (me.role !== 'ADMIN') { g.res.statusCode = 403; throw new Error('No'); } return me; }
    assertStaff(g: any) { return this.assertAdmin(g); }
    assertMaybe(g: any, isStrict: boolean) { if (!isStrict) return; if (!this.isAdmin(g)) throw new Error('No'); }
    assertPaying(g: any) { if (this.person(g).plan === 'free') throw new Error('No'); }
    whom(g: any, asked?: any): string { if (this.isAdmin(g) && asked) return String(asked); return this.id(g); }
    assertOwner(g: any, row: any, column = 'userId') { const me = this.person(g); const owner = row ? row[column] : undefined; const isOwner = !!owner && String(owner?._id || owner) === String(me._id); if (!row || (me.role !== 'ADMIN' && !isOwner)) { throw new Error('No'); } return row; }
    isOwner(g: any, row: any): boolean { return !!row && (this.isAdmin(g) || String(row.userId) === this.id(g)); }
    look(g: any, row: any) { if (String(row.userId) !== this.id(g)) { g.logger.log('somebody else'); } }
}
export = new Access();",
    ),
];

/// What the scan says of an API of TypeScript : the rules, with their severities.
fn told(code: &str) -> Vec<(&'static str, &'static str)> {
    let context = context();
    let class = |(path, code): &(&'static str, &'static str)| ClassCode {
        name: path.rsplit('/').next().unwrap_or(path),
        path: (*path).to_owned(),
        family: Family::JavaScript,
        code,
    };
    let library = Library::of(CLASSES.iter().map(class).collect());
    let code = format!(
        "import * as Constants from 'shop/Constants';\nimport * as Orders from 'shop/Orders';\nimport * as Access from 'shop/Access';\n{code}\nmodule.exports = main;"
    );
    let unit = Unit {
        name: "api",
        code: &code,
        family: Family::JavaScript,
        role: Role::CustomApi,
        public: false,
        tests_only: false,
        checked: false,
    };
    Follow::new(&library, &context).scan(&unit).issues.iter().map(|issue| (issue.rule, issue.severity)).collect()
}

fn told_in(body: &str) -> Vec<(&'static str, &'static str)> {
    told(&format!("async function main(g: any) {{ {body} }}"))
}

const ALL: &str = "return Orders.find(g, { open: true });";

#[test]
fn a_table_is_known_by_every_name_a_code_gives_it() {
    for table in ["'orders'", "Constants.ordersTable", "Constants.tables.orders"] {
        assert_eq!(
            told_in(&format!(
                "return g.sys.db.query({{ ...Constants.place, collection: {table}, find: {{ open: true }} }});"
            )),
            [(OWNED, "HIGH")],
            "{table}"
        );
    }
    // Another key of the same object is another table.
    assert_eq!(
        told_in(
            "return g.sys.db.query({ ...Constants.place, collection: Constants.tables.shops, find: { open: true } });"
        ),
        []
    );
}

#[test]
fn who_has_a_right_reaches_every_row() {
    for guard in [
        "Access.assertAdmin(g);",
        "await Access.assertStaff(g);",
        "if (!Access.isAdmin(g)) throw new Error('No');",
        "if (!Access.isAdmin(g)) { g.res.statusCode = 403; return { ok: false }; }",
        "const isAdmin = Access.isAdmin(g); if (!isAdmin) return null;",
        "if (g.req.auth.authAMDB.role !== 'admin') throw new Error('No');",
        "if (g.req.auth.authAMDB.userType !== EUserType.ROOT) throw new Error('No');",
        "const { role } = g.req.auth.authAMDB; if (!['admin', 'staff'].includes(role)) throw new Error('No');",
        "if (!g.req.auth.authAMDB.isAdmin) throw new Error('No');",
        "if (!g.req.auth.authAMDB.hasRole('admin')) throw new Error('No');",
        "if (!g.req.body.shop || !Access.isAdmin(g)) throw new Error('No');",
    ] {
        assert_eq!(told_in(&format!("{guard} {ALL}")), [], "{guard}");
    }
    assert_eq!(told_in("if (Access.isAdmin(g)) { return Orders.find(g, { open: true }); } return [];"), []);
    assert_eq!(told_in("return Access.isAdmin(g) ? Orders.find(g, { open: true }) : [];"), []);
}

#[test]
fn what_looks_like_a_right_opens_nothing() {
    for (guard, severity) in [
        ("", "HIGH"),
        // Whoever is signed in.
        ("Access.person(g);", "HIGH"),
        ("if (!g.req.auth.authAMDB) throw new Error('No');", "HIGH"),
        // Every customer, or everybody but a few.
        ("if (g.req.auth.authAMDB.role !== 'customer') throw new Error('No');", "MEDIUM"),
        ("if (['admin', 'customer'].includes(g.req.auth.authAMDB.role)) { g.logger.log('x'); }", "MEDIUM"),
        ("if (!['admin', 'customer'].includes(g.req.auth.authAMDB.role)) throw new Error('No');", "MEDIUM"),
        ("if (g.req.auth.authAMDB.status === 'BLOCKED') throw new Error('No');", "MEDIUM"),
        ("Access.assertPaying(g);", "MEDIUM"),
        // The right refuses nobody.
        ("if (!Access.isAdmin(g)) { g.logger.log('no admin'); }", "MEDIUM"),
        ("if (Access.isAdmin(g)) { g.logger.log('an admin'); }", "MEDIUM"),
        ("if (Access.isAdmin(g)) throw new Error('No admin here');", "MEDIUM"),
        ("if (!Access.isAdmin(g) && !g.req.body.force) throw new Error('No');", "MEDIUM"),
        // A method which does not always refuse.
        ("Access.assertMaybe(g, g.req.body.strict);", "MEDIUM"),
    ] {
        assert_eq!(told_in(&format!("{guard} {ALL}")), [(OWNED, severity)], "{guard}");
    }
    // The other branch, and before the check.
    assert_eq!(
        told_in("if (Access.isAdmin(g)) { return []; } else { return Orders.find(g, { open: true }); }"),
        [(OWNED, "MEDIUM")]
    );
    assert_eq!(
        told_in("const all = await Orders.find(g, { open: true }); Access.assertAdmin(g); return all;"),
        [(OWNED, "MEDIUM")]
    );
}

#[test]
fn a_filter_with_the_person_keeps_to_their_rows() {
    for body in [
        "return Orders.find(g, { userId: Access.id(g) });",
        "const userId = Access.id(g); return Orders.find(g, { userId, open: true });",
        "const find = { userId: Access.id(g), open: true }; return Orders.find(g, find);",
        // Whom a right lets the person name.
        "return Orders.find(g, { userId: Access.whom(g, g.req.body.userId) });",
        "const userId = Access.isAdmin(g) ? g.req.body.userId : Access.id(g); return Orders.find(g, { userId });",
        "let userId = Access.id(g); if (Access.isAdmin(g) && g.req.body.userId) userId = g.req.body.userId; return Orders.find(g, { userId });",
        // A row of the person leads to others of theirs.
        "const [shop] = await g.sys.db.query({ ...Constants.place, collection: 'shops', find: { ownerId: Access.id(g) } }); return Orders.find(g, { shopId: shop._id });",
    ] {
        assert_eq!(told_in(body), [], "{body}");
    }
    for body in [
        // The variable is called like the column, and the column is given something else.
        "const userId = Access.id(g); g.logger.log(userId); return Orders.find(g, { userId: g.req.body.userId });",
        "const userId = Access.id(g); const shop = await g.sys.db.getById({ ...Constants.place, collection: 'shops', id: g.req.body.shop }); g.logger.log(userId); return Orders.find(g, { buyer: shop.userId });",
        // Changed after it was made.
        "const find: any = { userId: Access.id(g), open: true }; find.userId = g.req.body.userId; return Orders.find(g, find);",
        "let userId = Access.id(g); if (g.req.body.userId) userId = g.req.body.userId; return Orders.find(g, { userId });",
        "const userId = g.req.body.mine ? Access.id(g) : g.req.body.userId; return Orders.find(g, { userId });",
        // A row which was found by what the caller sent leads anywhere.
        "const shop = await g.sys.db.getById({ ...Constants.place, collection: 'shops', id: g.req.body.shop }); g.logger.log(Access.id(g)); return Orders.find(g, { shopId: shop._id });",
    ] {
        assert!(told_in(body).iter().any(|(rule, _)| *rule == OWNED), "{body}");
    }
}

#[test]
fn a_row_which_is_asked_for_its_owner_is_the_persons() {
    let change = "return Orders.update(g, order._id, { note: 'x' });";
    let by_id = "return Orders.update(g, g.req.body.id, { note: 'x' });";
    let read = "const order = await Orders.get(g, String(g.req.body.id));";
    for check in [
        "Access.assertOwner(g, order);",
        "if (!order || String(order.userId) !== Access.id(g)) throw new Error('No');",
        "if (order.userId !== Access.id(g) && !Access.isAdmin(g)) return null;",
        "if (!Access.isOwner(g, order)) throw new Error('No');",
        "const isMine = !!order && (Access.isAdmin(g) || order.userId === Access.id(g)); if (!isMine) { throw new Error('No'); }",
        "if (!order.userId.equals(Access.id(g))) throw new Error('No');",
    ] {
        assert_eq!(told_in(&format!("{read} {check} {change}")), [], "{check}");
        // With the id the caller sent : it is the id of this row.
        assert_eq!(told_in(&format!("{read} {check} {by_id}")), [], "{check} by the id");
    }
    assert_eq!(
        told_in(
            "const order = Access.assertOwner(g, await Orders.get(g, String(g.req.body.id))); return Orders.update(g, order._id, { note: 'x' });"
        ),
        []
    );
    assert_eq!(
        told_in(
            "const { id } = g.req.body; const order = await Orders.byNumber(g, id); if (order.userId !== Access.id(g)) throw new Error('No'); return Orders.update(g, id, { note: 'x' });"
        ),
        []
    );
    // Each row of a list.
    let list = "const ids = g.req.body.ids; const orders = await g.sys.db.query({ ...Constants.place, collection: 'orders', find: { _id: { $in: ids } } });";
    for check in [
        "for (const order of orders) Access.assertOwner(g, order);",
        "for (const order of orders) { if (order.userId !== Access.id(g)) throw new Error('No'); }",
        "if (!orders.every((order: any) => order.userId === Access.id(g))) throw new Error('No');",
        "if (orders.some((order: any) => order.userId !== Access.id(g))) throw new Error('No');",
    ] {
        assert_eq!(
            told_in(&format!("{list} {check} return Orders.update(g, orders[0]._id, {{ note: 'x' }});")),
            [],
            "{check}"
        );
    }
    let mine = "const mine = orders.filter((order: any) => order.userId === Access.id(g));";
    let found = told_in(&format!("{list} {mine} return Orders.update(g, mine[0]._id, {{ note: 'x' }});"));
    assert!(found.len() <= 1, "the read alone : {found:?}");
}

#[test]
fn an_owner_who_is_asked_for_and_not_held_to_opens_the_row() {
    let read = "const order = await Orders.get(g, String(g.req.body.id));";
    let change = "return Orders.update(g, order._id, { note: 'x' });";
    for check in [
        "g.logger.log(Access.id(g));",
        "if (order.userId !== Access.id(g)) { g.logger.log('somebody else'); }",
        "Access.look(g, order);",
        "if (order.userId !== Access.id(g) && !g.req.body.force) throw new Error('No');",
        "if (order.userId === Access.id(g)) { g.logger.log('mine'); }",
        "if (order.status !== g.req.auth.authAMDB.status) throw new Error('No');",
        "Access.isOwner(g, order);",
    ] {
        let found = told_in(&format!("{read} {check} {change}"));
        assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{check} : {found:?}");
    }
    // Another row than the one which was asked for.
    let checked = "const order = await Orders.get(g, String(g.req.body.id)); Access.assertOwner(g, order);";
    for other in [
        "return Orders.update(g, g.req.body.other, { note: 'x' });",
        "return Orders.find(g, { open: true });",
        "const other = await Orders.get(g, String(g.req.body.other)); return other;",
    ] {
        let found = told_in(&format!("{checked} {other}"));
        assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{other} : {found:?}");
    }
    // One row of a list says nothing of the others, nor does a round which is left.
    let list = "const orders = await g.sys.db.query({ ...Constants.place, collection: 'orders', find: { _id: { $in: g.req.body.ids } } });";
    for check in [
        "if (!orders.some((order: any) => order.userId === Access.id(g))) throw new Error('No');",
        "for (const order of orders) { if (order.userId !== Access.id(g)) continue; g.logger.log('mine'); }",
    ] {
        let found = told_in(&format!("{list} {check} return Orders.update(g, orders[1]._id, {{ note: 'x' }});"));
        assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{check} : {found:?}");
    }
}

#[test]
fn a_new_row_and_what_hangs_on_it_belong_to_nobody_else() {
    for body in [
        "return Orders.add(g, { name: 'x', userId: Access.id(g) });",
        // Written for somebody the code found itself : a save reaches no other row.
        "const [shop] = await g.sys.db.query({ ...Constants.place, collection: 'shops', find: { open: true } }); return Orders.add(g, { userId: shop.ownerId });",
        "const saved = await Orders.add(g, { name: 'x' }); return Orders.update(g, String(saved._id), { note: 'x' });",
        "const saved = await Orders.add(g, { name: 'x' }); return Orders.find(g, { parentId: saved._id });",
        // Whether a secret the code drew is free.
        "return Orders.free(g);",
    ] {
        assert_eq!(told_in(body), [], "{body}");
    }
}

#[test]
fn the_functions_of_the_code_itself_say_what_they_give_and_get() {
    let allowed = "async function allowed(g: any, body: any) { const order = await Orders.get(g, String(body.id)); return { order: Access.assertOwner(g, order), at: 1 }; }";
    assert_eq!(
        told(&format!(
            "{allowed}\nasync function main(g: any) {{ const {{ order }} = await allowed(g, g.req.body); return Orders.update(g, order._id, {{ note: 'x' }}); }}"
        )),
        []
    );
    assert_eq!(
        told(
            "async function mine(g: any, me: string) { return Orders.find(g, { userId: me }); }\nasync function main(g: any) { return mine(g, Access.id(g)); }"
        ),
        []
    );
    // One which only looks it up.
    let found = told(
        "async function look(g: any, body: any) { const order = await Orders.get(g, String(body.id)); return { order, at: 1 }; }\nasync function main(g: any) { const { order } = await look(g, g.req.body); g.logger.log(Access.id(g)); return Orders.update(g, order._id, { note: 'x' }); }",
    );
    assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{found:?}");
}

/// A filter of the call itself, and the same one through a class : both have to be told or both not.
fn told_both_ways(before: &str, find: &str) -> [Vec<(&'static str, &'static str)>; 2] {
    [
        told_in(&format!("{before} return Orders.find(g, {find});")),
        told_in(&format!(
            "{before} return g.sys.db.query({{ ...Constants.place, collection: 'orders', find: {find} }});"
        )),
    ]
}

#[test]
fn a_filter_which_loses_the_person_when_the_caller_wants_it_is_told() {
    for (before, find) in [
        ("let userId = Access.id(g); if (g.req.body.userId) userId = g.req.body.userId;", "{ userId }"),
        ("let userId = g.req.body.userId; if (!userId) userId = Access.id(g);", "{ userId }"),
        ("const userId = g.req.body.mine ? Access.id(g) : g.req.body.userId;", "{ userId }"),
        ("const userId = g.req.body.userId || Access.id(g);", "{ userId }"),
        ("", "{ userId: g.req.body.userId || Access.id(g) }"),
        ("", "{ userId: String(g.req.body.userId ?? g.req.auth.authAMDB._id) }"),
        ("const { userId = Access.id(g) } = g.req.body;", "{ userId }"),
        ("const find: any = {}; if (g.req.body.mine) find.userId = Access.id(g);", "find"),
        ("const find: any = { userId: Access.id(g), open: true }; find.userId = g.req.body.userId;", "find"),
        ("let find: any = { userId: Access.id(g), open: true }; if (g.req.body.all) find = { open: true };", "find"),
        ("", "g.req.body.all ? {} : { userId: Access.id(g) }"),
        ("", "{ open: true, ...(g.req.body.mine ? { userId: Access.id(g) } : {}) }"),
        ("", "{ open: true, ...(g.req.body.mine && { userId: Access.id(g) }) }"),
    ] {
        for found in told_both_ways(before, find) {
            assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{before} {find} : {found:?}");
        }
    }
    // Who changed a row is written into it. That says nothing of whose it is.
    let found = told_in(
        "return g.sys.db.updateById({ ...Constants.place, collection: 'orders', id: g.req.body.id, updateData: { note: 'x', changedBy: Access.id(g) } });",
    );
    assert_eq!(found, [(OWNED, "HIGH")]);
}

#[test]
fn a_filter_without_the_person_for_who_may_see_all_is_as_it_is_meant_to_be() {
    for (before, find) in [
        ("const userId = Access.isAdmin(g) ? g.req.body.userId : Access.id(g);", "{ userId }"),
        ("const find: any = {}; if (!Access.isAdmin(g)) find.userId = Access.id(g);", "find"),
        (
            "const isAdmin = Access.isAdmin(g); const find: any = {}; if (g.req.body.mine || !isAdmin) find.userId = Access.id(g);",
            "find",
        ),
        (
            "const find: any = {}; if (Access.isAdmin(g)) { if (g.req.body.userId) find.userId = String(g.req.body.userId); } else { find.userId = Access.id(g); }",
            "find",
        ),
        (
            "const find: any = { userId: Access.id(g) }; if (Access.isAdmin(g) && g.req.body.userId) find.userId = g.req.body.userId;",
            "find",
        ),
        // Asked for afterwards.
        (
            "const userId = g.req.body.userId || Access.id(g); if (userId !== Access.id(g) && !Access.isAdmin(g)) throw new Error('No');",
            "{ userId }",
        ),
        // By what the person is, not by what they send.
        (
            "const find: any = { open: true }; if (g.req.auth.authAMDB.role === 'driver') find.driverId = Access.id(g); else find.userId = Access.id(g);",
            "find",
        ),
        // What else the filter asks for is up to the caller.
        ("const find: any = {}; if (g.req.body.open) find.open = true; find.userId = Access.id(g);", "find"),
        ("const find: any = { userId: Access.id(g) }; if (g.req.body.open) find.open = g.req.body.open;", "find"),
        (
            "let find: any = { userId: Access.id(g) }; if (g.req.body.shop) { find = { shop: g.req.body.shop, userId: Access.id(g) }; }",
            "find",
        ),
        ("const find = { ...(g.req.body.open ? { open: true } : {}), userId: Access.id(g) };", "find"),
        (
            "const and: any[] = [{ userId: Access.id(g) }]; if (g.req.body.open) and.push({ open: true });",
            "{ $and: and }",
        ),
    ] {
        for found in told_both_ways(before, find) {
            assert_eq!(found, [], "{before} {find}");
        }
    }
}

#[test]
fn one_row_which_was_asked_for_says_nothing_of_the_others() {
    let list = "const orders = await g.sys.db.query({ ...Constants.place, collection: 'orders', find: { _id: { $in: g.req.body.ids } } });";
    let first = "if (orders[0].userId !== Access.id(g)) throw new Error('No');";
    for body in [
        format!("{list} {first} return orders;"),
        format!("{list} {first} for (const order of orders) {{ await Orders.update(g, order._id, {{ note: 'x' }}); }}"),
        format!("{list} {first} return Orders.update(g, orders[1]._id, {{ note: 'x' }});"),
        format!(
            "{list} const [order] = orders; if (order.userId !== Access.id(g)) throw new Error('No'); return g.sys.db.updateMany({{ ...Constants.place, collection: 'orders', find: {{ _id: {{ $in: g.req.body.ids }} }}, updateData: {{ note: 'x' }} }});"
        ),
        format!(
            "{list} const some = orders.slice(1); for (const order of some) {{ if (order.userId !== Access.id(g)) throw new Error('No'); }} return Orders.update(g, orders[0]._id, {{ note: 'x' }});"
        ),
        // Neither ends the code around it.
        format!(
            "{list} orders.forEach((order) => {{ if (order.userId !== Access.id(g)) return; }}); return Orders.update(g, orders[0]._id, {{ note: 'x' }});"
        ),
        format!(
            "{list} orders.forEach(async (order) => {{ if (order.userId !== Access.id(g)) throw new Error('No'); }}); return Orders.update(g, orders[0]._id, {{ note: 'x' }});"
        ),
    ] {
        let found = told_in(&body);
        assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{body} : {found:?}");
    }
    for body in [
        format!("{list} {first} return Orders.update(g, orders[0]._id, {{ note: 'x' }});"),
        format!("{list} const order = orders[0]; if (order.userId !== Access.id(g)) throw new Error('No'); return order;"),
        format!("{list} orders.forEach((order) => {{ if (order.userId !== Access.id(g)) throw new Error('No'); }}); return Orders.update(g, orders[1]._id, {{ note: 'x' }});"),
        format!("{list} await Promise.all(orders.map(async (order) => {{ if (order.userId !== Access.id(g)) throw new Error('No'); }})); return orders;"),
        // There is one at most.
        "const orders = await Orders.find(g, { _id: g.req.body.id }); if (!orders.length || orders[0].userId !== Access.id(g)) throw new Error('No'); return orders;".to_owned(),
    ] {
        assert_eq!(told_in(&body), [], "{body}");
    }
}

#[test]
fn a_list_of_objects_is_known_key_by_key() {
    let checked = "const checked = []; for (const item of g.req.body.items) { const order = await Orders.get(g, String(item.id)); Access.assertOwner(g, order); checked.push({ order, months: item.months, asked: item.id }); }";
    for body in [
        "for (const one of checked) await Orders.update(g, one.order._id, { note: one.months });",
        "const lines = checked.map(({ order, months }) => { return { id: String(order._id), months }; }); for (const line of lines) await Orders.update(g, line.id, { note: 'x' });",
        "const lines = checked.map((one) => ({ id: String(one.order._id), months: one.months })); await Orders.update(g, lines[0].id, { note: 'x' });",
        "const { order } = checked[0]; await Orders.update(g, order._id, { note: 'x' });",
    ] {
        assert_eq!(told_in(&format!("{checked} {body}")), [], "{body}");
    }
    for body in [
        "for (const one of checked) await Orders.update(g, one.months, { note: 'x' });",
        "const lines = checked.map(({ order, months }) => { return { id: months, months }; }); for (const line of lines) await Orders.update(g, line.id, { note: 'x' });",
        "const { months } = checked[0]; await Orders.update(g, months, { note: 'x' });",
        "checked.push({ order: await Orders.get(g, g.req.body.id), months: 5 }); for (const one of checked) await Orders.update(g, one.order._id, { note: 'x' });",
    ] {
        let found = told_in(&format!("{checked} {body}"));
        assert!(found.iter().any(|(rule, _)| *rule == OWNED), "{body} : {found:?}");
    }
    // The id which was asked for, and another part of the same thing.
    let of_each = |id: &str| {
        format!(
            "for (const item of g.req.body.items) {{ const order = await Orders.get(g, String(item.id)); Access.assertOwner(g, order); await Orders.update(g, {id}, {{ note: 'x' }}); }}"
        )
    };
    assert_eq!(told_in(&of_each("item.id")), []);
    assert_eq!(told_in(&of_each("item.other")), [(OWNED, "MEDIUM")]);
}

#[test]
fn a_name_says_nothing_of_a_key_a_property_or_another_name_like_it() {
    let filter = |before: &str, find: &str| {
        told_in(&format!(
            "{before} return g.sys.db.query({{ ...Constants.place, collection: 'orders', find: {find} }});"
        ))
    };
    // The variable is called like the column, like a property, like the one of another function and of another block.
    assert_eq!(
        filter("const userId = Access.id(g); g.logger.log(String(userId).length);", "{ userId: g.req.body.id }"),
        [(OWNED, "HIGH")]
    );
    assert_eq!(
        filter("const id = Access.id(g); g.logger.log(String(id).length);", "{ buyer: g.req.body.id }"),
        [(OWNED, "HIGH")]
    );
    let two = "async function mine(g: any) { const id = Access.id(g); return Orders.find(g, { userId: id }); }
async function main(g: any) { if (g.req.body.mine) return mine(g); const id = g.req.body.id; return Orders.find(g, { userId: id }); }";
    assert_eq!(told(two), [(OWNED, "HIGH")]);
    let blocks = "if (g.req.body.mine) { const id = Access.id(g); return Orders.find(g, { userId: id }); } else { const id = g.req.body.id; return Orders.find(g, { userId: id }); }";
    assert_eq!(told_in(blocks), [(OWNED, "HIGH")]);
    // A variable of the file is one and the same in all of them.
    let shared = "let userId = '';
function prepare(g: any) { userId = g.req.body.userId; }
async function main(g: any) { prepare(g); return g.sys.db.query({ ...Constants.place, collection: 'orders', find: { userId } }); }";
    assert_eq!(told(shared), [(OWNED, "HIGH")]);
}

#[test]
fn a_code_which_ends_anywhere_is_read() {
    let codes: [(Family, &str); 1] = [(
        Family::JavaScript,
        "async function main(g: any) { const { a, b: [c] } = g.req.body; for (const row of rows) { if (!isIt(row) && row.userId !== me) throw new Error(`x ${row.id}`); } return g.sys.db.query({ find: { ...a, id: c ? 1 : 2 } }).map((x) => ({ y: x[0] })); }",
    )];
    let library = Library::of(Vec::new());
    let context = context();
    for (family, code) in codes {
        for end in (0..=code.len()).filter(|end| code.is_char_boundary(*end)) {
            let unit = Unit {
                name: "api",
                code: &code[..end],
                family,
                role: Role::CustomApi,
                public: true,
                tests_only: false,
                checked: false,
            };
            let _ = Follow::new(&library, &context).scan(&unit);
        }
    }
    // The classes it calls as well.
    let api = "import * as Orders from 'shop/Orders';\nimport * as Access from 'shop/Access';\nasync function main(g: any) { const order = await Orders.get(g, g.req.body.id); Access.assertOwner(g, order); return Orders.find(g, { userId: Access.whom(g, g.req.body.userId) }); }\nmodule.exports = main;";
    for (path, code) in &CLASSES[1..] {
        for end in (0..=code.len()).step_by(3) {
            let class = |(other, whole): &(&'static str, &'static str)| ClassCode {
                name: other.rsplit('/').next().unwrap_or(other),
                path: (*other).to_owned(),
                family: Family::JavaScript,
                code: if other == path { &code[..end] } else { whole },
            };
            let library = Library::of(CLASSES.iter().map(class).collect());
            let unit = Unit {
                name: "api",
                code: api,
                family: Family::JavaScript,
                role: Role::CustomApi,
                public: false,
                tests_only: false,
                checked: false,
            };
            let follow = Follow::new(&library, &context);
            let _ = follow.scan(&unit);
            for at in 0..CLASSES.len() {
                let _ = follow.scan_class(at, false);
            }
        }
    }
}
