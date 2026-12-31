//! Lean code leaves what the runner of a sandbox leaves : the same pieces of code run on the same requests by the
//! engine of this process ([`super::ran`]) and by `runner.js` in a real Node.js, and what they leave is compared,
//! value for value. A piece whose lean run is given up is no difference : it runs in its sandbox. A piece which
//! must be lean (the hooks this was made for) has to run here, and leave the same.
//!
//! On a machine without Node.js the tests do nothing.

use std::sync::Arc;
use std::time::Duration;

use am_sandbox::native::{Options, Runner};
use am_sandbox::{Called, Calls, Code, Job, Ran, Runtime as _, Runtimes, There};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use super::*;

const ADMIN: &str = "608ea15e890e0c4d20101a4d";

/// A runner of Node.js in a folder of its own. `None` on a machine without Node.js.
async fn runner() -> Option<(Runner, tempfile::TempDir)> {
    let node = am_sandbox::Node;
    let installed = std::process::Command::new(node.native_program())
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !installed {
        return None;
    }
    let folder = tempfile::tempdir().expect("a folder");
    let home = folder.path().join("runners");
    Runtimes::built_in().install(&home).expect("the files of the runner");
    let options = Options {
        temp: Some(folder.path().join("work")),
        working_folder: Some(folder.path().join("work")),
        ..Options::default()
    };
    Some((Runner::start(&node, &home, &options).await.expect("a runner"), folder))
}

/// Code which is given no `g.sys`, and whose logs somebody keeps or nobody does.
struct Without {
    keeps_logs: bool,
}

impl Calls for Without {
    fn call<'a>(&'a self, api: &'a str, _args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let error = doc! { "code": 500, "message": format!("g.sys.{api} is not available here.") };
            Called { outcome: Err(vec![Bson::Document(error)]), logs: Vec::new(), written: None }
        })
    }

    fn keeps_logs(&self) -> bool {
        self.keeps_logs
    }
}

/// Pieces of TypeScript, compiled as they are when they are saved : each as the hook of a run.
fn pieces(typescript: &[&str], keeps_on: bool) -> Vec<CodeToRun> {
    typescript
        .iter()
        .map(|typescript| {
            let compiled = am_tsc::to_javascript(typescript).expect("compiles");
            CodeToRun {
                code: Code {
                    api_category: "INSTANCES".to_owned(),
                    hash: Some(crate::code::hash_code(&format!("{ADMIN}{}", compiled.code))),
                    code: compiled.code.into(),
                    source_map: Some(compiled.map.into()),
                    kind: Some("pre_hook".to_owned()),
                    name: Some("checked".to_owned()),
                    source_file: None,
                    do_not_return_on_output: keeps_on,
                },
                ..CodeToRun::default()
            }
        })
        .collect()
}

/// `g.req` as the hook of a table is handed it, with what a test puts in its body and its query.
fn request(body: Bson, query: Bson) -> Document {
    doc! {
        "body": body,
        "params": { "apiPath": "shop", "instanceName": "mongodb", "collection": "customers", "dbEnvironment": "shop_db", "reqMethod": "GET", "noCycle": "true" },
        "query": query,
        "headers": {
            "host": "127.0.0.1:38246", "connection": "keep-alive", "accept": "*/*", "X-Tenant": "acme", "content-length": "12",
            "x-am-authorization": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJndWlkIjoiMDFNNE1CVzhHWEhYWTdBNDJNUlpUMVA5NjciLCJ1c2VybmFtZSI6ImJlbmNoQXBpVXNlciJ9.signature",
            "x-am-user-authorization": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJjdXN0b21lcl9pZCI6MiwiY291bnRyeSI6IkluZGlhIn0.signature",
        },
        "auth": { "authAMDB": { "customer_id": 2, "country": "India", "first_name": "NICK" } },
        "isApiRequestFromUser": true,
        "requestId": "01M4MBW8GXHXY7A42MRZT1P967",
        "reqInfo": { "apiCategory": "INSTANCES", "apiInfo": { "id": "SCHEMA_GET_ALL", "name": "Get all", "url": "/", "schemaType": "SCHEMA" }, "reqMethod": "GET", "url": "/api/schema/shop/mongodb/shop_db/customers" },
        "apiUser": { "_id": bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id"), "username": "apiUser", "groupNames": ["all"], "updatedAt": bson::DateTime::from_millis(1_577_934_245_678), "groupsDB": [{ "name": "all", "active": true }] },
        "postHooks": [],
        "stopExecutionOnReturn": true,
    }
}

/// What a case is run with.
struct Case {
    name: &'static str,
    typescript: Vec<&'static str>,
    req: Document,
    res: Document,
    quiet: bool,
    keeps_on: bool,
    /// The run must not be given up : this code is what lean runs were made for.
    lean: bool,
}

fn case(name: &'static str, typescript: &'static str, body: Bson, query: Bson) -> Case {
    Case {
        name,
        typescript: vec![typescript],
        req: request(body, query),
        res: doc! { "errors": [] },
        quiet: false,
        keeps_on: false,
        lean: true,
    }
}

/// A document as text, its names in the order they are in.
fn written(document: &Document) -> String {
    format!("{document:?}")
}

/// Runs a case in the engine of this process and in the runner, and holds what they leave against each other.
/// Gives whether the lean run was done (not given up).
async fn same(runner: &Runner, account: &str, case: &Case) -> bool {
    let group = pieces(&case.typescript, case.keeps_on);
    let mut req = case.req.clone();
    // The time of a test : a debug build of the engine, beside every other test of the machine.
    let left = ran(account, &group, &mut req, &case.res, case.quiet, Duration::from_secs(30));
    assert_eq!(req, case.req, "{} : the request is what it was after a lean run", case.name);
    // Code which makes no promise was run at once : with the turns of its promises it leaves the same, to the
    // letter. (Code which makes promises is run with their turns both times.)
    WITH_TURNS.set(true);
    let with_turns = ran(account, &group, &mut req, &case.res, case.quiet, Duration::from_secs(30));
    WITH_TURNS.set(false);
    let said = |left: &Option<Result<(Document, Document), GivenUp>>| match left {
        Some(Ok((changed, res))) => format!("{} {}", written(changed), written(res)),
        other => format!("{other:?}"),
    };
    assert_eq!(said(&left), said(&with_turns), "{} : at once, and with the turns of its promises", case.name);
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "shop".to_owned(),
        codes: group.iter().map(|piece| piece.code.clone()).collect(),
        req: case.req.clone(),
        res: case.res.clone(),
        classes: None,
        classes_version: None,
        plain: true,
        kept: Vec::new(),
        keeps_output: false,
    };
    let of_node: Ran = runner
        .run(&job, Arc::new(Without { keeps_logs: !case.quiet }), Some(Duration::from_secs(30)))
        .await
        .expect("a run");
    match left {
        Some(Ok((changed, res))) => {
            assert_eq!(changed, of_node.req, "{} : what the code changed of g.req", case.name);
            assert_eq!(res, of_node.res, "{} : g.res", case.name);
            // And in the same order : the names of an object are in the order they were given in.
            assert_eq!(
                written(&changed),
                written(&of_node.req),
                "{} : the order of what the code changed of g.req",
                case.name
            );
            assert_eq!(written(&res), written(&of_node.res), "{} : the order of g.res", case.name);
            true
        }
        given_up => {
            let read: Vec<Option<String>> =
                group.iter().map(|piece| am_parse::lean::lean(&piece.code.code).err()).collect();
            assert!(
                !case.lean,
                "{} must run lean, and was given up : {given_up:?} ; what its code is refused for : {read:?}",
                case.name
            );
            false
        }
    }
}

const SCOPING: &str = "import * as T from 'types';

async function main(g: T.IAMGlobal) {
    if (!g.req.isApiRequestFromUser) return;
    const person = g.req.auth.authAMDB;               // the person, from x-am-user-authorization
    if (!person) throw [{ code: T.EStatusCode.UNAUTHORIZED, message: 'Sign in first.' }];
    const find = g.req.query.find ? (typeof g.req.query.find === 'string' ? JSON.parse(g.req.query.find) : g.req.query.find) : {};
    g.req.query.find = { $and: [find, { country: person.country }] };
}
module.exports = main;";

