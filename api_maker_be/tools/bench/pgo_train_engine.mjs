// What the library of the engine of a release is trained on when it is built with a profile of its runs (PGO,
// scripts/release/pgo.sh --for=engine) : an app whose engine runs inside its own process, the library loaded through
// its addon of Node-API as the client of JavaScript loads it (clients/js/src/library.js), on a project of Supabase. What
// an app asks of it, and nothing over the network : the REST of its tables (reads with filters, orders and counts, rows
// of two tables at once, inserts, updates, deletes, a function), Auth (users made by the service role, signed in, their
// own rows read and written under their token, tokens refreshed), Storage (files up, down, listed, removed), Realtime
// (the changes of a table and the broadcasts of a channel, heard on its sockets) and g.sys (the calls the code of API
// Maker makes), a few seconds each, as many at once as an app sends. How often a function ran is what the compiler
// lays the library out by : what matters is that the common paths ran, and ran about as often as they do. Every answer
// meant to be good is counted : it stops with a failure when a kind of work never answers well, because a profile of
// errors is no profile.
//
//   PGO_CLIENT=clients/js/src/library.js AM_ENGINE_LIBRARY=<libam_engine> AM_ENGINE_ADDON=<am_engine.node> \
//       node tools/bench/pgo_train_engine.mjs <the api_maker folder of the project>
//
// The server of a release is trained on the same project (pgo.sh --for=server) : the same work asked of a server which
// answers over the network, g.sys left out, which only the library hands over.
//
//   PGO_URL=http://127.0.0.1:54321 PGO_SERVICE_KEY=<key> PGO_ANON_KEY=<key> node tools/bench/pgo_train_engine.mjs
//
// The database of the project holds the tables of tools/bench/pgo_train_engine.sql, and the project the instance
// `supabase` of its database (src/instances/supabase/supabase.yaml) for g.sys. Options (environment) : PGO_SECONDS=4
// (each kind of work), PGO_CONCURRENCY=16 (requests at once).
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const folder = process.argv[2];
const server = process.env.PGO_URL;
if (!folder && !server) throw new Error('name the api_maker folder of the project : node tools/bench/pgo_train_engine.mjs <folder>, or its server (PGO_URL)');
const here = path.dirname(fileURLToPath(import.meta.url));
const SECONDS = Number(process.env.PGO_SECONDS || 4);
const CONCURRENCY = Number(process.env.PGO_CONCURRENCY || 16);
// The host of a URL is not looked at : the path and the query go to the engine of this process.
const ORIGIN = 'http://127.0.0.1:54321';
const STARTED = Date.now();
// What a stream of the library hands over (crates/am-library/src/wire.rs).
const END = 0;
const DATA = 1;
const FAILED = 3;

/** The library of the engine, in this process. */
async function libraryOf(project) {
    const client = process.env.PGO_CLIENT || path.join(here, '../../clients/js/src/library.js');
    const { engineOf } = await import(pathToFileURL(path.resolve(client)).href);
    return engineOf(path.resolve(project));
}

/** A server of the project, asked over the network by the calls the library has. */
function serverAt(url) {
    const opened = new Map();
    return {
        async ready() {
            for (let tries = 0; tries < 240; tries++) {
                const health = await fetch(`${url}/auth/v1/health`, { headers: { apikey: process.env.PGO_ANON_KEY } }).catch(() => null);
                if (health?.ok) return;
                await new Promise(resolve => setTimeout(resolve, 500));
            }
            throw new Error(`the server does not answer at ${url}`);
        },
        describe: async () => ({ keys: { service_role: process.env.PGO_SERVICE_KEY, anon: process.env.PGO_ANON_KEY } }),
        fetch: (asked, options) => fetch(url + asked.slice(ORIGIN.length), options),
        socket: route => new Promise((resolve, reject) => {
            const socket = new WebSocket(url.replace(/^http/, 'ws') + route);
            const stream = { socket, waiting: [], heard: [] };
            const hand = message => (stream.waiting.length ? stream.waiting.shift()(message) : stream.heard.push(message));
            socket.onmessage = ({ data }) => hand({ kind: DATA, data: Buffer.from(data) });
            socket.onclose = () => hand({ kind: END });
            socket.onerror = () => reject(new Error(`the server refused the socket of ${route.split('?')[0]}`));
            socket.onopen = () => {
                opened.set(stream, socket);
                resolve({ status: 101, stream });
            };
        }),
        next: stream => (stream.heard.length ? Promise.resolve(stream.heard.shift()) : new Promise(resolve => stream.waiting.push(resolve))),
        send(stream, _binary, data) {
            if (stream.socket.readyState !== WebSocket.OPEN) return false;
            stream.socket.send(data.toString('utf8'));
            return true;
        },
        drop: stream => stream.socket.close(),
        close: () => opened.forEach(socket => socket.close()),
    };
}

