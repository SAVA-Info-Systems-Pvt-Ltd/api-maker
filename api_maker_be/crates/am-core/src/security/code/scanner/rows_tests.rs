//! Which rows a code reaches, and what becomes of them : the cases stand in `cases/`, each hole beside the codes which look like
//! it and are right. What is right today and told tomorrow is a finding nobody can fix ; a hole which goes quiet is worse.

use super::super::library::{ClassCode, Library};
use super::*;

/// How the account keeps the names of its tables, and what its classes do for its APIs.
const CLASSES: [(&str, &str); 9] = [
    (
        "shop/Constants",
        "class Constants { shop = { instance: 'sql', database: 'shop' }; col = { accounts: 'accounts', orders: 'orders', shops: 'shops', users: 'users' };
    shopsPlace = { instance: 'sql', database: 'shop', collection: 'shops' }; usersPlace = { instance: 'sql', database: 'shop', collection: 'users', select: '_id,name' }; }
export = new Constants();",
    ),
    (
        "shop/Access",
        "import * as Shops from 'shop/Shops';
import * as Orders from 'shop/Orders';
class Access {
    person(g: any) { const me = g.req.auth?.authAMDB; if (!me?._id) throw new Error('Please sign in.'); return me; }
    id(g: any): string { return String(this.person(g)._id); }
    assertOwner(g: any, row: any) { if (!row || String(row.userId) !== this.id(g)) { g.res.statusCode = 404; throw new Error('No'); } }
    isRoot(g: any): boolean { return this.person(g).userType === 'ROOT'; }
    assertRoot(g: any) { if (this.person(g).userType !== 'ROOT') throw new Error('No'); }
    key(value: any, name: string): string { const text = String(value || ''); if (!/^[a-f0-9]{24}$/.test(text)) throw new Error('The id of the ' + name + ' is wrong.'); return text; }
    async look(g: any, id: any) {
        const me = this.person(g);
        const shop = await Shops.get(g, this.key(id, 'shop'));
        const isTheirs = !!shop && (me.isRoot || shop.userId === String(me._id));
        if (!isTheirs) { g.res.statusCode = 404; throw new Error('This shop does not exist.'); }
        return { me, shop };
    }
    async shop(g: any, id: any, right: string) { const allowed = await this.look(g, id); this.assert(g, allowed.me, right); return allowed; }
    assert(g: any, me: any, right: string) { if (!me.rights?.includes(right)) throw new Error('No'); }
    async glance(g: any, id: any) { const shop = await Shops.get(g, this.key(id, 'shop')); g.logger.log(shop.name); return { shop }; }
    async order(g: any, id: any, right: string) {
        const order = await Orders.get(g, this.key(id, 'order'));
        if (!order) throw new Error('This order does not exist.');
        return { ...await this.shop(g, order.shopId, right), order };
    }
    async orderBadly(g: any, id: any) {
        const order = await Orders.get(g, this.key(id, 'order'));
        if (!order) throw new Error('This order does not exist.');
        return { ...await this.glance(g, order.shopId), order };
    }
}
export = new Access();",
    ),
    // Methods which leave without an id, each by another way to ask for it.
    (
        "shop/Care",
        "import * as Orders from 'shop/Orders';
import * as Constants from 'shop/Constants';
class Care {
    async ofShop(g: any, shopId: any) { return Orders.find(g, { shopId, isOpen: true }); }
    async open(g: any, shop: any) { return this.ofShop(g, shop._id); }
    async guarded(g: any, shop: any) { if (!shop._id) return undefined; return this.ofShop(g, shop._id); }
    async twice(g: any, shop: any, nodes: any[]) { if (!shop._id || !nodes.length) return undefined; return this.ofShop(g, shop._id); }
    async both(g: any, shop: any, nodes: any[]) { if (!shop._id && !nodes.length) return undefined; return this.ofShop(g, shop._id); }
    async inside(g: any, shop: any) { if (shop._id) { return this.ofShop(g, shop._id); } return []; }
    async insideOnly(g: any, shop: any) { let rows: any[] = []; if (shop._id) rows = await this.ofShop(g, shop._id); return rows; }
    async throwing(g: any, shop: any) { if (!shop._id) throw new Error('No'); return this.ofShop(g, shop._id); }
    async wrongWay(g: any, shop: any) { if (shop._id) return undefined; return this.ofShop(g, shop._id); }
    async byKey(g: any, id?: any) { if (!id) return undefined; return this.ofShop(g, id); }
    async byKeyNull(g: any, id: any) { if (id == null) return undefined; return this.ofShop(g, id); }
    async byKeyStrict(g: any, id: any) { if (id === null) return undefined; return this.ofShop(g, id); }
    async byKeyUndefined(g: any, id: any) { if (id === undefined) return undefined; return this.ofShop(g, id); }
    async byType(g: any, id: any) { if (typeof id !== 'string') return undefined; return this.ofShop(g, id); }
    async byDefault(g: any, id: any = g.req.body.id) { if (!id) return undefined; return this.ofShop(g, id); }
    async choice(g: any, shop: any) { const rows = shop._id ? await this.ofShop(g, shop._id) : []; return rows; }
    async choiceOther(g: any, shop: any) { const rows = shop._id ? [] : await this.ofShop(g, shop.otherId); return rows; }
    async and(g: any, shop: any) { return shop._id && this.ofShop(g, shop._id); }
    async named(g: any, shop: any) { const id = shop._id; if (!id) return undefined; return this.ofShop(g, id); }
    async taken(g: any, { _id, region }: any) { if (!_id) return undefined; g.logger.log(region); return this.ofShop(g, _id); }
    async takenDefault(g: any, { _id = g.req.body.id }: any) { if (!_id) return undefined; return this.ofShop(g, _id); }
    async takenInside(g: any, shop: any) { const { _id, region } = shop; if (!_id) return undefined; g.logger.log(region); return this.ofShop(g, _id); }
    async flag(g: any, shop: any) { const isNew = !shop._id; if (isNew) return undefined; return this.ofShop(g, shop._id); }
    async orElse(g: any, shop: any) { const id = shop._id ?? (() => { throw new Error('No'); })(); return this.ofShop(g, id); }
    async setHere(g: any, shop: any) { shop._id = g.req.body.id; if (!shop._id) return undefined; return this.ofShop(g, shop._id); }
    async setLater(g: any, shop: any) { if (!shop._id) shop._id = g.req.body.id; return this.ofShop(g, shop._id); }
    async setElsewhere(g: any, shop: any) { await this.fill(g, shop); if (!shop._id) return undefined; return this.ofShop(g, shop._id); }
    async fill(g: any, shop: any) { shop._id = g.req.body.id; }
    async looksAt(g: any, shop: any) { await this.look(g, shop); if (!shop._id) return undefined; return this.ofShop(g, shop._id); }
    async look(g: any, shop: any) { g.logger.log(shop.region); }
    async deep(g: any, shop: any, nodes: any[]) { g.logger.log(shop.region); return this.deeper(g, shop, nodes); }
    async deeper(g: any, shop: any, nodes: any[]) { return nodes.length ? (await this.guarded(g, shop))?.map((one) => one.name) || [] : []; }
    async which(g: any, about: any) { const { shopId, orderId } = about; const which = [...(shopId ? [{ shopId }] : []), ...(orderId ? [{ _id: orderId }] : [])]; if (which.length) { return Orders.find(g, { $or: which }); } return []; }
    async whichAlways(g: any, about: any) { const { shopId } = about; const which = [{ isOpen: true }, ...(shopId ? [{ shopId }] : [])]; if (which.length) { return Orders.find(g, { $or: which }); } return []; }
    async loop(g: any, shop: any, nodes: any[]) { for (const node of nodes) { if (!shop._id) return undefined; g.logger.log(node); } return this.ofShop(g, shop._id); }
    async refused(g: any, shop: any) { if (!shop._id) this.refuse(g, 'No'); return this.ofShop(g, shop._id); }
    refuse(g: any, message: string): never { g.res.statusCode = 400; throw new Error(message); }
    async checked(g: any, shop: any) { this.assertThere(g, shop); return this.ofShop(g, shop._id); }
    assertThere(g: any, shop: any) { if (!shop?._id) throw new Error('No'); }
    async circle(g: any, about: any, at: number): Promise<any> { if (!about.id) return []; const more: any = { ...about, at }; if (at > 5) return this.circle(g, more, at - 1); return Orders.find(g, { shopId: more.id }); }
    async nested(g: any, about: any) { if (!about.shop?._id) return undefined; return this.ofShop(g, about.shop._id); }
    async status(g: any, shop: any) { if (shop.status !== 'OPEN') return undefined; return this.ofShop(g, shop._id); }
    async ownerOnly(g: any, shop: any) { if (shop._id && shop.userId !== String(g.req.auth.authAMDB._id)) throw new Error('No'); return this.ofShop(g, shop._id); }
    async all(g: any, options: any) { if (options.isMine) { return Orders.find(g, { userId: String(g.req.auth.authAMDB._id) }); } return Orders.find(g, { isOpen: true }); }
}
export = new Care();",
    ),
    (
        "shop/Shops",
        "import * as Constants from 'shop/Constants';
class Shops {
    private readonly place = { ...Constants.shop, collection: Constants.col.shops };
    current = '';
    async find(g: any, find: any, options: any = {}) { const rows = await g.sys.db.query({ ...this.place, find, sort: { createdAt: 1 }, limit: options.limit || 50 }); return rows.map((row) => ({ ...row, _id: String(row._id), userId: String(row.userId) })); }
    async get(g: any, id: string) { return (await this.find(g, { _id: id }, { limit: 1 }))[0]; }
    async update(g: any, id: string, changes: any) { await g.sys.db.updateById({ ...this.place, id, updateData: { ...changes, updatedAt: new Date() } }); }
    async count(g: any, find: any): Promise<number> { return Number(await g.sys.db.count({ ...this.place, find })); }
    async choose(g: any, id: string) { this.current = id; }
    async removeCurrent(g: any) { await g.sys.db.removeById({ ...this.place, id: this.current }); }
    async pair(g: any, a: string, b: string) { const shop = await this.get(g, a); if (!shop || shop.userId !== String(g.req.auth.authAMDB._id)) throw new Error('No'); return this.get(g, b); }
    async known(g: any) { const key = await g.sys.system.getSecret('payments.key'); const setUp = { url: 'https://a.b', isOn: true }; return { key, setUp: setUp.isOn && key ? setUp : undefined }; }
    async isFree(g: any, name: string): Promise<boolean> { return !(await this.find(g, { nameKey: name }, { limit: 1 })).length; }
    async save(g: any, shop: any, changes: any) { await g.sys.db.updateById({ ...this.place, id: shop._id, updateData: changes }); }
    async withLock(g: any, id: string, work: any) { const lock = await g.sys.system.getLock({ name: 'shop-' + id }); try { const shop = await this.get(g, id); if (!shop) throw new Error('No'); return await work(shop); } finally { await g.sys.system.releaseLock(lock); } }
    async wish(g: any, id: string, change: any) { await this.withLock(g, id, async (shop) => { if (!shop.isOpen) throw new Error('No'); await this.save(g, shop, { nextRunAt: new Date(), ...await change(shop) }); }); }
    refuse(g: any, statusCode: number, message: string): never { g.res.statusCode = statusCode; throw new Error(message); }
    async ofKey(g: any) { const key = String(g.req.headers['x-api-key'] || ''); if (!/^k_[a-z]{40}$/.test(key)) this.refuse(g, 401, 'Please send your key.'); const [shop] = await this.find(g, { apiKeyHash: this.hash(key) }, { limit: 1 }); if (!shop?.isOpen || shop.status === 'GONE') this.refuse(g, 401, 'This key does not work.'); return shop; }
    hash(text: string) { return crypto.createHash('sha256').update(text).digest('hex'); }
}
export = new Shops();",
    ),
    (
        "shop/Orders",
        "import * as Constants from 'shop/Constants';
class Orders {
    private readonly place = { ...Constants.shop, collection: Constants.col.orders };
    async find(g: any, find: any, limit = 200) { return g.sys.db.query({ ...this.place, find, limit }); }
    async get(g: any, id: string) { return (await this.find(g, { _id: id }, 1))[0]; }
    async update(g: any, id: string, changes: any) { await g.sys.db.updateById({ ...this.place, id, updateData: changes }); }
    async ofShop(g: any, about: any) { return this.find(g, { shopId: about.shopId }); }
    async ofPerson(g: any, about: any) { return this.find(g, { userId: about.userId }); }
    async add(g: any, saveData: any) { const [saved] = await g.sys.db.saveSingleOrMultiple({ ...this.place, saveData }); return saved; }
}
export = new Orders();",
    ),
    (
        "shop/Hooks",
        "import * as Constants from 'shop/Constants';
class Hooks {
    private readonly place = { ...Constants.shop, collection: 'hooks' };
    async find(g: any, find: any) { return g.sys.db.query({ ...this.place, find }); }
    async get(g: any, id: string) { return (await this.find(g, { _id: id }))[0]; }
    async each(g: any, work: (hook: any) => Promise<void>) { for (const hook of await this.find(g, { isOpen: true })) await work(hook); }
    async eachOf(g: any, find: any, work: (hook: any) => Promise<void>) { const rows = await this.find(g, find); await Promise.all(rows.map(async (row) => { await work({ ...row, at: 1 }); })); }
}
export = new Hooks();",
    ),
    (
        "shop/Buckets",
        "import * as Constants from 'shop/Constants';
import * as OwnKey from 'shop/OwnKey';
import * as Sender from 'shop/Sender';
class Buckets {
    private readonly place = { ...Constants.shop, collection: 'buckets' };
    async find(g: any, find: any) { return g.sys.db.query({ ...this.place, find }); }
    async get(g: any, id: string) { return (await this.find(g, { _id: id }))[0]; }
    async withLock<R>(g: any, id: string, work: (bucket: any) => Promise<R>): Promise<R> { const lock = await g.sys.system.getLock({ name: 'bucket-' + id }); try { const bucket = await this.get(g, id); if (!bucket) throw new Error('No'); return await work(bucket); } finally { await g.sys.system.releaseLock(lock); } }
    async locked<R>(g: any, id: string, job: (bucket: any) => Promise<R>): Promise<R> { return this.withLock(g, String(id), job); }
    async run(g: any, id: string) { return this.withLock(g, id, async (bucket) => { if (!bucket.isOpen) return bucket; try { await this.takeAway(g, bucket, 5); } catch (e) { g.logger.log(e.message); } return bucket; }); }
    private async takeAway(g: any, bucket: any, most: number): Promise<void> { if (bucket.endpoint) { const { isEmpty } = await OwnKey.use(g, bucket, async (to) => { await Sender.call(g, to); return { isEmpty: most > 1 }; }); g.logger.log(isEmpty); } }
}
export = new Buckets();",
    ),
    (
        "shop/OwnKey",
        "class OwnKey {
    async ready(g: any, region: string) { return { accessKeyId: 'one-' + region, secretAccessKey: await g.sys.system.getSecret('storage.key') }; }
    async use<R>(g: any, bucket: any, work: (to: any) => Promise<R>): Promise<R> {
        const access = async (): Promise<any> => ({ endpoint: bucket.endpoint, region: bucket.region, bucket: bucket.bucket, ...await this.ready(g, bucket.region) });
        const first = await access();
        try { return await work(first); } catch (e) { if (e?.code !== 'InvalidAccessKeyId') throw e; return work(await access()); }
    }
}
export = new OwnKey();",
    ),
    (
        "shop/Sender",
        "class Sender {
    async send(g: any, hook: any) { return g.sys.system.callExternalApi({ url: hook.url, method: 'POST', body: { at: 1 } }); }
    async post(g: any, url: string, body: any) { return g.sys.system.callExternalApi({ url, method: 'POST', body }); }
    async postAll(g: any, options: any) { return g.sys.system.callExternalApi({ url: options.url, method: 'POST', body: options.body }); }
    async note(g: any, hook: any) { return g.sys.system.callExternalApi({ url: 'https://api.partner.com/hooks/' + hook.number, method: 'POST' }); }
    async safe(g: any, hook: any) { return g.sys.system.callExternalApi({ url: hook.url, method: 'POST', onlyPublicAddresses: true }); }
    async call(g: any, bucket: any) { const storage = { endpoint: bucket.endpoint, region: bucket.region }; const { url, headers } = this.sign(storage, 'x'); return g.sys.system.callExternalApi({ url, headers }); }
    sign(storage: any, key: string): { url: string, headers: any } { const { protocol, host, path } = this.placeOf(storage, key); return { url: `${protocol}//${host}${path}`, headers: {} }; }
    placeOf(storage: any, key: string) { const base = new URL(storage.endpoint ? (/^https?:/.test(storage.endpoint) ? storage.endpoint : `https://${storage.endpoint}`) : 'https://s3.amazonaws.com'); return { protocol: base.protocol, host: storage.isPathStyle ? base.host : `${storage.bucket}.${base.host}`, path: `/${key}` }; }
}
export = new Sender();",
    ),
];