#[tokio::test]
async fn hooks_leave_what_the_runner_of_node_leaves() {
    let Some((runner, _folder)) = runner().await else { return };
    let empty = || Bson::Document(Document::new());
    let mut cases = vec![
        // The hook of the benchmarks : rows of the country of who asks.
        case("scoping", SCOPING, empty(), empty()),
        case("scoping, a query which is a text", SCOPING, empty(), Bson::Document(doc! { "find": "{\"first_name\":\"NICK\",\"age\":{\"$gt\":5}}", "limit": "10" })),
        case("scoping, a query which is an object", SCOPING, empty(), Bson::Document(doc! { "find": { "first_name": "NICK" }, "sort": { "customer_id": -1 } })),
        // What code does to its request.
        case(
            "the body is cleaned",
            "async function main(g: any) {
    const allowed = ['first_name', 'last_name', 'email', 'tags', 'address'];
    const body = g.req.body;
    for (const name of Object.keys(body)) if (!allowed.includes(name)) delete body[name];
    if (typeof body.email === 'string') body.email = body.email.trim().toLowerCase();
    body.first_name = String(body.first_name || '').trim().toUpperCase();
    body.tags = [...new Set((body.tags || []).map((tag: any) => String(tag).trim()).filter(Boolean))].sort();
    body.address = { ...body.address, country: g.req.auth.authAMDB.country, verified: false };
    body.name_length = body.first_name.length + (body.last_name ? body.last_name.length : 0);
    g.req.headers['x-cleaned'] = 'yes';
}
module.exports = main;",
            Bson::Document(doc! { "first_name": "  nick ", "last_name": "Wahlberg", "email": "  Nick@Example.COM ", "role": "admin", "tags": [" b", "a", "b", "", 5], "address": { "city": "Pune", "pin": 411_001 }, "extra": { "deep": [1, 2] } }),
            empty(),
        ),
        case(
            "parts are replaced and added",
            "async function main(g: any) {
    g.req.query = { find: { active: true }, limit: 5 };
    g.req.params.id = '7';
    g.req.added = { list: [1, 'two', null, { three: 3 }] };
    g.req.apiUser = undefined;
    g.req.reqInfo = () => 1;
    g.req.requestId = g.req.requestId.toLowerCase();
    g.req.body = null;
    g.req.headers = Object.fromEntries(Object.entries(g.req.headers).filter(([name]) => !name.startsWith('x-am-')));
    g.req.second = Object.keys(g.req).join();
    g.req[Symbol.for('hidden')] = 1;
}
module.exports = main;",
            Bson::Document(doc! { "a": 1 }),
            Bson::Document(doc! { "find": "{}" }),
        ),
        case(
            "the whole request is read at once",
            "async function main(g: any) {
    const copy = { ...g.req };
    const all = JSON.parse(JSON.stringify(g.req));
    const { body, query, ...rest } = g.req;
    return { names: Object.keys(g.req), entries: Object.entries(g.req).length, values: Object.values(g.req).length, same: copy.query === g.req.query, all, rest: Object.keys(rest), has: [g.req.hasOwnProperty('body'), 'auth' in g.req, 'nothing' in g.req], assigned: Object.keys(Object.assign({}, g.req)) };
}
module.exports = main;",
            Bson::Document(doc! { "a": 1 }),
            Bson::Document(doc! { "find": "{}" }),
        ),
        case(
            "what is set to what it was is no change",
            "async function main(g: any) {
    g.req.query = { find: { a: 1 }, sort: 'name' };
    g.req.params = { ...g.req.params };
    g.req.body.list.push(4);
    g.req.body.list.pop();
    g.req.auth.authAMDB.country = 'India';
    const headers = g.req.headers;
    g.req.headers = headers;
}
module.exports = main;",
            Bson::Document(doc! { "list": [1, 2, 3] }),
            Bson::Document(doc! { "find": { "a": 1 }, "sort": "name" }),
        ),
        // What code leaves in the answer.
        case(
            "the answer is set and something is returned",
            "import * as T from 'types';
async function main(g: T.IAMGlobal) {
    g.res.warnings = [{ code: 299, message: 'seen' }];
    g.res.headers = { 'X-Seen': 'yes', 'Cache-Control': 'no-store' };
    g.res.statusCode = T.EStatusCode.CREATED;
    g.res.shared.count = 1;
    g.logger.log('body ', g.req.body, 5, true, null, undefined, [1, { a: 'b' }], 'x');
    g.logger.warn('plain');
    g.logger.error({ deep: { list: [1, 2, 3] } });
    return { ok: true, list: [1, undefined, () => 1, null, NaN, -0, 1e21, 0.1 + 0.2], nothing: undefined, text: 'é😀\\u2028', when: g.req.apiUser.updatedAt };
}
module.exports = main;",
            Bson::Document(doc! { "name": "a", "n": 1.5 }),
            empty(),
        ),
        case("a number is returned", "async function main(g: any) { return g.req.body.n * 2; }\nmodule.exports = main;", Bson::Document(doc! { "n": 21 }), empty()),
        case("a text is returned", "async function main(g: any) { return `${g.req.params.apiPath}/${g.req.params.collection}`; }\nmodule.exports = main;", empty(), empty()),
        case("null is returned", "async function main(g: any) { return null; }\nmodule.exports = main;", empty(), empty()),
        case("false is returned", "async function main(g: any) { return false; }\nmodule.exports = main;", empty(), empty()),
        case("an output which is only set is no answer", "async function main(g: any) { g.res.output = { rows: [] }; g.res.totalCount = 5; }\nmodule.exports = main;", empty(), empty()),
        case("a function which is no async function", "function main(g: any) { g.req.query.sync = true; return [g.req.query]; }\nmodule.exports = main;", empty(), empty()),
        // What code throws.
        case(
            "errors are thrown",
            "import * as T from 'types';
async function main(g: T.IAMGlobal) {
    const errors: any[] = [];
    if (!g.req.body.first_name) errors.push({ code: T.EStatusCode.BAD_REQUEST, message: 'first_name is required.', field: 'first_name' });
    if (!(g.req.body.age >= 18)) errors.push({ code: 422, message: `age must be 18 or more, got ${g.req.body.age}`, systemMessage: 'age', extra: { min: 18 }, when: undefined });
    if (errors.length) throw errors;
}
module.exports = main;",
            Bson::Document(doc! { "age": 12 }),
            empty(),
        ),
        case("an object is thrown", "async function main(g: any) { throw { code: 403, message: 'No.', field: 'name', stack: undefined }; }\nmodule.exports = main;", empty(), empty()),
        case("an object without a message is thrown", "async function main(g: any) { throw { reason: 'because', list: [1] }; }\nmodule.exports = main;", empty(), empty()),
        case("an empty object is thrown", "async function main(g: any) { throw {}; }\nmodule.exports = main;", empty(), empty()),
        case("an empty list is thrown", "async function main(g: any) { throw []; }\nmodule.exports = main;", empty(), empty()),
        case("a number is thrown", "async function main(g: any) { throw 5; }\nmodule.exports = main;", empty(), empty()),
        case("zero is thrown", "async function main(g: any) { throw 0; }\nmodule.exports = main;", empty(), empty()),
        case("true is thrown", "async function main(g: any) { throw true; }\nmodule.exports = main;", empty(), empty()),
        case("null is thrown", "async function main(g: any) { throw null; }\nmodule.exports = main;", empty(), empty()),
        case("undefined is thrown", "async function main(g: any) { throw undefined; }\nmodule.exports = main;", empty(), empty()),
        case("a list of lists and numbers is thrown", "async function main(g: any) { throw [[{ code: 1, message: 'in' }], 5, null, { message: 'last', code: 0 }, {}]; }\nmodule.exports = main;", empty(), empty()),
        case("what is thrown writes itself", "async function main(g: any) { throw { code: 1, toJSON() { return { code: 2, message: 'written' }; } }; }\nmodule.exports = main;", empty(), empty()),
        case("errors are left in the answer", "async function main(g: any) { g.res.errors = [{ code: 422, message: 'Short.' }, { message: 'Second.' }]; g.req.query.seen = 1; }\nmodule.exports = main;", empty(), empty()),
        case("the errors of the answer are no list", "async function main(g: any) { g.res.errors = { length: 1, message: 'odd' }; }\nmodule.exports = main;", empty(), empty()),
        case("thrown from a function the code calls", "const check = (value: any) => { if (!value) throw [{ code: 400, message: 'nothing' }]; return value; };\nasync function helper(g: any) { return check(g.req.body.missing); }\nasync function main(g: any) { await helper(g.req ? { req: g.req } : null); }\nmodule.exports = main;", empty(), empty()),
        // JavaScript itself.
        case(
            "the language",
            "import * as T from 'types';
const LIMITS = { most: 100, names: ['a', 'b'], deep: { ok: true } };
const double = (value: number) => value * 2;
class Page { size = 10; count = 0; constructor(public start: number) {} next() { this.count++; return this.start + this.size * this.count; } get seen() { return this.count; } }
function* numbers(most: number) { for (let n = 0; n < most; n++) yield n; }
async function later<V>(value: V): Promise<V> { return value; }
async function main(g: T.IAMGlobal) {
    const page = new Page(5);
    const { first_name: first = 'nobody', nested: { list = [] as number[], ...rest } = {} as any, ...others } = g.req.body;
    const [head, , third = 'third', ...tail] = list;
    const map = new Map<string, number>([['b', 2], ['a', 1]]);
    const set = new Set([3, 1, 3, 2]);
    const symbol = Symbol('s');
    const tagged = ((strings: TemplateStringsArray, ...values: any[]) => strings.raw.join('|') + values.join(','))`a${1}b${2}c`;
    let label = '';
    outer: for (const a of [1, 2, 3]) { for (const b of [1, 2, 3]) { if (b === 2) continue outer; if (a === 3) break outer; label += `${a}${b};`; } }
    const all = await Promise.all([later(1), later('two'), later(null)]);
    return {
        first, head, third, tail, rest, others, page: [page.next(), page.next(), page.seen],
        numbers: [...numbers(5)].map(double), sum: [...numbers(5)].reduce((sum, n) => sum + n, 0),
        map: [...map.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)), has: map.has('a'), set: [...set], size: set.size,
        symbol: typeof symbol, description: symbol.description, tagged, label, all,
        chain: g.req.body?.nested?.missing?.deeper ?? 'none', nullish: (g.req.body.zero ?? 5) + (g.req.body.none ?? 5),
        types: [typeof null, typeof undefined, typeof 1n, typeof (() => 1), typeof Symbol.iterator, Array.isArray([]), Number.isInteger(5.0), Object.is(-0, 0)],
        switched: (() => { switch (typeof first) { case 'string': return 's'; case 'number': return 'n'; default: return '?'; } })(),
        keys: Object.keys({ b: 1, 2: 'two', a: 2, 1: 'one', [`k${1}`]: 3 }), entries: Object.entries({ x: 1, y: [2] }), assigned: Object.assign({ a: 1 }, { b: 2 }, null, { a: 3 }),
        limits: LIMITS, status: [T.EStatusCode.BAD_REQUEST, T.EStatusCode[404]],
        bits: [5 & 3, 5 | 3, 5 ^ 3, ~5, 1 << 31, -1 >>> 28, 7 % 3, -7 % 3, 2 * 3 + 4 / 8 - 1], big: (2n * 3n + 10n / 3n).toString(),
        comma: (1, 2, 3), voided: void 0, inOp: 'a' in { a: 1 }, deleted: (() => { const o: any = { a: 1, b: 2 }; delete o.a; return o; })(),
        date_free: JSON.stringify({ at: g.req.apiUser.updatedAt, id: g.req.apiUser._id }),
    };
}
module.exports = main;",
            Bson::Document(doc! { "first_name": "NICK", "zero": 0, "none": Bson::Null, "nested": { "list": [1, 2], "a": 1, "b": { "c": [true] } }, "more": "x" }),
            empty(),
        ),
        case(
            "lists and texts",
            "async function main(g: any) {
    const rows = g.req.body.rows;
    const byAge = [...rows].sort((a: any, b: any) => a.age - b.age || (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
    const text = g.req.body.text;
    return {
        names: rows.map((row: any) => row.name), adults: rows.filter((row: any) => row.age >= 18).length, byAge, plain: ['b', 'a', 'C', 10, 9, 1, undefined, null].sort(),
        some: rows.some((row: any) => row.age > 60), every: rows.every((row: any) => row.name), found: rows.find((row: any) => row.age === 30), last: rows.findLast((row: any) => row.age < 30), at: rows.at(-1),
        index: rows.findIndex((row: any) => row.name === 'Zed'), flat: [[1, [2, [3, [4]]]], 5].flat(2), flatMap: rows.flatMap((row: any) => [row.name, row.age]),
        joined: rows.map((row: any) => row.name).join(', '), reversed: [...rows].reverse().map((row: any) => row.age), sliced: rows.slice(1, 3).length, spliced: (() => { const copy = [...rows]; copy.splice(1, 1, 'in'); return copy.length; })(),
        includes: [1, NaN].includes(NaN), indexOf: [1, NaN].indexOf(NaN), from: Array.from({ length: 3 }, (_, i) => i * i), of: Array.of(7), fill: new Array(3).fill(0), holes: [1, , 3],
        words: text.split(/\\s+/), upper: text.toUpperCase(), lower: text.toLowerCase(), replaced: text.replace(/(\\w+)@(\\w+)/g, '$2 at $1').replaceAll('a', 'A'), padded: '5'.padStart(3, '0') + 'x'.padEnd(3, '-'),
        trimmed: '  x  '.trim() + '|' + '  x  '.trimStart() + '|' + '  x  '.trimEnd(), sub: text.substring(2, 6) + text.slice(-3) + text.charAt(1) + text.at(-1), repeat: 'ab'.repeat(3), starts: text.startsWith('The'), code: [text.charCodeAt(0), text.codePointAt(4)],
        match: text.match(/[A-Z]\\w+/g), groups: /(?<user>\\w+)@(?<host>\\w+)/.exec(text)?.groups, all: [...text.matchAll(/o(\\w)/g)].map(found => [found[0], found[1], found.index]), behind: text.replace(/(?<=q)u/g, 'U'), sticky: (() => { const re = /o/y; re.lastIndex = 12; return re.test(text); })(),
        search: text.search(/fox/), split: 'a,b,,c'.split(',', 3), unicode: [...'a😀é'].length + 'a😀é'.length, escaped: encodeURIComponent('a b&c/d?é😀') + decodeURIComponent('%E2%82%AC') + encodeURI('http://x/a b?q=é'),
        compare: ['b' < 'a', 'B' < 'a', '10' < '9', 10 < 9, '10' < 9 as any, null == undefined, NaN === NaN, 0 === -0, '1' == (1 as any)],
        number: [Number('12.5'), Number(''), Number(' 0x1f '), Number('1e3'), Number('abc'), parseInt('42px', 10), parseInt('ff', 16), parseFloat('3.14abc'), +'5', Number(null), Number(undefined), Number(true), Number([5]), Number.MAX_SAFE_INTEGER, Number.EPSILON > 0],
        string: [String(null), String(undefined), String(123), String(1.50), String(1e21), String(1e-7), String(-0), String([1, [2, 3]]), String({}), `${[]}`, String(true), String(Symbol('x').description), (255).toString(16), (255).toString(2), (-255).toString(36)],
        json: [JSON.stringify({ a: [1, { b: undefined, c: null }], d: 'x' }), JSON.stringify([undefined, () => 1]), JSON.stringify('é\\n\"'), JSON.stringify({ a: 1, b: [1, 2] }, null, 2), JSON.stringify({ a: 1, b: 2, c: 3 }, ['a', 'c']), JSON.stringify({ a: 5 }, (key, value) => (typeof value === 'number' ? value * 2 : value)), JSON.parse('[1,\"2\",{\"3\":null}]', (key, value) => (value === null ? 'none' : value))],
        math: [Math.floor(-1.5), Math.ceil(-1.5), Math.round(-1.5), Math.round(2.5), Math.trunc(-1.9), Math.abs(-3), Math.min(1, '0' as any, 5), Math.max(), Math.sign(-2), Math.sqrt(2), Math.PI, Math.imul(3, 4), Math.fround(5.5), Math.clz32(1), 0.1 + 0.2, 0.1 * 3, 1 / 3, 5 / 0, -5 % 3],
    };
}
module.exports = main;",
            Bson::Document(doc! { "rows": [{ "name": "Zed", "age": 30 }, { "name": "amy", "age": 17 }, { "name": "Bob", "age": 30 }, { "name": "Cy", "age": 71 }], "text": "The quick brown fox nick@example jumps over Örebro straße" }),
            empty(),
        ),
    ];
    cases.push(case(
        "promises",
        "async function fails(why: any): Promise<any> { throw why; }
async function gives<V>(value: V) { return value; }
async function main(g: any) {
    const caught = await fails([{ code: 1, message: 'no' }]).catch((thrown: any) => ({ thrown }));
    const both = await fails({ code: 2 }).then(() => 'never', (thrown: any) => thrown.code);
    let last = 0;
    const done = await gives(5).finally(() => { last = 1; });
    const settled = await Promise.allSettled([gives(1), fails('text'), fails([2])]);
    const first = await Promise.any([fails(1), gives('any')]);
    const race = await Promise.race([gives('race'), gives('other')]);
    const chained = await gives(2).then((value: number) => value * 2).then((value: number) => gives(value + 1));
    const order: string[] = [];
    await Promise.all([gives(1).then(() => order.push('a')), (async () => { order.push('b'); await null; order.push('c'); })(), gives(2).then(() => order.push('d'))]);
    return { caught, both, last, done, settled, first, race, chained, order };
}
module.exports = main;",
        empty(),
        empty(),
    ));
    cases.push(case(
        "lists and texts, without a power",
        "async function main(g: any) {
    const text = g.req.body.text;
    return { words: text.split(' ').length, upper: text.toUpperCase(), lower: text.toLowerCase(), ascii: 'Hello World 123'.toUpperCase() + 'Hello World 123'.toLowerCase() };
}
module.exports = main;",
        Bson::Document(doc! { "text": "The quick brown fox nick@example jumps over Örebro straße ǅ İstanbul ΌΣΟΣ ﬁ" }),
        empty(),
    ));
    for (number, case) in cases.iter().enumerate() {
        assert!(same(&runner, &format!("parity-{}", number % 3), case).await, "{}", case.name);
    }
}