const engine = server ? serverAt(server) : await libraryOf(folder);
await engine.ready();
const { keys } = await engine.describe();
const service = keys.service_role;
const anon = keys.anon;
if (!service || !anon) throw new Error(`the engine names no keys : ${JSON.stringify(keys)}`);
console.log(`the engine of ${server ?? `${folder} answers in this process`} (${Date.now() - STARTED} ms)`);

/** A request of the app : `{ status, body }`, the body read as JSON when it is JSON. */
async function ask(method, route, { key = service, token = key, body, headers = {} } = {}) {
    const response = await engine.fetch(ORIGIN + route, {
        method,
        headers: {
            apikey: key,
            authorization: `Bearer ${token}`,
            ...(body !== undefined && !(body instanceof Uint8Array) ? { 'content-type': 'application/json' } : {}),
            ...headers,
        },
        body: body === undefined ? undefined : body instanceof Uint8Array ? body : JSON.stringify(body),
    });
    const text = await response.text();
    let read = text;
    if ((response.headers.get('content-type') ?? '').includes('json') && text) {
        try {
            read = JSON.parse(text);
        } catch {
            // As it came.
        }
    }
    return { status: response.status, body: read };
}

/** Whether an answer is good : one of the statuses meant, else said once with what came. */
const told = new Set();
function good(name, answer, ...statuses) {
    if (statuses.includes(answer.status)) return true;
    if (!told.has(name)) {
        told.add(name);
        console.log(`${name} : ${answer.status} ${JSON.stringify(answer.body).slice(0, 300)}`);
    }
    return false;
}

/**
 * Runs one kind of work for SECONDS, `workers` at once, each doing `step(worker, round)` (its answers good or not) over
 * and over : how many were good is said, none good stops the training.
 */
async function work(name, step, workers = CONCURRENCY) {
    const until = Date.now() + SECONDS * 1000;
    let total = 0;
    let fine = 0;
    await Promise.all(
        Array.from({ length: workers }, async (_, worker) => {
            for (let round = 0; Date.now() < until; round++) {
                const said = await step(worker, round);
                for (const one of [said].flat()) {
                    total++;
                    if (one) fine++;
                }
            }
        }),
    );
    console.log(`${name.padEnd(34)} ${String(fine).padStart(8)} good of ${total}`);
    if (fine === 0) throw new Error(`${name} : nothing was answered well`);
}

/** A whole number from 1 to `most`. */
const any = most => 1 + Math.floor(Math.random() * most);

