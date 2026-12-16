// What the agent libraries of a release are trained on when they are built with a profile of their runs (PGO,
// scripts/release/pgo.sh) : custom APIs which run in the runners of the machine of the server (`runOnNativeProcess`),
// whose agents answer what the code asks of `g.sys` themselves. The reads and the writes of the APIs of a table on both
// databases, the cache, and answers made by the code alone, in TypeScript on Node.js, a few seconds each. The
// agent of a sandbox runs the same code : a runner of the machine needs no Docker, on every platform. How often a
// function ran is what the compiler lays the libraries out by, so what matters is that the common paths ran, and ran
// about as often as they do.
//
// It reads $AMRS_RUN_DIR/bench.json (tools/bench/setup.mjs) and makes its custom APIs in that account (setup.mjs, run
// again, removes them with it). Every answer of a request which is meant to be good is counted : it stops with a failure
// when a kind of request never answers well, because a profile of errors is no profile.
//
//   node tools/bench/pgo_train_agents.mjs http://127.0.0.1:48289
//   options (environment) : PGO_SECONDS=4 PGO_CONNECTIONS=32
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const require = createRequire(path.join(root, 'tools/package.json'));
const autocannon = require('autocannon');

const url = process.argv[2];
if (!url) throw new Error('name the server : node tools/bench/pgo_train_agents.mjs http://127.0.0.1:48246');
const runDir = process.env.AMRS_RUN_DIR || path.join(process.env.TMPDIR || os.tmpdir(), 'amrs-dev');
const bench = JSON.parse(fs.readFileSync(path.join(runDir, 'bench.json'), 'utf8'));
const SECONDS = Number(process.env.PGO_SECONDS || 4);
const CONNECTIONS = Number(process.env.PGO_CONNECTIONS || 32);
const DATABASE = 'am_bench';
const TABLE = 'customers_public';
const INSTANCES = { mongodb: '_id', mysql_8: 'customer_id' };
const JSON_BODY = { 'content-type': 'application/json' };

async function admin(method, route, body) {
    const response = await fetch(`${url}/api${route}`, {
        method,
        headers: { authorization: process.env.BENCH_ACCESS_TOKEN || 'abcd_6666666666', 'content-type': 'application/json' },
        body: body === undefined ? undefined : JSON.stringify(body),
    });
    const answer = await response.json();
    if (!response.ok || answer.success === false) throw new Error(`${method} ${route} : ${response.status} ${JSON.stringify(answer).slice(0, 400)}`);
    return answer.data;
}

const load = (name, method, route, headers, body, connections = CONNECTIONS) => new Promise((resolve, reject) => {
    autocannon({ url: url + route, method, headers, body, connections, duration: SECONDS, timeout: 30 }, (error, result) => {
        if (error) return reject(error);
        const good = result.requests.total - result.non2xx - result.errors - result.timeouts;
        console.log(`${name.padEnd(34)} ${String(good).padStart(8)} good of ${result.requests.total}`);
        if (good === 0) return reject(new Error(`${name} : no request was answered well`));
        return resolve();
    });
});

// The Basic Info of a custom API.
const basicInfo = (name, method) => `import * as T from 'types';
let customApi: T.ICustomApiSettingsTypes = {
    name: '${name}',
    label: '${name}',
    path: '/${name}',
    enableCaching: false,
    requestMethod: T.ERequestMethod.${method},
    apiAccessType: T.EAPIAccessType.IS_PUBLIC,
    runOnNativeProcess: true,
};
module.exports = customApi;`;

// The body of the code of each kind of API, for a table of an instance whose primary key is `key` and whose first row
// is `row`.
const typescript = body => `import * as T from 'types';
async function main(g: T.IAMGlobal) {
${body}
}
module.exports = main;`;

function kindsOf(instance, key, row) {
    const table = `{ instance: '${instance}', database: '${DATABASE}', collection: '${TABLE}' }`;
    const id = row[key];
    const saved = JSON.stringify({ ...row, _id: undefined, first_name: 'TRAINING' });
    return [
        {
            kind: 'all',
            node: `    return await g.sys.db.getAll(${table});`,
        },
        {
            kind: 'find',
            node: `    return await g.sys.db.query({ ...${table}, find: { pincode: { $gt: 1 } }, sort: { customer_id: -1 }, limit: 5, select: 'first_name,country,customer_id' });`,
        },
        {
            kind: 'one',
            node: `    return await g.sys.db.getById({ ...${table}, id: ${JSON.stringify(id)} });`,
        },
        {
            kind: 'count',
            node: `    return await g.sys.db.count({ ...${table}, find: { country: 'India' } });`,
        },
        {
            // A row saved, changed and removed : the table stays as it was.
            kind: 'write',
            connections: 8,
            node: `    const saved: any = await g.sys.db.saveSingleOrMultiple({ ...${table}, saveData: { ...${saved}, customer_id: 2000000 + Math.floor(Math.random() * 2000000000) } });
    await g.sys.db.updateById({ ...${table}, id: saved.${key}, updateData: { pincode: 100051 } });
    return await g.sys.db.removeById({ ...${table}, id: saved.${key} });`,
        },
    ];
}

// What runs without a database : the cache of the account, and an answer the code makes itself from what it was sent.
const ofTheRunner = [
    {
        kind: 'cache',
        method: 'GET',
        node: `    await g.sys.cache.setKey('pgo-training', 'a value of the training');
    return await g.sys.cache.getKey('pgo-training');`,
    },
    {
        kind: 'answer',
        method: 'POST',
        body: JSON.stringify({ name: 'training', items: Array.from({ length: 20 }, (_, index) => ({ index, text: `item ${index}`, done: index % 2 === 0 })) }),
        node: `    const items: any[] = (g.req.body && g.req.body.items) || [];
    return { name: g.req.body && g.req.body.name, done: items.filter(item => item.done).length, items };`,
    },
];

async function main() {
    const apis = [];
    for (const [instance, key] of Object.entries(INSTANCES)) {
        const first = await (await fetch(`${url}/api/schema/${bench.admin.apiPath}/${instance}/${DATABASE}/${TABLE}?limit=1`)).json();
        const row = first.data[0];
        for (const kind of kindsOf(instance, key, row)) apis.push({ ...kind, instance, method: 'GET' });
    }
    apis.push(...ofTheRunner);
    // The custom APIs, every one of them saved before the first runs : saving compiles the code of TypeScript.
    const made = [];
    for (const api of apis) {
        const name = `pgo_node_${api.instance ? `${api.instance}_` : ''}${api.kind}`;
        await admin('POST', '/sites/functions', {
            user: bench.admin._id,
            apiDocs: '',
            functionBasicInfo: basicInfo(name, api.method),
            functionCode: typescript(api.node),
        });
        made.push({ ...api, name });
    }
    // The first request of each : its runner starts, and what it answers says that the code ran.
    for (const api of made) {
        const response = await fetch(`${url}/api/custom-api/${bench.admin.apiPath}/${api.name}`, {
            method: api.method,
            headers: api.body ? JSON_BODY : {},
            body: api.body,
        });
        const text = await response.text();
        if (!response.ok) throw new Error(`${api.name} : ${response.status} ${text.slice(0, 400)}`);
    }
    for (const api of made) {
        await load(api.name, api.method, `/api/custom-api/${bench.admin.apiPath}/${api.name}`, api.body ? JSON_BODY : {}, api.body, api.connections);
    }
}

main().catch(error => {
    console.error(error);
    process.exit(1);
});