/// Code which starts work and does not wait for it : each piece of work marks the request and the answer after
/// its number of turns of the promises.
const FLOATS: &str = "async function later(g: any, turns: number) {
    for (let turn = 0; turn < turns; turn++) await null;
    g.req.body[`after${turns}`] = (g.req.body[`after${turns}`] || 0) + 1;
    g.res.shared[`after${turns}`] = true;
}
async function main(g: any) {
    for (const turns of [0, 1, 2, 3, 4, 5, 6, 8]) later({ req: g.req, res: g.res }, turns);
    g.req.body.started = (g.req.body.started || 0) + 1;
    if (g.req.body.how === 'returns') return { started: g.req.body.started };
    if (g.req.body.how === 'throws') throw [{ code: 1, message: 'thrown' }];
    if (g.req.body.how === 'errors') g.res.errors = [{ code: 2, message: 'left' }];
}
module.exports = main;";
const FLOATS_SYNC: &str = "async function later(g: any, turns: number) {
    for (let turn = 0; turn < turns; turn++) await null;
    g.req.body[`sync${turns}`] = true;
}
function main(g: any) {
    for (const turns of [0, 1, 2, 3, 4, 5]) later({ req: g.req, res: g.res }, turns);
    if (g.req.body.how === 'throws') throw [{ code: 1, message: 'thrown at once' }];
}
module.exports = main;";