// ── The REST of the tables (PostgREST's grammar), with the service role and with the key of anyone.
await work('rest : reads', async () =>
    good('rest : reads', await ask('GET', `/rest/v1/notes?select=id,text,tags,data,created_at&order=id.desc&limit=20&offset=${any(100)}`), 200),
);
await work('rest : filters (anon)', async () =>
    good(
        'rest : filters (anon)',
        await ask('GET', `/rest/v1/notes?select=id,text,author_id&author_id=eq.${any(20)}&id=gt.${any(200)}&text=like.note*&order=created_at.desc&limit=10`, { key: anon }),
        200,
    ),
);
await work('rest : counts', async () =>
    good(
        'rest : counts',
        await ask('GET', `/rest/v1/notes?select=id&author_id=in.(${any(20)},${any(20)})`, { headers: { prefer: 'count=exact', range: '0-9' } }),
        200,
        206,
    ),
);
await work('rest : rows of two tables', async () =>
    good('rest : rows of two tables', await ask('GET', `/rest/v1/authors?select=id,name,notes(id,text)&id=lte.${any(20)}&limit=5`, { key: anon }), 200),
);
await work('rest : a function', async () =>
    good('rest : a function', await ask('POST', '/rest/v1/rpc/notes_since', { body: { since: '2000-01-01T00:00:00Z' } }), 200),
);
await work('rest : insert, update, delete', async (worker, round) => {
    const made = await ask('POST', '/rest/v1/notes?select=id', {
        body: { text: `trained ${worker} ${round}`, author_id: any(20), tags: ['pgo'], data: { worker, round } },
        headers: { prefer: 'return=representation' },
    });
    if (!good('rest : insert', made, 201)) return false;
    const id = made.body[0].id;
    const changed = await ask('PATCH', `/rest/v1/notes?id=eq.${id}`, { body: { text: `changed ${worker} ${round}` }, headers: { prefer: 'return=minimal' } });
    const removed = await ask('DELETE', `/rest/v1/notes?id=eq.${id}`);
    return [true, good('rest : update', changed, 204, 200), good('rest : delete', removed, 204, 200)];
});
await work('rest : many rows at once', async (worker, round) => {
    const rows = Array.from({ length: 10 }, (_, index) => ({ text: `bulk ${worker} ${round} ${index}`, author_id: any(20) }));
    const made = await ask('POST', '/rest/v1/notes?select=id', { body: rows, headers: { prefer: 'return=representation' } });
    if (!good('rest : many rows', made, 201)) return false;
    const removed = await ask('DELETE', `/rest/v1/notes?id=in.(${made.body.map(row => row.id).join(',')})`);
    return [true, good('rest : many rows removed', removed, 204, 200)];
});

// ── Auth : users made by the service role, then signed in ; their own rows under their token (row level security on
// auth.uid()), their tokens read and refreshed.
const password = 'a password of the training 1';
const users = [];
for (let index = 0; index < Math.min(CONCURRENCY, 8); index++) {
    const email = `pgo-${process.pid}-${index}@example.com`;
    const made = await ask('POST', '/auth/v1/admin/users', { body: { email, password, email_confirm: true } });
    if (!good('auth : a user made', made, 200, 201)) throw new Error('auth : no user could be made');
    users.push({ email });
}
await work(
    'auth : sign in',
    async worker => {
        const user = users[worker % users.length];
        const signed = await ask('POST', '/auth/v1/token?grant_type=password', { key: anon, body: { email: user.email, password } });
        if (!good('auth : sign in', signed, 200)) return false;
        user.token = signed.body.access_token;
        user.refresh = signed.body.refresh_token;
        return true;
    },
    users.length,
);
await work('auth : their own rows', async (worker, round) => {
    const user = users[worker % users.length];
    const options = { key: anon, token: user.token };
    const read = await ask('GET', '/auth/v1/user', options);
    const made = await ask('POST', '/rest/v1/todos', { ...options, body: { title: `todo ${round}` }, headers: { prefer: 'return=minimal' } });
    const listed = await ask('GET', '/rest/v1/todos?select=id,title,done&order=id.desc&limit=10', options);
    const done = await ask('PATCH', '/rest/v1/todos?done=eq.false', { ...options, body: { done: true }, headers: { prefer: 'return=minimal' } });
    return [good('auth : the user', read, 200), good('auth : a row added', made, 201), good('auth : rows read', listed, 200), good('auth : rows changed', done, 204, 200)];
});
await work(
    'auth : tokens refreshed',
    async worker => {
        const user = users[worker % users.length];
        const refreshed = await ask('POST', '/auth/v1/token?grant_type=refresh_token', { key: anon, body: { refresh_token: user.refresh } });
        if (!good('auth : tokens refreshed', refreshed, 200)) return false;
        user.token = refreshed.body.access_token;
        user.refresh = refreshed.body.refresh_token;
        return true;
    },
    users.length,
);