fn context() -> Context {
    let owned = |table: &str| OwnedTable { table: table.to_owned(), owner_column: "userId".to_owned() };
    let table = |table: &&str| Table {
        table: (*table).to_owned(),
        credentials: vec!["mail_link".to_owned()],
        primary_key: Some("_id".to_owned()),
    };
    Context {
        tables: ["accounts", "buckets", "hooks", "orders", "shops", "users"].iter().map(table).collect(),
        owned_tables: vec![owned("accounts"), owned("orders"), owned("shops")],
        users_tables: vec![UsersTable { table: "users".to_owned(), password_column: "password".to_owned() }],
        has_persons: true,
        ..Context::default()
    }
}

fn scanned(code: &str, public: bool, library: &Library<'_>, context: &Context) -> Scanned {
    let family = Family::JavaScript;
    let unit = Unit { name: "api", code, family, role: Role::CustomApi, public, tests_only: false, checked: false };
    Follow::new(library, context).scan(&unit)
}

fn class((path, code): &(&'static str, &'static str)) -> ClassCode<'static> {
    let name = path.rsplit('/').next().unwrap_or(path);
    ClassCode { name, path: (*path).to_owned(), family: Family::JavaScript, code }
}

/// The code of a custom API which does this, with every class at hand.
fn code_of(body: &str) -> String {
    let imports: String = CLASSES
        .iter()
        .map(|(path, _)| format!("import * as {} from '{path}';\n", path.rsplit('/').next().unwrap_or(path)))
        .collect();
    format!("{imports}async function main(g: any) {{ {body} }}\nmodule.exports = main;")
}