#[tokio::test]
async fn pieces_of_one_run_leave_what_the_runner_of_node_leaves() {
    let Some((runner, _folder)) = runner().await else { return };
    let first = "async function main(g: any) { g.req.body.seen = 1; g.res.headers = { 'X-One': '1' }; g.res.shared.first = true; }\nmodule.exports = main;";
    let second = "async function main(g: any) { g.req.body.seen += 1; if (g.req.body.stop) return { stopped: g.res.headers }; }\nmodule.exports = main;";
    let third = "async function main(g: any) { g.req.body.seen = 100; g.res.warnings.push({ code: 1, message: 'third' }); }\nmodule.exports = main;";
    let throws = "async function main(g: any) { throw [{ code: 409, message: `seen ${g.req.body.seen}` }]; }\nmodule.exports = main;";
    let empty = Bson::Document(Document::new());
    let run = |name: &'static str,
               typescript: Vec<&'static str>,
               body: Document,
               keeps_on: bool,
               quiet: bool,
               res: Document| Case {
        name,
        typescript,
        req: request(Bson::Document(body), empty.clone()),
        res,
        quiet,
        keeps_on,
        lean: true,
    };
    let cases = [
        run("three pieces", vec![first, second, third], doc! {}, false, false, doc! { "errors": [] }),
        run(
            "the second one returns",
            vec![first, second, third],
            doc! { "stop": true },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "the second one returns and the run goes on",
            vec![first, second, third],
            doc! { "stop": true },
            true,
            false,
            doc! { "errors": [] },
        ),
        run("the second one throws", vec![first, throws, third], doc! {}, false, false, doc! { "errors": [] }),
        run(
            "nobody keeps the logs",
            vec![
                "async function main(g: any) { g.logger.log('a', { b: 1 }); g.logger.debug(5); return g.res.logs.length; }\nmodule.exports = main;",
            ],
            doc! {},
            false,
            true,
            doc! { "errors": [] },
        ),
        // A run after the API : `g.res` holds what the API made, and what the hooks before left.
        run(
            "hooks after an API",
            vec![
                "async function main(g: any) { g.res.output = g.res.output.filter((row: any) => row.active).map((row: any) => ({ ...row, name: row.name.toUpperCase() })); g.res.totalCount = g.res.output.length; }\nmodule.exports = main;",
            ],
            doc! {},
            false,
            false,
            doc! {
                "errors": [], "shared": { "first": true }, "headers": { "x-one": "1" }, "warnings": [], "logs": ["before"],
                "output": [{ "_id": bson::oid::ObjectId::parse_str("60ae24c8c37cd955cc144162").expect("an id"), "name": "nick", "active": true, "at": bson::DateTime::from_millis(1_577_934_245_678), "big": 9_007_199_254_740_993_i64, "n": 1.5 }, { "name": "amy", "active": false }],
                "totalCount": 2,
            },
        ),
        run("an answer without errors yet", vec![first], doc! {}, false, false, doc! {}),
        // Work the code starts and does not wait for : what it left by the time the runner writes the answer is
        // left here too, turn of the promises for turn.
        run("work nobody waits for", vec![FLOATS], doc! { "how": "async" }, false, false, doc! { "errors": [] }),
        run(
            "work nobody waits for, and something is returned",
            vec![FLOATS],
            doc! { "how": "returns" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, and something is thrown",
            vec![FLOATS],
            doc! { "how": "throws" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, and errors are left",
            vec![FLOATS],
            doc! { "how": "errors" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, by a function which is no async function",
            vec![FLOATS_SYNC],
            doc! { "how": "sync" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, thrown at once",
            vec![FLOATS_SYNC],
            doc! { "how": "throws" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, in two pieces",
            vec![FLOATS, FLOATS_SYNC, FLOATS],
            doc! { "how": "async" },
            false,
            false,
            doc! { "errors": [] },
        ),
        run(
            "work nobody waits for, in two pieces which go on",
            vec![FLOATS, FLOATS],
            doc! { "how": "returns" },
            true,
            false,
            doc! { "errors": [] },
        ),
    ];
    for (number, case) in cases.iter().enumerate() {
        assert!(same(&runner, &format!("parity-run-{}", number % 2), case).await, "{}", case.name);
    }
}

/// Numbers by chance, the same ones every time : whole ones, ones with a few decimals, and any at all.
/// The parts code only reads are frozen for its runs, and kept for the runs which follow ; the parts which are said
/// at once are handed to the engine as the values they are. Run after run, what is left is what the runner leaves :
/// also by code which writes a part it was taken to only read.
#[tokio::test]
async fn parts_which_are_only_read_are_frozen_and_leave_what_the_runner_of_node_leaves() {
    let Some((runner, _folder)) = runner().await else { return };
    let empty = || Bson::Document(Document::new());
    // Code of which the guess holds : it reads who calls, the headers, the API user, and writes the query.
    let reads = "async function main(g: any) {
    const who = g.req.auth.authAMDB;
    g.req.query.find = { $and: [g.req.query.find || {}, { country: who.country }] };
    g.req.query.seen = [g.req.headers.accept, g.req.apiUser.username, g.req.reqInfo.apiInfo.id, g.req.params.apiPath];
}
module.exports = main;";
    let held = case("the parts which are only read are frozen", reads, empty(), empty());
    let of_reads = known(&pieces(&[reads], false)[0].code.code);
    assert_eq!(of_reads.lean().and_then(|lean| lean.writes.clone()), Some(vec!["query".to_owned()]));
    for round in 0..3 {
        assert!(same(&runner, "frozen", &held).await, "round {round}");
    }
    assert!(of_reads.freezes() && !of_reads.writes_more.load(Ordering::Relaxed));
    // Another caller, and the first one again : what is kept of one request is never what another one is handed.
    let mut other = case("another caller", reads, empty(), empty());
    other.req.insert("auth", doc! { "authAMDB": { "customer_id": 3, "country": "Italy", "first_name": "ED" } });
    assert!(same(&runner, "frozen", &other).await);
    assert!(same(&runner, "frozen", &held).await);

    // Code which writes what it was taken to only read (through a thing it put the part into, which the guess does
    // not follow) : its run is given up with the part frozen, made again at once with nothing frozen, and leaves
    // what the runner leaves. Nothing is frozen for it from then on.
    let writes = "async function main(g: any) {
    const kept = { who: g.req.auth };
    kept.who.authAMDB.country = 'Italy';
    g.req.query.country = g.req.auth.authAMDB.country;
}
module.exports = main;";
    let missed = case("a part which was taken for only read is written", writes, empty(), empty());
    let of_writes = known(&pieces(&[writes], false)[0].code.code);
    assert!(of_writes.freezes(), "{:?}", of_writes.lean());
    assert!(same(&runner, "frozen", &missed).await);
    assert!(of_writes.writes_more.load(Ordering::Relaxed) && !of_writes.freezes());
    assert!(same(&runner, "frozen", &missed).await);
    // With a piece of which the guess holds in the same run : nothing is frozen for the run, and it leaves the same.
    let both = Case {
        typescript: vec![reads, writes],
        ..case("two pieces, one of which writes more than it was taken to", reads, empty(), empty())
    };
    assert!(same(&runner, "frozen", &both).await);
    // Code which fails by itself, with a part frozen : it is given up as it always was, and stays what it was taken for.
    let throws = "async function main(g: any) {
    const who = g.req.auth.authAMDB;
    return who.missing.country;
}
module.exports = main;";
    let failing = Case { lean: false, ..case("code which the engine stops", throws, empty(), empty()) };
    let of_throws = known(&pieces(&[throws], false)[0].code.code);
    assert!(!same(&runner, "frozen", &failing).await);
    assert!(of_throws.freezes());

    // The parts which are said at once, of every kind : as the values they are, and (with a date, an id, a number
    // JavaScript does not hold) as the JSON which says them.
    let kinds = "async function main(g: any) {
    const names = ['text', 'int', 'long', 'beyond', 'double', 'whole', 'zero', 'none', 'inf', 'yes', 'sym', 'at', 'id', 'dec', 'gone'];
    return names.map(name => [name, typeof g.req[name], JSON.stringify(g.req[name]), Object.is(g.req[name], -0)]);
}
module.exports = main;";
    let values = [
        ("text", Bson::String("é \"q\" \u{1F600} \n \u{0} end".to_owned())),
        ("int", Bson::Int32(-5)),
        ("long", Bson::Int64(1 << 53)),
        ("double", Bson::Double(1.5e-7)),
        ("whole", Bson::Double(5.0)),
        ("zero", Bson::Double(-0.0)),
        ("none", Bson::Null),
        // (A number which is none, as every such number is written : the one which is no number is not held against
        // itself by what compares the request of a test before and after.)
        ("inf", Bson::Double(f64::NEG_INFINITY)),
        ("yes", Bson::Boolean(true)),
        ("sym", Bson::Symbol("a symbol".to_owned())),
        ("gone", Bson::Undefined),
    ];
    let others = [
        ("beyond", Bson::Int64((1 << 53) + 1)),
        ("at", Bson::DateTime(bson::DateTime::from_millis(1_577_934_245_678))),
        ("id", Bson::ObjectId(bson::oid::ObjectId::from_bytes([7; 12]))),
        ("dec", Bson::Decimal128("12.50".parse().expect("a decimal"))),
    ];
    let mut as_values = case("parts which are said at once, as values", kinds, empty(), empty());
    as_values.req.extend(values.iter().cloned().map(|(name, value)| (name.to_owned(), value)));
    assert!(same(&runner, "frozen", &as_values).await);
    let mut as_json = case("parts which are said at once, as JSON", kinds, empty(), empty());
    as_json.req.extend(values.iter().chain(&others).cloned().map(|(name, value)| (name.to_owned(), value)));
    assert!(same(&runner, "frozen", &as_json).await);
    // Set to what they are, and to something else : only what changed goes back, either way.
    let sets = "async function main(g: any) {
    g.req.int = -5; g.req.whole = 5; g.req.zero = 0; g.req.none = null; g.req.yes = true; g.req.text = g.req.text;
    g.req.long = g.req.long + 1; g.req.double = '1.5e-7'; g.req.inf = 0; g.req.sym = g.req.sym + '!';
}
module.exports = main;";
    for (name, with_others) in [("said parts are set, as values", false), ("said parts are set, as JSON", true)] {
        let mut set = case(name, sets, empty(), empty());
        set.req.extend(values.iter().cloned().map(|(name, value)| (name.to_owned(), value)));
        if with_others {
            set.req.extend(others.iter().cloned().map(|(name, value)| (name.to_owned(), value)));
        }
        assert!(same(&runner, "frozen", &set).await, "{name}");
    }
}

fn numbers(count: usize) -> Vec<Bson> {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut made = vec![
        0.0,
        1.0,
        -1.0,
        0.5,
        1.5,
        2.5,
        -2.5,
        0.1,
        0.2,
        0.3,
        1.005,
        1.45,
        8.345,
        123.456,
        1e21,
        1e-7,
        123_456_789.123_456_79,
        5e-324,
        1.797_693_134_862_315_7e308,
        9_007_199_254_740_992.0,
        0.000_001,
        1_000_000.0,
        99.995,
        0.045,
    ];
    #[expect(clippy::cast_precision_loss, clippy::cast_possible_wrap, reason = "numbers by chance")]
    while made.len() < count {
        let chance = next();
        made.push(match chance % 4 {
            0 => (next() % 2_000_000) as f64 - 1_000_000.0,
            1 => ((next() % 2_000_000_000) as i64 - 1_000_000_000) as f64 / 1000.0,
            2 => ((next() % 200_000) as i64 - 100_000) as f64 / 7.0,
            _ => {
                let any = f64::from_bits(next());
                if any.is_finite() { any } else { 42.0 }
            }
        });
    }
    made.into_iter().map(Bson::Double).collect()
}