// ── Storage : files up, down, listed and removed, in a bucket of the training.
const bucket = `pgo-${process.pid}`;
good('storage : a bucket', await ask('POST', '/storage/v1/bucket', { body: { id: bucket, name: bucket, public: false } }), 200, 201);
const content = new TextEncoder().encode('the bytes of a file of the training\n'.repeat(64));
await work('storage : up, down, list, remove', async (worker, round) => {
    const file = `w${worker}/${round}.txt`;
    const up = await ask('POST', `/storage/v1/object/${bucket}/${file}`, { body: content, headers: { 'content-type': 'text/plain', 'x-upsert': 'true' } });
    const down = await ask('GET', `/storage/v1/object/${bucket}/${file}`);
    const listed = await ask('POST', `/storage/v1/object/list/${bucket}`, { body: { prefix: `w${worker}/`, limit: 100, offset: 0 } });
    const removed = await ask('DELETE', `/storage/v1/object/${bucket}`, { body: { prefixes: [file] } });
    return [good('storage : up', up, 200, 201), good('storage : down', down, 200), good('storage : list', listed, 200), good('storage : remove', removed, 200)];
});

// Links to a private file which need no token, made and followed, as an app shows its files.
good('storage : a file to link', await ask('POST', `/storage/v1/object/${bucket}/linked.txt`, { body: content, headers: { 'content-type': 'text/plain' } }), 200, 201);
await work('storage : signed links', async () => {
    const signed = await ask('POST', `/storage/v1/object/sign/${bucket}/linked.txt`, { body: { expiresIn: 60 } });
    if (!good('storage : a signed link', signed, 200)) return false;
    return [true, good('storage : a link followed', await ask('GET', `/storage/v1${signed.body.signedURL}`), 200)];
});

// ── Realtime : sockets which follow the changes of notes and the broadcasts of their channel. The feed of the database
// starts with the first subscription : the first change may take a while, then they come as the rows do.
const sockets = [];
for (let index = 0; index < 4; index++) {
    const opened = await engine.socket(`/realtime/v1/websocket?apikey=${service}&vsn=1.0.0`);
    if (opened.status !== 101) throw new Error(`realtime : the socket was refused : ${opened.status} ${opened.body.toString('utf8').slice(0, 300)}`);
    const socket = { stream: opened.stream, topic: `realtime:pgo-${index}`, joined: null, changes: 0, broadcasts: 0, ended: null };
    let joined;
    socket.joined = new Promise(resolve => (joined = resolve));
    socket.ended = (async () => {
        for (;;) {
            const { kind, data } = await engine.next(socket.stream);
            if (kind === END || kind === FAILED) return;
            if (kind !== DATA) continue;
            const said = JSON.parse(data.toString('utf8'));
            if (said.event === 'phx_reply' && said.ref === '1') joined(said.payload?.status === 'ok');
            else if (said.event === 'postgres_changes') socket.changes++;
            else if (said.event === 'broadcast') socket.broadcasts++;
        }
    })();
    const join = {
        topic: socket.topic,
        event: 'phx_join',
        payload: {
            config: { broadcast: { self: true }, postgres_changes: [{ event: '*', schema: 'public', table: 'notes' }] },
            access_token: service,
        },
        ref: '1',
        join_ref: '1',
    };
    engine.send(socket.stream, false, Buffer.from(JSON.stringify(join)));
    if (!(await socket.joined)) throw new Error(`realtime : ${socket.topic} was not joined`);
    sockets.push(socket);
}
const heard = () => sockets.reduce((sum, socket) => sum + socket.changes, 0);
for (let tries = 0; heard() === 0 && tries < 120; tries++) {
    await ask('POST', '/rest/v1/notes', { body: { text: `realtime ${tries}` }, headers: { prefer: 'return=minimal' } });
    await new Promise(resolve => setTimeout(resolve, 500));
}
if (heard() === 0) throw new Error('realtime : no change of the table reached its sockets in 60 s');
await work('realtime : changes and broadcasts', async (worker, round) => {
    const made = await ask('POST', '/rest/v1/notes', { body: { text: `heard ${worker} ${round}` }, headers: { prefer: 'return=minimal' } });
    const socket = sockets[worker % sockets.length];
    const sent = engine.send(
        socket.stream,
        false,
        Buffer.from(JSON.stringify({ topic: socket.topic, event: 'broadcast', payload: { type: 'broadcast', event: 'tick', payload: { worker, round } }, ref: null })),
    );
    if (round % 20 === 0) engine.send(socket.stream, false, Buffer.from(JSON.stringify({ topic: 'phoenix', event: 'heartbeat', payload: {}, ref: String(round) })));
    return [good('realtime : a change', made, 201), sent];
});
// What is still on its way arrives, then the sockets close.
await new Promise(resolve => setTimeout(resolve, 1000));
const broadcasts = sockets.reduce((sum, socket) => sum + socket.broadcasts, 0);
console.log(`${'realtime : heard'.padEnd(34)} ${String(heard()).padStart(8)} changes, ${broadcasts} broadcasts`);
if (broadcasts === 0) throw new Error('realtime : no broadcast came back to its socket');
for (const socket of sockets) engine.drop(socket.stream);
await Promise.all(sockets.map(socket => socket.ended));

