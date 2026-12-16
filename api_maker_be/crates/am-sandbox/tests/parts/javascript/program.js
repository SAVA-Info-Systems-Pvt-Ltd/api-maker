// The cases of the run in parts (`../cases.json`), in JavaScript : one piece of code for all of them. The driver
// (`../../parts.rs`) puts the id of the case in `g.req.params.case`, and this does what the case says with the
// request and the answer. What the server reads afterwards was recorded from this file, on Node.js : it is what the
// program of every other language is held to.
//
// A case of several pieces of code is this file once for each piece : a piece knows which one it is by what the
// pieces before it left (`C03`, `C04`, `E23`). A case which runs the code of another one (`does`) has no code here.

const long = 'x'.repeat(80);
// Half of a pair of UTF-16 : a text which holds it is no text of UTF-8, and `JSON.stringify` writes it as an escape
// the reader of the server refuses.
const half = String.fromCharCode(0xd800);

/** `1` in so many lists, one in the other. */
function nested(deep) {
    let list = 1;
    for (let i = 0; i < deep; i++) list = [list];
    return list;
}

// A request the code closed refuses a new value the way the language does : JavaScript throws in strict code only.
function closed(g) {
    'use strict';
    Object.freeze(g.req);
    let thrown = 'nothing';
    try {
        g.req.headers = {};
    } catch (e) {
        thrown = e instanceof TypeError;
    }
    return [thrown, g.req.headers.accept, Object.isFrozen(g.req)];
}