#[tokio::test]
async fn numbers_are_written_as_node_writes_them() {
    let Some((runner, _folder)) = runner().await else { return };
    // What code does with numbers, for a thousand of them : how they are written, rounded, read back and counted with.
    let code = "async function main(g: any) {
    const out: any[] = [];
    for (const x of g.req.body.numbers) {
        const whole = Number.isInteger(x) && Math.abs(x) < 2147483648;
        out.push([
            String(x), x.toFixed(0), x.toFixed(2), x.toFixed(7), x.toPrecision(1), x.toPrecision(6), x.toPrecision(17), x.toExponential(), x.toExponential(3), JSON.stringify(x), `${x}`,
            whole ? [x.toString(2), x.toString(16), x.toString(36)] : null,
            x * 1.1, x / 3, x + 0.1, x - 0.3, x * x, Math.round(x * 100) / 100, Math.floor(x), Math.ceil(x), Math.round(x), Math.trunc(x), Math.sqrt(Math.abs(x)), Math.abs(x), Math.sign(x), x % 7, -x, 1 / x,
            parseFloat(String(x)), Number(x.toFixed(5)), parseFloat(x.toPrecision(9)), parseInt(String(x), 10), Number(String(x)) === x, x | 0, x >>> 0, x >> 1, ~x,
            x > 0.5, x === Math.floor(x), Number.isSafeInteger(x), Math.min(x, 1.5), Math.max(x, -1.5), Math.fround(x), (x as any) + '', [x].join(),
        ]);
    }
    return out;
}
module.exports = main;";
    let numbers = numbers(1000);
    let case = Case {
        name: "numbers",
        typescript: vec![code],
        req: request(Bson::Document(doc! { "numbers": numbers }), Bson::Document(Document::new())),
        res: doc! { "errors": [] },
        quiet: false,
        keeps_on: false,
        lean: true,
    };
    assert!(same(&runner, "parity-numbers", &case).await);
}

#[tokio::test]
async fn texts_are_handled_as_node_handles_them() {
    let Some((runner, _folder)) = runner().await else { return };
    // Texts of every script, with what is no letter at all : read, written, cut, compared and changed.
    let code = "async function main(g: any) {
    const out: any[] = [];
    for (const s of g.req.body.texts) {
        out.push([
            s.length, [...s].length, JSON.stringify(s), JSON.parse(JSON.stringify(s)) === s, [...s].reverse().join(''), [...s].slice(1, -1).join(''), [...s][0], [...s].at(-1), s.charCodeAt(0), s.codePointAt(0), s.split('').length,
            s.trim(), s.padStart(6, '*'), s.replace(/\\s+/g, ' '), s.replace(/[aeiou]/g, (vowel: string) => vowel + vowel), s.indexOf('a'), s.lastIndexOf('a'), s.includes('é'), s < 'm', s === s + '', s.concat('!', s),
            s.split(' ').length, s.substring(1, 3).length, s.slice(-2).length, s.repeat(2).length, /^[\\x00-\\x7f]*$/.test(s), s.match(/\\d+/g), s.search(/\\S/), [...s].map(char => char.codePointAt(0)), Object.keys({ [s]: 1 }),
            [s, 'a', 'B', 'ab', s + 'a'].sort(), encodeURI(s.replace(/[\\ud800-\\udfff]/g, '')), s.toUpperCase().length >= 0,
        ]);
    }
    return out;
}
module.exports = main;";
    let texts: Vec<Bson> = [
        "",
        "a",
        "hello world",
        "  padded\t\n ",
        "ÀÉÎõü ñ ß",
        "Ελληνικά ΌΣΟΣ ς",
        "Привет, мир",
        "中文字符",
        "日本語のテキスト",
        "한국어",
        "العربية",
        "עברית",
        "हिन्दी",
        "😀👍🏽👨‍👩‍👧",
        "a\u{0301}e\u{0301}",
        "ﬁ ﬂ ǅ ǆ İ ı",
        "tab\tquote\"back\\slash/",
        "line\nbreak\r\n",
        "\u{0}\u{1}\u{1f}\u{7f}",
        "\u{2028}\u{2029}\u{feff}\u{a0}",
        "12 apples and 34 pears",
        "CamelCaseAndUPPER",
        "x=1&y=2 ?z#frag",
        "%41%zz",
        "𝒳𝒴𝒵 𐍈",
        "\u{10ffff}",
    ]
    .iter()
    .map(|text| Bson::String((*text).to_owned()))
    .collect();
    let case = Case {
        name: "texts",
        typescript: vec![code],
        req: request(Bson::Document(doc! { "texts": texts }), Bson::Document(Document::new())),
        res: doc! { "errors": [] },
        quiet: false,
        keeps_on: false,
        lean: true,
    };
    assert!(same(&runner, "parity-texts", &case).await);
}

#[tokio::test]
async fn what_is_given_up_is_what_the_runner_answers_differently_or_what_code_can_not_do_here() {
    let Some((runner, _folder)) = runner().await else { return };
    // Code which passes the reading of its text and still meets what is not sure when it runs : the run is given up
    // (nothing is compared), and the runner answers it.
    let empty = Bson::Document(Document::new());
    for (name, typescript) in [
        (
            "a property of nothing",
            "async function main(g: any) { return g.req.body.missing.name; }\nmodule.exports = main;",
        ),
        (
            "a text which is no JSON",
            "async function main(g: any) { return JSON.parse(g.req.params.apiPath); }\nmodule.exports = main;",
        ),
        ("a text is thrown", "async function main(g: any) { throw 'no'; }\nmodule.exports = main;"),
        ("what holds itself", "async function main(g: any) { g.req.body.self = g.req.body; }\nmodule.exports = main;"),
        (
            "a comparison which is no number",
            "async function main(g: any) { return [3, 1, 2].sort((a, b) => (a > b) as any); }\nmodule.exports = main;",
        ),
        (
            "the top of the code is written to",
            "const seen = { count: 0 };\nasync function main(g: any) { seen.count += 1; return seen.count; }\nmodule.exports = main;",
        ),
        (
            "whether something is frozen",
            "const LIMITS = { most: 100 };\nasync function main(g: any) { return Object.isFrozen(LIMITS); }\nmodule.exports = main;",
        ),
        // The parts of a request are there for good where lean code runs : in a sandbox they are the code's.
        (
            "a part of the request is taken away",
            "async function main(g: any) { delete g.req.apiUser; return Object.keys(g.req); }\nmodule.exports = main;",
        ),
        (
            "a part of the request is taken away by another name",
            "async function main(g: any) { const all = g.req; delete all.query; all.query = { again: 1 }; }\nmodule.exports = main;",
        ),
        (
            "a part of the request is made anew",
            "async function main(g: any) { Object.defineProperty(g.req, 'query', { value: { limit: 1 }, enumerable: true, writable: true, configurable: true }); }\nmodule.exports = main;",
        ),
        (
            "a request which was closed is written",
            "async function main(g: any) { Object.freeze(g.req); g.req.requestId = 'other'; }\nmodule.exports = main;",
        ),
        // A half of a pair of a letter : API Maker reads no such text back, from a sandbox neither.
        ("half a letter", "async function main(g: any) { return '\\ud800'; }\nmodule.exports = main;"),
        // What the engine threw is handed to a function of the code by a promise.
        (
            "a promise hands over what the engine threw",
            "async function broken(g: any) { return g.req.body.missing.name; }\nasync function main(g: any) { return await broken(g.req ? { req: g.req } : g.req).then((value: any) => value, (e: any) => ({ caught: e.message })); }\nmodule.exports = main;",
        ),
        (
            "a promise catches what the engine threw",
            "async function broken(body: any) { return body.missing.name; }\nasync function main(g: any) { return await broken(g.req.body).catch((e: any) => 'caught'); }\nmodule.exports = main;",
        ),
        (
            "every promise settles",
            "async function broken(body: any) { return body.missing.name; }\nasync function main(g: any) { const all = await Promise.allSettled([broken(g.req.body), 1]); return all.map((one: any) => one.status); }\nmodule.exports = main;",
        ),
    ] {
        let mut case = case(name, typescript, empty.clone(), empty.clone());
        case.lean = false;
        assert!(!same(&runner, "parity-given-up", &case).await, "{name} was not given up");
    }
}

/// What answers the calls of code in these tests, the same way for the engine of this process and for the runner :
/// rows of its own, and a note of every call it was made.
struct Answers {
    rows: Vec<Bson>,
    keeps_logs: bool,
    made: parking_lot::Mutex<Vec<(String, Vec<Bson>)>>,
}

impl Answers {
    fn of(rows: &[Bson], keeps_logs: bool) -> Arc<Self> {
        Arc::new(Self { rows: rows.to_vec(), keeps_logs, made: parking_lot::Mutex::default() })
    }
}

impl Calls for Answers {
    fn call<'a>(&'a self, api: &'a str, args: Vec<Bson>, _there: Arc<dyn There>) -> BoxFuture<'a, Called> {
        Box::pin(async move {
            let asked = args.first().and_then(Bson::as_document).cloned().unwrap_or_default();
            self.made.lock().push((api.to_owned(), args));
            let logs = if self.keeps_logs { vec![format!("a line of {api}")] } else { Vec::new() };
            // A table which is not there : what the call throws.
            if asked.get_str("collection").is_ok_and(|collection| collection == "missing") {
                let error = doc! { "code": 404, "message": "No such table.", "field": "collection" };
                return Called { outcome: Err(vec![Bson::Document(error)]), logs, written: None };
            }
            let name = api.strip_prefix("db.gen.").map_or(api, |name| name.strip_suffix("Gen").unwrap_or(name));
            let given = match name.strip_prefix("db.").unwrap_or(name) {
                // Rows are written straight from the database, in the form which says what a value is.
                "getAll" | "query" => {
                    let mut json = Vec::new();
                    am_sandbox::value::write(&mut json, &Bson::Array(self.rows.clone()));
                    return Called { outcome: Ok(Bson::Null), logs, written: Some(am_sandbox::Written::tagged(json)) };
                }
                "getById" => self.rows.first().cloned().unwrap_or(Bson::Undefined),
                "count" => Bson::Int32(i32::try_from(self.rows.len()).unwrap_or(i32::MAX)),
                "distinct" | "distinctQuery" => Bson::Array(
                    self.rows
                        .iter()
                        .filter_map(|row| row.as_document().and_then(|row| row.get("name")).cloned())
                        .collect(),
                ),
                "system.getSecret" => Bson::String("a secret".to_owned()),
                "system.getTableMeta" => Bson::Document(
                    doc! { "name": "customers", "at": bson::DateTime::from_millis(86_400_000), "columns": [{ "name": "_id" }] },
                ),
                _ => Bson::Undefined,
            };
            Called { outcome: Ok(given), logs, written: None }
        })
    }