// A server hands g.sys to the code it runs, never over the network : its training ends here.
if (server) {
    console.log(`trained in ${((Date.now() - STARTED) / 1000).toFixed(1)} s`);
    engine.close();
    process.exit(0);
}

// ── g.sys : the calls of the code of API Maker, on the instance of the project's database. A table of no schema of
// API Maker names its primary key to the calls by id.
const notes = { instance: 'supabase', database: 'postgres', collection: 'public.notes' };
const byId = { ...notes, primaryKey: 'id' };
const said = answer => {
    try {
        return JSON.parse(answer.body.toString('utf8'));
    } catch {
        return { ok: false, errors: [{ message: answer.body.toString('utf8').slice(0, 300) }] };
    }
};
async function call(name, ...args) {
    const answer = await engine.sys(name, JSON.stringify(args), true);
    if (answer.stream !== null) {
        // Rows handed over as they come : read to their end.
        let rows = 0;
        for (;;) {
            const { kind, data } = await engine.next(answer.stream);
            if (kind !== DATA) break;
            const line = JSON.parse(data.toString('utf8'));
            if (line.done) {
                engine.drop(answer.stream);
                return line.done.ok ? { ok: true, value: rows } : line.done;
            }
            rows += (line.rows ?? []).length;
        }
        engine.drop(answer.stream);
        return { ok: false, errors: [{ message: 'the rows stopped before their end' }] };
    }
    return said(answer);
}
const right = (name, answer) => {
    if (answer.ok) return true;
    if (!told.has(name)) {
        told.add(name);
        console.log(`${name} : ${JSON.stringify(answer.errors ?? answer).slice(0, 300)}`);
    }
    return false;
};
await work('g : reads', async () => [
    right('g : getAllGen', await call('db.gen.getAllGen', { ...notes, queryParams: { limit: 20, sort: '-id' } })),
    right('g : queryGen', await call('db.gen.queryGen', { ...notes, find: { author_id: any(20) }, limit: 10 })),
    right('g : countGen', await call('db.gen.countGen', { ...notes, find: { author_id: any(20) } })),
    right('g : getByIdGen', await call('db.gen.getByIdGen', { ...byId, id: any(500) })),
]);
await work('g : writes', async (worker, round) => {
    const saved = await call('db.gen.saveSingleOrMultipleGen', { ...notes, saveData: { text: `by g ${worker} ${round}`, author_id: any(20) } });
    if (!right('g : saveSingleOrMultipleGen', saved)) return false;
    const row = [saved.value].flat()[0];
    const changed = await call('db.gen.updateByIdGen', { ...byId, id: row.id, updateData: { text: `changed by g ${worker} ${round}` } });
    const removed = await call('db.gen.removeByIdGen', { ...byId, id: row.id });
    return [true, right('g : updateByIdGen', changed), right('g : removeByIdGen', removed)];
});
await work('g : rows handed over', async () => right('g : getAllByStreamGen', await call('db.gen.getAllByStreamGen', { ...notes, queryParams: { limit: 200 } })), 4);
await work('g : cache and system', async (worker, round) => [
    right('g : cache.setKey', await call('cache.setKey', `pgo:${worker}`, JSON.stringify({ round, at: Date.now() }), 60)),
    right('g : cache.getKey', await call('cache.getKey', `pgo:${worker}`)),
    right('g : system.hash', await call('system.hash', `the text ${round}`)),
]);

console.log(`trained in ${((Date.now() - STARTED) / 1000).toFixed(1)} s`);
// The engine stops, then the process ends : the library writes what it counted as the process ends.
engine.close();
process.exit(0);