module.exports = async g => {
    switch (g.req.params.case) {
        // ── The parts of a request.
        // Nothing is read : of the request, of what an API made, of a part which is kept.
        case 'A01': case 'E04a': case 'E14': case 'E28c': case 'E31': case 'E48':
            return undefined;
        case 'A02':
            return [g.req.auth.authAMDB.country, g.req.headers['x-long'].length, g.req.list.length, Object.keys(g.req).join(','), g.req.requestId, 'apiUser' in g.req];
        case 'A03':
            g.req.query.find = { $and: [g.req.query.find, { country: g.req.auth.authAMDB.country }] };
            return undefined;
        case 'A04':
            g.req.headers = { only: 'this' };
            g.req.apiUser = null;
            g.req.requestId = 'r2';
            g.req.added = { a: 'b' };
            return undefined;
        case 'A05':
            g.req.auth = JSON.parse(JSON.stringify(g.req.auth));
            g.req.list = [g.req.list[0], 'b'];
            return g.req.auth.authAMDB.country;
        case 'A06':
            delete g.req.list;
            delete g.req.auth;
            return ['list' in g.req, g.req.auth === undefined, Object.keys(g.req).join(',')];
        case 'A07':
            Object.defineProperty(g.req, 'headers', { value: { a: 'b' }, enumerable: true, writable: true, configurable: true });
            return g.req.headers.a;
        case 'A08': {
            const copy = { ...g.req };
            copy.headers.added = 'yes';
            copy.body = 'not of the request';
            return [JSON.parse(JSON.stringify(g.req)).auth.authAMDB.country, g.req.headers.added, g.req.body.kept];
        }
        case 'A09': {
            const made = Object.create(g.req);
            made.headers = 'its own';
            return [made.headers, typeof g.req.headers, made.auth.authAMDB.country, Object.keys(made).join(',')];
        }
        case 'A10':
            return closed(g);
        case 'A11': {
            const mine = g.req.body.text;
            await new Promise(done => setTimeout(done, g.req.body.wait));
            g.req.headers.seen = mine;
            return [mine, g.req.body.text];
        }

        // ── What an API made, for the hooks which follow it.
        case 'B01':
            g.res.shared.seen = true;
            return undefined;
        case 'B02':
            g.res.shared.count = g.res.output.length;
            return undefined;
        case 'B03':
            g.res.output[0].name = 'changed';
            g.res.output.push({ id: 3 });
            return undefined;
        case 'B04':
            g.res.output = { rows: 0 };
            return undefined;
        case 'B05':
            delete g.res.output;
            return undefined;
        case 'B06':
            g.res.shared.text = JSON.stringify(g.res).length > 40;
            return undefined;

        // ── Everything else a run leaves.
        case 'C01':
            return { sum: g.req.body.a + 1, path: g.req.params.apiPath };
        case 'C02':
            g.req.query.find.owner = 5;
            g.req.added = [1];
            g.res.headers = { 'X-One': 'a' };
            g.res.statusCode = 201;
            return undefined;
        // Two pieces : the first leaves `shared.first`, by which the second knows that it is the second.
        case 'C03': case 'C04':
            if (!g.res.shared.first) {
                g.res.shared.first = true;
                return 'first';
            }
            g.res.shared.second = true;
            return g.res.output + ' second';
        case 'C05':
            g.req.query.seen = true;
            throw [{ code: 400, message: 'no', field: 'a' }];
        case 'C06':
            g.res.errors = [{ code: 403, message: 'closed' }];
            return undefined;
        case 'C07':
            g.logger.log('a', 1, true);
            g.logger.error({ b: [1] });
            return undefined;
        case 'C08':
            g.logger.log('a', 1, true);
            return undefined;

        case 'E01':
            return Object.keys(g.req).map(k => k + ':' + typeof Object.getOwnPropertyDescriptor(g.req, k).get);
        case 'E02':
            return [typeof g.req.body, typeof g.req.query, typeof g.req.params, typeof g.req.headers];
        case 'E03': case 'E06':
            return Object.keys(g.req).join(',');
        case 'E04b':
            return [g.req.apiUser.username, typeof g.req.apiUser._id, typeof g.req.apiUser.at, g.req.apiUser.groupsDB.length];
        case 'E04c':
            g.req.apiUser.username = 'other';
            return undefined;
        case 'E05':
            return 'é😀 ' + g.req.query.find.city + ' ' + g.req.after;
        case 'E07':
            return ['none' in g.req, typeof g.req.none, 'auth' in g.req];
        case 'E08':
            g.req.query = undefined;
            g.req.requestId = undefined;
            g.req.fn = () => 1;
            return undefined;
        case 'E09':
            g.req.headers = { 'x-long': long, accept: '*/*' };
            return undefined;
        case 'E10':
            g.req.query = { limit: g.req.query.limit, find: g.req.query.find };
            return undefined;
        case 'E11':
            return [typeof g.req.body.long, typeof g.req.body.decimal, String(g.req.body.i), g.req.body.big, g.req.body.small, Object.keys(g.req.body.nested).join(',')];
        case 'E13':
            g.res.shared.kind = typeof g.res.output[0].at + (g.res.output[0].at instanceof Date);
            return undefined;
        case 'E15':
            g.res.output = undefined;
            return undefined;
        case 'E15b':
            g.res.output = null;
            return undefined;
        case 'E16':
            g.logger.log('before');
            g.req.query.limit = 5;
            g.req.body.self = g.req.body;
            g.res.statusCode = 201;
            return undefined;
        case 'E16b':
            g.req.body = 10n;
            return undefined;
        case 'E19': {
            const rows = await g.sys.db.getAll({ instance: 'mongodb', collection: 'c' });
            return [rows.length, g.req.query.limit];
        }
        case 'E20': case 'E20b':
            g.res.headers = { 'X-One': 'a' };
            return 1;
        // Never run : the runner does not have the utility classes the run names.
        case 'E22':
            return 1;
        // Two pieces : the first adds `first` to the request, by which the second knows that it is the second.
        case 'E23':
            if (!('first' in g.req)) {
                g.req.query.limit = 1;
                g.req.first = true;
                return undefined;
            }
            g.req.query.limit += 1;
            delete g.req.first;
            g.req.second = g.req.headers.accept;
            return undefined;
        case 'E24': {
            const limit = g.req.query.limit;
            g.req.query.limit = 99;
            g.req.query.limit = limit;
            g.req.headers.accept;
            return undefined;
        }
        case 'E25':
            g.req.nothing = undefined;
            g.req.fn = () => 1;
            g.req.when = new Date(5);
            g.req.nan = NaN;
            g.req.nested = { a: undefined, b: [undefined, () => 1] };
            return undefined;
        case 'E26':
            return [typeof g.req.body, Array.isArray(g.req.list), g.req.list.length];
        case 'E27':
            return [typeof g.req.body, g.req.eventData.a];
        case 'E28a':
            return [{ id: 1, name: 'é "q"', at: new Date(5), n: 1.5, big: 1e21, none: undefined }, null, 'text'];
        case 'E28b':
            return { rows: [1] };
        case 'E29':
            delete g.req.list;
            g.req.list = ['other'];
            delete g.req.auth;
            g.req.auth = { authAMDB: { name: long, country: 'India' } };
            return Object.keys(g.req).join(',');
        case 'E30':
            return g.req.body.n * 2;
        case 'E35':
            return { count: 2 };
        case 'E40':
            g.req.same = new Date(g.req.same.valueOf ? g.req.same.valueOf() : g.req.same);
            g.req.query.since = new Date(7);
            return undefined;
        case 'E41':
            g.req.headers['X-New'] = 1;
            return undefined;
        case 'E43':
            g.req.params = null;
            g.req.headers = 'none';
            g.req.query = [1];
            g.req.body = 'text';
            return undefined;
        case 'E44':
            console.log('printed', 1);
            process.stdout.write('no end of line');
            return undefined;
        case 'E45':
            throw 'a text';
        case 'E47':
            g.res.shared.n = g.res.output.length;
            return undefined;
        case 'E49':
            return [Object.keys(g.res).join(','), g.res.shared.a, g.res.logs.length];

        // ── What the server can not read of what this runner writes : the run ends with an error which says so, and
        // a call is answered with one at once.
        case 'E33a':
            return { bad: `a${half}b`, ok: 1 };
        case 'E33c':
            try {
                await g.sys.db.getAll({ instance: 'mongodb', collection: `a${half}b` });
                return 'the call was answered';
            } catch (e) {
                return e;
            }
        case 'E33d':
            g.req.query.name = `a${half}b`;
            return undefined;
        case 'E50':
            return nested(600);
        case 'E53':
            g.req.query.deep = nested(600);
            return undefined;

        default:
            throw new Error(`the program of JavaScript has no case '${g.req.params.case}'`);
    }
};