    fn keeps_logs(&self) -> bool {
        self.keeps_logs
    }
}

/// Runs code which asks `g.sys` in the engine of this process and in the runner, each answered by [`Answers`] of
/// its own with the same rows, and holds against each other what they leave and which calls they made. Gives
/// whether the lean run was done (not given up).
async fn same_asked(runner: &Runner, name: &str, typescript: &str, rows_given: &[Bson], quiet: bool) -> bool {
    let rows = rows_given;
    let group = pieces(&[typescript], true);
    let request = request(
        Bson::Document(doc! { "id": "60ae24c8c37cd955cc144162", "names": ["a", "b"] }),
        Bson::Document(doc! { "limit": "2" }),
    );
    let res = Document::new();
    let job = Job {
        admin: ADMIN.to_owned(),
        admin_path: "shop".to_owned(),
        codes: group.iter().map(|piece| piece.code.clone()).collect(),
        req: request.clone(),
        res: res.clone(),
        classes: None,
        classes_version: None,
        plain: true,
        kept: Vec::new(),
        keeps_output: false,
    };
    let of_runner = Answers::of(rows, !quiet);
    let of_node: Ran =
        runner.run(&job, Arc::clone(&of_runner) as Arc<dyn Calls>, Some(Duration::from_secs(30))).await.expect("a run");
    let here = Answers::of(rows, !quiet);
    let calls = |_: &Document| Arc::clone(&here) as Arc<dyn Calls>;
    let mut req = request.clone();
    let left = asked("parity-asked", &group, &mut req, &res, quiet, Duration::from_secs(30), true, false, &calls).await;
    assert_eq!(req, request, "{name} : the request is what it was after a lean run");
    match left {
        Some(Ok(super::Ran { changed, res, rows })) => {
            assert_eq!(written(&changed), written(&of_node.req), "{name} : what the code changed of g.req");
            assert_eq!(written(&res), written(&of_node.res), "{name} : g.res");
            assert!(rows.is_none(), "{name} : nobody asked for rows as they are written");
            // The same calls, with the same values, each made once : a run which is made again asks nothing twice.
            assert_eq!(format!("{:?}", here.made.lock()), format!("{:?}", of_runner.made.lock()), "{name} : the calls");
            // For who writes rows as they are, rows which are handed back stay the JSON they are written as : the
            // text JSON writes of what the runner leaves as `output`, which says `null` meanwhile.
            let again = Answers::of(rows_given, !quiet);
            let calls = |_: &Document| Arc::clone(&again) as Arc<dyn Calls>;
            let kept = asked(
                "parity-asked",
                &group,
                &mut req,
                &Document::new(),
                quiet,
                Duration::from_secs(30),
                true,
                true,
                &calls,
            )
            .await;
            let Some(Ok(super::Ran { changed, mut res, rows })) = kept else {
                panic!("{name} : given up when rows are kept as they are written")
            };
            assert_eq!(written(&changed), written(&of_node.req), "{name} : what the code changed of g.req, rows kept");
            if let Some(rows) = rows {
                assert_eq!(res.get("output"), Some(&Bson::Null), "{name}");
                let output = of_node.res.get("output").expect("an output");
                assert_eq!(
                    String::from_utf8_lossy(&rows.json),
                    am_value::json::to_string(output),
                    "{name} : the rows as they are written"
                );
                assert_eq!(Some(rows.rows), output.as_array().map(Vec::len), "{name} : how many rows");
                res.insert("output", output.clone());
            }
            assert_eq!(written(&res), written(&of_node.res), "{name} : g.res, rows kept");
            true
        }
        Some(Err((why, answered))) => {
            // What the run was answered until it was given up is each call it made, once.
            assert_eq!(answered.len(), here.made.lock().len(), "{name} : what a run which was given up was answered");
            println!("{name} : given up : {why:?}");
            false
        }
        None => {
            println!("{name} : not lean : {:?}", am_parse::lean::lean(&group[0].code.code).err());
            false
        }
    }
}

/// Rows as a database gives them : every kind of value the runner is sent.
fn rows_of_every_kind() -> Vec<Bson> {
    let id = |hex: &str| Bson::ObjectId(bson::oid::ObjectId::parse_str(hex).expect("an id"));
    let at = |millis: i64| Bson::DateTime(bson::DateTime::from_millis(millis));
    vec![
        Bson::Document(doc! {
            "_id": id("60ae24c8c37cd955cc144162"), "name": "Zoë \"Z\"", "createdAt": at(1_577_934_245_678), "n": 5, "price": 12.5, "ok": true, "none": Bson::Null,
            "tags": ["a", Bson::Undefined, { "deep": at(0), "gone": Bson::Undefined }], "address": { "city": "Pune", "zip": 411_001, "geo": [18.52, 73.86] },
        }),
        Bson::Document(doc! {
            "_id": id("60ae24c8c37cd955cc144163"), "name": "amy", "createdAt": at(-62_198_755_200_000), "far": at(253_402_300_800_000), "never": at(i64::MAX), "edge": at(8_640_000_000_000_000),
            "nan": f64::NAN, "inf": f64::NEG_INFINITY, "zero": -0.0, "tiny": 5e-324, "huge": 1.797_693_134_862_315_7e308, "big": 1e21, "third": 1.0 / 3.0, "whole": 3.0,
            "safe": 9_007_199_254_740_992_i64, "long": 9_007_199_254_740_993_i64, "least": i64::MIN, "int": i32::MIN,
            "decimal": "12.50".parse::<bson::Decimal128>().expect("a decimal"), "gone": Bson::Undefined, "symbol": Bson::Symbol("sym".to_owned()), "max": Bson::MaxKey,
            "empty": {}, "list": [], "text": "line\nbreak\ttab \u{7f} \u{2028} 😀 \u{0}",
        }),
        Bson::Document(
            doc! { "b": 1, "10": 2, "2": 3, "a": { "z": 1, "0": 2 }, "01": 4, "4294967295": 5, "-1": 6, "$am": "d", "v": 5, "inner": { "$am": "u" }, "__proto__": { "x": 1 }, "constructor": 1, "then": 2 },
        ),
        Bson::Null,
        Bson::Int32(7),
        Bson::String("a text".to_owned()),
        Bson::Array(vec![Bson::Undefined, at(1), Bson::Array(vec![Bson::Undefined])]),
    ]
}

const HANDS_BACK: &str = "async function main(g: any) {
    return await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'customers', find: { owner: g.req.body.id } });
}
module.exports = main;";

/// Code which logs the rows it hands back : the logger writes them as JSON, with four spaces a level.
const LOGS_AND_HANDS_BACK: &str = "async function main(g: any) {
    let getAll = await g.sys.db.getAll({ instance: 'mongodb', database: 'benchmark_db', collection: 'customers_benchmark' });
    g.logger.log(getAll);
    return getAll;
}
module.exports = main;";

#[tokio::test]
async fn rows_which_are_handed_back_unseen_come_back_as_the_runner_of_node_writes_them() {
    let Some((runner, _folder)) = runner().await else { return };
    let rows = rows_of_every_kind();
    for (name, typescript) in [
        ("handed back", HANDS_BACK),
        (
            "handed back by a name",
            "async function main(g: any) {\n    const rows = await g.sys.db.query({ instance: 'mongodb', collection: 'customers', find: { n: { $gt: 1 } } }, true);\n    return rows;\n}\nmodule.exports = main;",
        ),
        ("logged and handed back", LOGS_AND_HANDS_BACK),
        (
            "logged among texts and handed back",
            "async function main(g: any) {\n    g.logger.log('before');\n    var rows = await g.sys.db.query({ instance: 'mongodb', collection: 'customers', find: {} }, true);\n    g.logger.info('rows ', rows, ' : ', 2, true, null, `seen`);\n    g.logger.warn(rows, rows);\n    return rows;\n}\nmodule.exports = main;",
        ),
        (
            "an object logged and handed back",
            "async function main(g: any) {\n    const meta = await g.sys.system.getTableMeta({ instance: 'mongodb', collection: 'customers' });\n    g.logger.log('meta ', meta);\n    return meta;\n}\nmodule.exports = main;",
        ),
        (
            "a number logged and handed back",
            "async function main(g: any) {\n    let count = await g.sys.db.count({ instance: 'mongodb', collection: 'customers' });\n    g.logger.log('count ', count);\n    return count;\n}\nmodule.exports = main;",
        ),
        (
            "what a call throws, logged",
            "async function main(g: any) {\n    let rows = await g.sys.db.getAll({ instance: 'mongodb', collection: 'missing' });\n    g.logger.log(rows);\n    return rows;\n}\nmodule.exports = main;",
        ),
        (
            "handed back without await",
            "async function main(g: any) {\n    if (g.req.query.limit === '2') return g.sys.db.gen.getAllGen({ instance: 'mongodb', table: 'customers' });\n    return await g.sys.db.count({});\n}\nmodule.exports = main;",
        ),
        (
            "one row handed back",
            "async function main(g: any) { return await g.sys.db.getById({ instance: 'mongodb', collection: 'customers', id: g.req.body.id }); }\nmodule.exports = main;",
        ),
        (
            "an object handed back",
            "async function main(g: any) { return await g.sys.system.getTableMeta({ instance: 'mongodb', collection: 'customers' }); }\nmodule.exports = main;",
        ),
        (
            "a number handed back",
            "async function main(g: any) { return await g.sys.db.count({ instance: 'mongodb', collection: 'customers' }); }\nmodule.exports = main;",
        ),
        (
            "a text handed back",
            "async function main(g: any) { return await g.sys.system.getSecret('name'); }\nmodule.exports = main;",
        ),
        (
            "nothing handed back",
            "async function main(g: any) { return await g.sys.cache.getKey('key'); }\nmodule.exports = main;",
        ),
        (
            "what a call throws",
            "async function main(g: any) { return await g.sys.db.getAll({ instance: 'mongodb', collection: 'missing' }); }\nmodule.exports = main;",
        ),
    ] {
        for quiet in [false, true] {
            assert!(same_asked(&runner, name, typescript, &rows, quiet).await, "{name} must run lean");
        }
        // The code is what the reading of its text takes for code which hands back.
        let hands_back =
            am_parse::lean::lean(&am_tsc::to_javascript(typescript).expect("compiles").code).expect("lean").hands_back;
        assert!(hands_back, "{name}");
    }
    // Every kind of row alone, and none.
    for (at, row) in rows.iter().enumerate() {
        assert!(
            same_asked(&runner, &format!("row {at}"), HANDS_BACK, std::slice::from_ref(row), true).await,
            "row {at} must run lean"
        );
    }
    assert!(same_asked(&runner, "no rows", HANDS_BACK, &[], true).await);
    // And logged on the way, as the logger writes them.
    for (at, row) in rows.iter().enumerate() {
        assert!(
            same_asked(&runner, &format!("row {at} logged"), LOGS_AND_HANDS_BACK, std::slice::from_ref(row), false)
                .await,
            "row {at} logged must run lean"
        );
    }
    assert!(same_asked(&runner, "no rows logged", LOGS_AND_HANDS_BACK, &[], false).await);
    // What is not sure of an answer is not handed back : the code is handed it, and what it can not be handed
    // (a regular expression) gives the run up. The runner answers.
    let unsure = [Bson::Document(doc! { "pattern": am_value::js::value::regex("^a", "i") })];
    assert!(!same_asked(&runner, "a regular expression", HANDS_BACK, &unsure, true).await);
}