/// What is said of a code, in short.
fn told(scanned: &Scanned) -> Vec<String> {
    scanned.issues.iter().map(|issue| format!("{} {} l{}", issue.rule, issue.severity, issue.line)).collect()
}

/// Reads the cases of a file, and gives how many there are.
fn assert_cases(file: &str, cases: &str) -> usize {
    let (library, context) = (Library::of(CLASSES.iter().map(class).collect()), context());
    let mut wrong: Vec<String> = Vec::new();
    let mut read = 0;
    for line in cases.lines() {
        let Some((wants, body)) = line.split_once(' ').filter(|(wants, _)| ["=", "!"].contains(wants)) else {
            continue;
        };
        read += 1;
        let (public, body) = body.strip_prefix("public : ").map_or((false, body), |body| (true, body));
        // (`me` is the person of the token, where a code speaks of them without a word on who that is.)
        let is_me = |word: &str| word == "me";
        let speaks_of_me = body.split(|letter: char| !(letter.is_alphanumeric() || letter == '_')).any(is_me);
        let me = if speaks_of_me && !body.contains("const me") {
            "const me = String(g.req.auth.authAMDB._id); "
        } else {
            ""
        };
        let scanned = scanned(&code_of(&format!("{me}{body}")), public, &library, &context);
        let mut found = told(&scanned);
        let check = &scanned.caller_check;
        found.extend(check.stored_key.iter().filter(|key| public && !key.refuses).map(|key| format!("open : {key:?}")));
        if (wants == "=") != found.is_empty() {
            wrong.push(format!("{line}\n    said : {found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {read} in {file} :\n{}", wrong.len(), wrong.join("\n"));
    read
}

#[test]
fn the_rows_a_code_reaches_and_what_becomes_of_them() {
    assert!(assert_cases("rows.txt", include_str!("cases/rows.txt")) > 200);
}

#[test]
fn an_object_holds_something_else_under_each_of_its_keys() {
    assert!(assert_cases("objects.txt", include_str!("cases/objects.txt")) > 250);
}

#[test]
fn a_code_which_leaves_without_a_value_does_nothing_without_it() {
    assert!(assert_cases("missing.txt", include_str!("cases/missing.txt")) > 70);
}

#[test]
fn a_text_and_a_list_hold_what_they_get_piece_by_piece() {
    assert!(assert_cases("texts.txt", include_str!("cases/texts.txt")) > 20);
}

/// The table an address stands in comes along, however the row gets to the call.
#[test]
fn an_address_out_of_a_table_is_told_with_its_table() {
    let (library, context) = (Library::of(CLASSES.iter().map(class).collect()), context());
    let mut wrong: Vec<String> = Vec::new();
    let mut read = 0;
    for line in include_str!("cases/addresses.txt").lines() {
        let Some((wanted, body)) = line.split_once(" | ") else { continue };
        read += 1;
        let found = places(&scanned(&code_of(body), false, &library, &context));
        if found != wanted {
            wrong.push(format!("{line}\n    said : {found}"));
        }
    }
    assert!(read > 30, "{read} cases");
    assert!(wrong.is_empty(), "{} of {read} :\n{}", wrong.len(), wrong.join("\n"));
    // A class which does all of it by itself is told once, and not again for each code which calls it.
    let follow = Follow::new(&library, &context);
    let of_the_class = |name: &str| CLASSES.iter().position(|(path, _)| path.ends_with(name)).expect("the class");
    assert_eq!(places(&follow.scan_class(of_the_class("/Buckets"), false)), "buckets.endpoint");
    assert_eq!(places(&follow.scan_class(of_the_class("/OwnKey"), false)), "nothing");
    let by_itself = code_of("return Buckets.run(g, g.req.body.id);");
    assert_eq!(places(&scanned(&by_itself, false, &library, &context)), "nothing");
}

/// The columns the addresses a code calls stand in.
fn places(scanned: &Scanned) -> String {
    let known = |part: &Option<String>| part.clone().unwrap_or_else(|| "?".to_owned());
    let place = |stored: &Stored| format!("{}.{}", known(&stored.table), known(&stored.column));
    let mut found: Vec<String> = scanned.issues.iter().filter_map(|issue| issue.stored.as_ref()).map(place).collect();
    found.dedup();
    if found.is_empty() { "nothing".to_owned() } else { found.join(", ") }
}

/// Names which hold each other, and objects in objects : the scan goes from one to the next, and has to come back. (The end of a
/// stack ends the server, nothing catches it.)
#[test]
fn a_scan_comes_back_from_names_in_a_circle_and_from_deep_objects() {
    let find = |find: &str| {
        format!("return await g.sys.db.query({{ ...Constants.shop, collection: 'orders', find: {find} }});")
    };
    let each = |many: usize, one: &dyn Fn(usize) -> String| (1..=many).map(one).collect::<Vec<_>>().join(" ");
    let in_a_row = each(120, &|at| format!("const a{at}: any = {{ ...a{}, k{at}: g.req.body.k{at} }};", at - 1));
    let twice = each(40, &|at| format!("const a{at}: any = {{ x: a{0}, y: a{0} }};", at - 1));
    let in_a_circle = each(40, &|_| "a = { ...b, k: c }; b = { ...c, k: a }; c = { ...a, k: b };".to_owned());
    let functions =
        each(40, &|at| format!("const f{at} = (x: any): any => ({{ ...f{}(x), k{at}: x.k{at} }});", (at % 40) + 1));
    // Each of them calls every other one, and hands on what it was handed.
    let calls = each(16, &|at| format!("f{at}(p);"));
    let all_to_all = each(16, &|at| format!("const f{at} = (p: any) => {{ {calls} p.x{at} = find; find = p; }};"));
    let (open, close) = ("{ a: ".repeat(400), " }".repeat(400));
    let codes = [
        (format!("const me = Access.id(g); const a0: any = {{ userId: me }}; {in_a_row} {}", find("a120")), false),
        (
            format!(
                "const me = Access.id(g); const a0: any = {{ userId: me }}; {twice} {}",
                find("{ userId: a40.x.y.x }")
            ),
            false,
        ),
        (
            format!("let a: any = {{}}, b: any = {{}}, c: any = {{}}; {in_a_circle} {}", find("{ userId: a.k.k.k }")),
            true,
        ),
        (format!("{functions} {}", find("{ userId: f1(g.req.body).k5 }")), true),
        (
            format!(
                "const me = Access.id(g); let find: any = {{ userId: g.req.body.userId }}; {all_to_all} f1(find); {}",
                find("{ userId: find.userId }")
            ),
            true,
        ),
        (format!("const about: any = {open}g.req.body.id{close}; {}", find("{ _id: about.a.a.a }")), true),
        (
            "const about: any = { id: g.req.body.id }; about.about = about; return Care.circle(g, about, 1);"
                .to_owned(),
            true,
        ),
    ];
    let scan = move || {
        let (library, context) = (Library::of(CLASSES.iter().map(class).collect()), context());
        for (code, has_a_hole) in codes {
            let found = told(&scanned(&code_of(&code), false, &library, &context));
            assert_eq!(found.is_empty(), !has_a_hole, "{found:?} : {}", code.chars().take(200).collect::<String>());
        }
    };
    let thread = std::thread::Builder::new().stack_size(crate::WORKER_STACK).spawn(scan).expect("a thread");
    assert!(thread.join().is_ok());
}