#[tokio::test]
async fn code_which_looks_at_what_it_is_answered_leaves_what_the_runner_of_node_leaves() {
    let Some((runner, _folder)) = runner().await else { return };
    // Rows the code can be handed here : no bytes, no regular expression.
    let rows = rows_of_every_kind();
    for (name, typescript) in [
        (
            "rows are looked at",
            "async function main(g: any) {
    const rows = await g.sys.db.getAll({ instance: 'mongodb', collection: 'customers', find: { names: g.req.body.names, at: undefined, n: NaN, big: 5n } });
    g.logger.log('rows', rows.length);
    const first = rows[0];
    const second = rows[1];
    return {
        rows,
        ids: [String(first._id), first._id.toHexString(), `${first._id}`, first._id + '', first._id.equals(first._id), first._id.equals(second._id), first._id.equals('60ae24c8c37cd955cc144162'), first._id._bsontype, Object.keys(first._id), typeof first._id, JSON.stringify({ id: first._id })],
        dates: [first.createdAt.getTime(), +first.createdAt, first.createdAt.valueOf(), first.createdAt.toISOString(), first.createdAt.toJSON(), JSON.stringify(first.createdAt), first.createdAt.getUTCFullYear(), first.createdAt.getUTCMonth(), first.createdAt.getUTCDate(), first.createdAt.getUTCDay(), first.createdAt.getUTCHours(), first.createdAt.getUTCMinutes(), first.createdAt.getUTCSeconds(), first.createdAt.getUTCMilliseconds(), first.createdAt > second.createdAt, first.createdAt - second.createdAt, second.createdAt.toISOString(), second.far.toISOString(), second.edge.toJSON(), second.never.toJSON(), isNaN(second.never), second.never.getTime(), typeof first.createdAt, Object.keys(first.createdAt)],
        numbers: [second.nan, second.inf, Object.is(second.zero, -0), second.tiny, second.huge, second.big, second.third, second.safe, second.long, second.least, second.decimal, typeof second.long, second.symbol, second.max],
        gone: ['gone' in second, second.gone, Object.keys(first.tags[2]), first.tags.length, 1 in first.tags],
        keys: [Object.keys(rows[2]), rows[2].inner, typeof rows[2].then, Object.keys(rows[2]['__pro' + 'to__'])],
        others: rows.slice(3),
    };
}
module.exports = main;",
        ),
        (
            "calls follow each other with what the one before answered",
            "async function main(g: any) {
    const one = await g.sys.db.getById({ instance: 'mongodb', collection: 'customers', id: g.req.body.id });
    const count = await g.sys.db.count({ instance: 'mongodb', collection: 'orders', find: { owner: one._id, since: one.createdAt, tags: one.tags, address: one.address } });
    const names = await g.sys.db.distinct({ instance: 'mongodb', collection: 'customers', distinctField: 'name' }, true);
    g.req.query.count = count;
    return { name: one.name, count, names };
}
module.exports = main;",
        ),
        (
            "calls are made together",
            "async function main(g: any) {
    const first = await g.sys.db.count({ collection: 'a' });
    const [rows, secret, key] = await Promise.all([g.sys.db.query({ collection: 'b', find: { n: first } }), g.sys.system.getSecret('name'), g.sys.cache.getKey('k')]);
    return { first, rows: rows.length, secret, key: key === undefined };
}
module.exports = main;",
        ),
        (
            "what a call throws is caught, or is what the code throws",
            "async function main(g: any) {
    const caught = await g.sys.db.getAll({ collection: 'missing' }).catch((errors: any) => errors);
    g.res.warnings = caught;
    return await g.sys.db.count({ collection: 'missing' });
}
module.exports = main;",
        ),
        (
            "dates and ids are the code's to change",
            "async function main(g: any) {
    const row = await g.sys.db.getById({ collection: 'customers', id: 1 });
    row.createdAt.setUTCFullYear(2031, 0, 31); row.createdAt.setUTCHours(25, 61, 61, 1001); row.createdAt.note = 'kept';
    const moved = row.createdAt.setTime(row.createdAt.getTime() + 1);
    row._id.hex = 'changed'; row._id.more = 1;
    return { row, moved, same: row._id.equals('changed'), id: JSON.stringify(row._id), keys: Object.keys(row._id) };
}
module.exports = main;",
        ),
        (
            "something goes on while a call is waited for",
            "async function later(g: any, turns: number) { for (let turn = 0; turn < turns; turn++) await null; g.req.body.seen = (g.req.body.seen || '') + turns + (g.res.output === undefined ? 'n' : 'y') + ';'; }
async function main(g: any) {
    const of = { req: g.req, res: g.res };
    later(of, 1); later(of, 4);
    const count = await g.sys.db.count({ collection: 'a' });
    later(of, 2); later(of, 7);
    g.req.body.after = g.req.body.seen;
    const rows = await g.sys.db.getAll({ collection: 'b' });
    later(of, 1); later(of, 3); later(of, 5);
    return { count, rows: rows.length, seen: g.req.body.seen };
}
module.exports = main;",
        ),
    ] {
        for quiet in [false, true] {
            assert!(same_asked(&runner, name, typescript, &rows, quiet).await, "{name} must run lean");
        }
    }
    // What the engine of the server does not do as the one of a sandbox, or can not be handed : the run is given
    // up, the runner answers, and no call is made twice (the sandbox is answered what the run was).
    for (name, typescript, rows) in [
        (
            "the year of a date in the time of a place",
            "async function main(g: any) { const row = await g.sys.db.getById({}); return row.createdAt.getFullYear(); }\nmodule.exports = main;",
            rows.clone(),
        ),
        (
            "a date as a text",
            "async function main(g: any) { const row = await g.sys.db.getById({}); return `at ${row.createdAt}`; }\nmodule.exports = main;",
            rows.clone(),
        ),
        (
            "a call which writes",
            "async function main(g: any) { const db = g.sys.db; const count = await db.count({}); return await db['update' + 'ById']({ id: count }); }\nmodule.exports = main;",
            rows.clone(),
        ),
        (
            "a call which is not waited for",
            "async function main(g: any) { g.sys.db.count({}); return 1; }\nmodule.exports = main;",
            rows.clone(),
        ),
        (
            "bytes",
            "async function main(g: any) { const rows = await g.sys.db.getAll({}); return rows.length; }\nmodule.exports = main;",
            vec![Bson::Document(
                doc! { "bytes": bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: vec![1, 2, 255] } },
            )],
        ),
        (
            "a call which asks for the hooks of its API",
            "async function main(g: any) { return await g.sys.db.getAll({ collection: 'customers', skipHookRunning: false }); }\nmodule.exports = main;",
            rows.clone(),
        ),
    ] {
        assert!(!same_asked(&runner, name, typescript, &rows, true).await, "{name} was not given up");
    }
}

/// Runs code which asks `g.sys` in the engine of this process, answered by [`Answers`] : what it left or why it
/// was given up, and the calls which were made.
async fn asked_here(
    account: &str,
    typescript: &str,
    rows: &[Bson],
    ids: bool,
) -> (Result<(Document, Document), GivenUp>, Vec<String>, Vec<Answered>) {
    let group = pieces(&[typescript], true);
    let here = Answers::of(rows, false);
    let calls = |_: &Document| Arc::clone(&here) as Arc<dyn Calls>;
    let mut req = request(Bson::Document(Document::new()), Bson::Document(Document::new()));
    let left = asked(account, &group, &mut req, &Document::new(), true, Duration::from_secs(30), ids, false, &calls)
        .await
        .expect("lean code");
    let made = here.made.lock().iter().map(|(api, _)| api.clone()).collect();
    match left {
        Ok(left) => (Ok((left.changed, left.res)), made, Vec::new()),
        Err((why, answered)) => (Err(why), made, answered),
    }
}

#[tokio::test]
async fn a_run_which_asks_too_much_or_too_long_goes_to_its_sandbox_with_what_it_was_answered() {
    let wrapped = |body: &str| format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
    let rows = rows_of_every_kind();
    // Calls one after the other : each is a run made again from its start. A few are fine.
    let four = wrapped(
        "let sum = 0;\nfor (const name of ['a', 'b', 'c', 'd']) sum += await g.sys.db.count({ collection: name });\nreturn sum;",
    );
    let (left, made, _) = asked_here("rounds", &four, &rows, true).await;
    assert_eq!(left.expect("done").1.get("output"), Some(&Bson::Int32(28)));
    assert_eq!(made.len(), 4, "each call is made once, however often the run is made again");
    // More of them : the code is not lean after all, and stays in its sandbox ; what it was answered goes there.
    let five = wrapped(
        "let sum = 0;\nfor (const name of ['a', 'b', 'c', 'd', 'e']) sum += await g.sys.db.count({ collection: name });\nreturn sum;",
    );
    let (left, made, answered) = asked_here("rounds", &five, &rows, true).await;
    assert!(matches!(left, Err(GivenUp::NotLean(_))), "{left:?}");
    assert_eq!((made.len(), answered.len()), (4, 4));
    assert!(!known(&am_tsc::to_javascript(&five).expect("compiles").code.into()).is_lean(), "it stays in its sandbox");
    // Many calls made together.
    let many = wrapped(
        "const counts = await Promise.all(Array.from({ length: 17 }, (_, at) => g.sys.db.count({ collection: 'c' + at })));\nreturn counts.length;",
    );
    let (left, made, _) = asked_here("rounds", &many, &rows, true).await;
    assert!(matches!(left, Err(GivenUp::NotLean(_))), "{left:?}");
    assert!(made.is_empty(), "none of them was made");
    let some = wrapped(
        "const counts = await Promise.all(Array.from({ length: 16 }, (_, at) => g.sys.db.count({ collection: 'c' + at })));\nreturn counts.length;",
    );
    assert_eq!(asked_here("rounds", &some, &rows, true).await.0.expect("done").1.get("output"), Some(&Bson::Int32(16)));
    // An answer the code looks at has a size ; one it hands back unseen is as large as it is.
    let large: Vec<Bson> =
        (0..2000).map(|at| Bson::Document(doc! { "n": at, "text": "a row of some length, as rows are" })).collect();
    let looks = wrapped("const rows = await g.sys.db.getAll({ collection: 'large' });\nreturn rows.length;");
    let (left, made, answered) = asked_here("sizes", &looks, &large, true).await;
    // The size is the rows', not the code's : the run is given up, the code is still lean.
    assert!(matches!(left, Err(GivenUp::Unsure(_))), "{left:?}");
    assert_eq!((made.len(), answered.len()), (1, 0), "the call was made, and what it gave is not kept twice");
    assert!(known(&am_tsc::to_javascript(&looks).expect("compiles").code.into()).is_lean(), "smaller rows run here");
    let (left, made, _) = asked_here("sizes", HANDS_BACK, &large, true).await;
    assert_eq!(left.expect("done").1.get_array("output").map(Vec::len).ok(), Some(2000));
    assert_eq!(made, ["db.getAll"]);
    // So are rows which are only logged on the way : the logger is handed no rows here.
    let (left, made, _) = asked_here("sizes", LOGS_AND_HANDS_BACK, &large, true).await;
    assert_eq!(left.expect("done").1.get_array("output").map(Vec::len).ok(), Some(2000));
    assert_eq!(made, ["db.getAll"]);
    // An id of MongoDB where the account may have its own class of ids : handed back it is its hex either way ;
    // looked at, the run is given up, and the sandbox is answered what the run was.
    let (left, _, _) = asked_here("ids", HANDS_BACK, &rows, false).await;
    assert!(left.is_ok());
    let looks =
        wrapped("const rows = await g.sys.db.getAll({ collection: 'customers' });\nreturn String(rows[0]._id);");
    let (left, made, answered) = asked_here("ids", &looks, &rows, false).await;
    assert!(matches!(&left, Err(GivenUp::Unsure(why)) if why.contains("class of ids")), "{left:?}");
    assert_eq!((made.len(), answered.len()), (1, 1));
    assert_eq!(
        asked_here("ids", &looks, &rows, true).await.0.expect("done").1.get_str("output").ok(),
        Some("60ae24c8c37cd955cc144162")
    );
    // What the sandbox is answered is what the run was : the same call the same answer, in the order of the calls,
    // until the code asks something else.
    let before = AnsweredBefore::of(answered);
    let args = vec![Bson::Document(doc! { "collection": "customers" })];
    assert_eq!(before.next("db.getAll", &[Bson::Document(doc! { "collection": "others" })]), None, "another call");
    assert_eq!(before.next("db.getAll", &args), None, "nothing of what was answered is used after another call");
    let (_, _, answered) = asked_here("ids", &looks, &rows, false).await;
    let before = AnsweredBefore::of(answered);
    let again = before.next("db.getAll", &args).expect("the answer of the run");
    assert!(again.written.is_some_and(|written| !written.plain && written.json.starts_with(br#"[{"_id":{"$am":"o""#)));
    assert_eq!(before.next("db.getAll", &args), None, "each answer once");
}

#[test]
fn a_call_only_reads_when_it_is_one_which_reads_and_asks_for_no_hooks() {
    let of = |query: Document| vec![Bson::Document(query)];
    assert!(only_reads("db.getAll", &of(doc! { "collection": "c" })));
    assert!(only_reads("db.gen.queryGen", &of(doc! { "table": "c", "skipHookRunning": true })));
    assert!(only_reads("db.count", &of(doc! { "skipHookRunning": Bson::Null })));
    assert!(only_reads("db.count", &of(doc! { "skipHookRunning": Bson::Undefined })));
    assert!(only_reads("db.count", &[]));
    assert!(only_reads("db.count", &[Bson::String("no object".to_owned())]));
    assert!(only_reads("system.getSecret", &[Bson::String("name".to_owned())]));
    assert!(only_reads("cache.getKey", &of(doc! { "skipHookRunning": false })), "no API of a table");
    // The hooks of an API are code : a call which asks for them may do anything.
    for skip in [Bson::Boolean(false), Bson::Int32(0), Bson::String(String::new())] {
        assert!(!only_reads("db.getAll", &of(doc! { "collection": "c", "skipHookRunning": skip.clone() })), "{skip:?}");
        assert!(!only_reads("db.gen.getByIdGen", &of(doc! { "skipHookRunning": skip })));
    }
    // What is no call which reads, whatever a run says.
    for api in [
        "db.updateById",
        "db.aggregate",
        "db.getAllByStream",
        "system.callExternalApi",
        "cache.setKey",
        "test.mock",
        "db.gen.updateByIdGen",
        "",
    ] {
        assert!(!only_reads(api, &[]), "{api}");
    }
}

#[test]
fn code_whose_runs_take_long_goes_back_to_its_sandbox() {
    let code =
        "\"use strict\";\nasync function main(g) { return g.req.body.rows.map(row => row.n); }\nmodule.exports = main;";
    let code = known(&code.into());
    assert!(code.is_lean());
    // A run which takes long now and then changes nothing.
    for _ in 0..100 {
        code.ran.fetch_add(1, Ordering::Relaxed);
    }
    for _ in 0..GIVEN_UP_OFTEN {
        code.was_slow(SLOW * 2);
    }
    assert!(code.is_lean());
    // Most of them : the engine of its sandbox runs it faster.
    for _ in 0..50 {
        code.was_slow(SLOW * 2);
    }
    assert!(!code.is_lean());
}

/// How long a lean run takes, and what an engine costs : a measurement, not a check.
/// `cargo test --profile fast -p am-core --lib lean::parity::measured -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn measured() {
    use std::time::Instant;

    let group = pieces(&[SCOPING], false);
    let request = request(Bson::Document(Document::new()), Bson::Document(Document::new()));
    let res = doc! { "errors": [] };
    let run = |account: &str| {
        let mut req = request.clone();
        let left = ran(account, &group, &mut req, &res, true, Duration::from_secs(5));
        assert!(matches!(left, Some(Ok(_))), "{left:?}");
    };
    // The first run of an account on a thread makes its engine and loads the code.
    let started = Instant::now();
    run("measured");
    let first = started.elapsed();
    let count = 200_000_u32;
    let started = Instant::now();
    for _ in 0..count {
        run("measured");
    }
    let each = started.elapsed() / count;
    // The request alone : what is copied for every run of the measurement.
    let started = Instant::now();
    for _ in 0..count {
        std::hint::black_box(request.clone());
    }
    let copied = started.elapsed() / count;
    // Engines of other accounts : what one costs to make.
    let started = Instant::now();
    for number in 0..20 {
        run(&format!("measured-{number}"));
    }
    let made = started.elapsed() / 20;
    // What a run costs whatever its code does : code which does nothing, on the same request and on an empty one.
    let nothing = pieces(&["async function main(g: any) {}\nmodule.exports = main;"], false);
    let sync = pieces(&["function main(g: any) {}\nmodule.exports = main;"], false);
    let timed = |group: &[CodeToRun], request: &Document| {
        let started = Instant::now();
        for _ in 0..count {
            let mut req = request.clone();
            let left = ran("measured", group, &mut req, &res, true, Duration::from_secs(5));
            assert!(matches!(left, Some(Ok(_))));
        }
        started.elapsed() / count
    };
    let small = doc! { "body": {}, "requestId": "01A" };
    println!(
        "code which does nothing : {:?} on the request, {:?} on a request of two parts ({:?} when it is no async function)",
        timed(&nothing, &request),
        timed(&nothing, &small),
        timed(&sync, &small)
    );
    let started = Instant::now();
    for _ in 0..count {
        std::hint::black_box(small.clone());
    }
    println!("(the request of two parts is copied in {:?})", started.elapsed() / count);
    println!(
        "{}",
        am_jslib::lean::measured(&am_jslib::lean::Host {
            types: am_sandbox::TYPES_JS,
            globals: &am_code::lean::GLOBALS_OF_LEAN,
            reads: &am_code::lean::READS
        })
    );
    println!(
        "a lean run of the hook of the benchmarks : {each:?} (of which {copied:?} copy the request of the test) ; the first one {first:?} ; an engine with its first run {made:?}"
    );
}

/// Code which does nothing, on a request of two parts, for a few seconds : to look at with a profiler.
#[test]
#[ignore = "a measurement"]
fn measured_nothing() {
    let group = pieces(&["async function main(g: any) {}\nmodule.exports = main;"], false);
    let small = doc! { "body": {}, "requestId": "01A" };
    let res = doc! { "errors": [] };
    let started = std::time::Instant::now();
    let mut count = 0_u32;
    while started.elapsed() < Duration::from_secs(6) {
        for _ in 0..1000 {
            let mut req = small.clone();
            let left = ran("measured", &group, &mut req, &res, true, Duration::from_secs(5));
            assert!(matches!(left, Some(Ok(_))));
        }
        count += 1000;
    }
    println!("{:?} a run", started.elapsed() / count);
}
