// What the server of a release is trained on when it is built with a profile of its runs (PGO, scripts/release/pgo.sh) :
// requests of every kind an installation answers all day, a few seconds each. How often a function ran is what the
// compiler lays the program out by, so what matters is that the common paths ran, and ran about as often as they do : the
// reads first, then the writes and the custom APIs. What never runs here is compiled for its size. pgo.sh runs it on a
// server which keeps API Maker's own data in SQLite, as every installation does.
//
// It reads $AMRS_RUN_DIR/bench.json (tools/bench/setup.mjs). Every answer of a request which is meant to be good is
// counted : it stops with a failure when a kind of request fails, because a profile of errors is no profile.
//
//   node tools/bench/pgo_train.mjs http://127.0.0.1:48246
//   options (environment) : PGO_SECONDS=4 PGO_CONNECTIONS=32
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const require = createRequire(path.join(root, 'tools/package.json'));
const autocannon = require('autocannon');

const url = process.argv[2];
if (!url) throw new Error('name the server : node tools/bench/pgo_train.mjs http://127.0.0.1:48246');
const runDir = process.env.AMRS_RUN_DIR || path.join(process.env.TMPDIR || os.tmpdir(), 'amrs-dev');
const bench = JSON.parse(fs.readFileSync(path.join(runDir, 'bench.json'), 'utf8'));
const SECONDS = Number(process.env.PGO_SECONDS || 4);
const CONNECTIONS = Number(process.env.PGO_CONNECTIONS || 32);
const JSON_BODY = { 'content-type': 'application/json' };

const load = (name, method, route, headers, body, seconds = SECONDS) => new Promise((resolve, reject) => {
    autocannon({ url: url + route, method, headers, body, connections: CONNECTIONS, duration: seconds, timeout: 30 }, (error, result) => {
        if (error) return reject(error);
        const good = result.requests.total - result.non2xx - result.errors - result.timeouts;
        console.log(`${name.padEnd(30)} ${String(good).padStart(8)} good of ${result.requests.total}`);
        if (good === 0) {
            // What one of them was answered : the reason is there.
            return fetch(url + route, { method, headers, body })
                .then(async response => `${response.status} ${(await response.text()).slice(0, 800)}`)
                .catch(error => `no answer : ${error.message}`)
                .then(answered => reject(new Error(`${name} : no request was answered well ; one of them : ${answered}`)));
        }
        return resolve();
    });
});

// Lean code (a custom API which only calls g.sys) runs in the server while its runs are quick : when at least half of its
// first runs took long (crates/am-core/src/lean.rs, SLOW), it goes to its sandbox for minutes, and a server of the
// training has none. A load which starts with 32 requests at once on engines just made is such a start where the server
// runs slower than usual (the amd64 of Docker on a Mac) : the custom APIs answered 500 to nearly every request then. Their
// first runs go one after the other, and the load comes once they are known as quick. (A run the clock says was slow is
// now held to how long its thread ran, lean.rs `pass_took` : a thread which waits for a processor no longer counts. What
// an emulated processor costs does, so this stays.)
const warm = (route, headers) => new Promise((resolve, reject) => {
    autocannon({ url: url + route, method: 'GET', headers, connections: 1, amount: 500, timeout: 30 }, error => (error ? reject(error) : resolve()));
});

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

// The web sockets : clients which connect and subscribe, and events which are told to them.
async function webSockets() {
    const event = 'training-updates';
    const user = bench.admin._id;
    const emitted = `import * as T from 'types';
let systemApi: T.ISystemApiSettingsTypes = { enableCaching: false, acceptOnlyEncryptedData: false, apiAccessType: T.EAPIAccessType.IS_PUBLIC };
module.exports = systemApi;`;
    for (const old of await admin('GET', `/sites/web-socket-events?user=${user}`)) await admin('DELETE', `/sites/web-socket-events/${old._id}`);
    for (const old of await admin('GET', `/sites/system-api-settings?user=${user}&apiId=EMIT_EVENT_WS`)) await admin('DELETE', `/sites/system-api-settings/${old._id}`);
    await admin('POST', '/sites/web-socket-events', { user, apiCategory: 'WEB_SOCKET_EVENT', name: event, active: true, authProviders: [] });
    await admin('POST', '/sites/system-api-settings', { user, apiId: 'EMIT_EVENT_WS', active: true, sysApiSettingCode: emitted });
    const token = bench.scenarios.find(scenario => scenario.id === 'mongodb:tokens').headers['x-am-authorization'];
    const address = `${url.replace(/^http/, 'ws')}/?x-am-authorization=${encodeURIComponent(token)}`;
    let told = 0;
    const client = number => new Promise((resolve, reject) => {
        const socket = new WebSocket(address);
        socket.onerror = () => reject(new Error(`client ${number} : no web socket`));
        socket.onmessage = message => {
            const said = JSON.parse(message.data);
            if (said.type === 'CONNECTED') {
                socket.send(JSON.stringify({ objType: 'REGISTER', onEvents: [{ eventType: 'CUSTOM_WS_EVENTS', apiName: event, getEventData: true, condition: { conditionType: 'RESPONSE', criteria: { group: number % 4 } } }] }));
            } else if (said.type === 'REGISTER') {
                if (!said.response?.validOnEvents?.length) reject(new Error(`client ${number} : ${JSON.stringify(said.response?.invalidOnEvents?.[0]?.errors)}`));
                resolve(socket);
            } else if (said.type === 'NOTIFICATION') {
                told += 1;
            }
        };
    });
    const clients = [];
    for (let round = 0; round < 20; round++) {
        clients.push(...await Promise.all(Array.from({ length: 10 }, (_, index) => client(round * 10 + index))));
    }
    await load('web sockets : emit', 'POST', `/api/system-api/${bench.admin.apiPath}/emit-event-ws`, JSON_BODY, JSON.stringify({ name: event, eventData: { group: 1, text: 'training' } }), SECONDS * 2);
    for (const socket of clients) socket.close();
    console.log(`${'web sockets : told'.padEnd(30)} ${String(told).padStart(8)} messages to ${clients.length} clients`);
    if (told === 0) throw new Error('no client of a web socket was told anything');
}

async function main() {
    // What the benchmark asks : every API of the two databases, public and with tokens, plain and from custom APIs.
    for (const scenario of bench.scenarios) {
        if (scenario.id.includes('custom')) await warm(scenario.path, scenario.headers);
        await load(scenario.id, 'GET', scenario.path, scenario.headers, undefined, scenario.id.includes('tokens') ? SECONDS : SECONDS * 2);
    }
    // The other reads and the writes of the APIs of a table.
    for (const instance of ['mongodb', 'mysql_8']) {
        const table = bench.scenarios.find(scenario => scenario.id === `${instance}:public`).path;
        const key = instance === 'mongodb' ? '_id' : 'customer_id';
        const first = await (await fetch(`${url}${table}?limit=1`)).json();
        const id = first.data[0][key];
        const query = JSON.stringify({ find: { pincode: { $gt: 1 } }, limit: 5, sort: '-customer_id' });
        await load(`${instance} get-by-id`, 'GET', `${table}/get-by-id/${id}`, {});
        await load(`${instance} find, sort, limit`, 'GET', `${table}?find=${encodeURIComponent('{"country":"India"}')}&sort=-customer_id&limit=5&select=first_name,country`, {});
        await load(`${instance} count`, 'POST', `${table}/count`, JSON_BODY, '{"find":{}}');
        await load(`${instance} query`, 'POST', `${table}/query`, JSON_BODY, query);
        await load(`${instance} distinct`, 'GET', `${table}/distinct/country`, {});
        const row = { ...first.data[0], first_name: 'TRAINING' };
        delete row._id;
        const number = { n: 1000000 };
        const saving = (client) => {
            client.setBody(JSON.stringify({ ...row, customer_id: (number.n += 1) }));
        };
        await new Promise((resolve, reject) => {
            const run = autocannon({ url: `${url}${table}/save-single-or-multiple`, method: 'POST', headers: JSON_BODY, body: JSON.stringify({ ...row, customer_id: 999999 }), connections: 8, duration: SECONDS, timeout: 30, setupClient: client => client.on('response', () => saving(client)) }, (error, result) => {
                if (error) return reject(error);
                console.log(`${`${instance} save`.padEnd(30)} ${String(result.requests.total - result.non2xx).padStart(8)} good of ${result.requests.total}`);
                return resolve();
            });
            run.on('error', reject);
        });
        await load(`${instance} update-by-id`, 'PUT', `${table}/update-by-id/${id}`, JSON_BODY, '{"pincode":100051}');
        await load(`${instance} remove what was saved`, 'POST', `${table}/query/delete`, JSON_BODY, '{"find":{"first_name":"TRAINING"}}', 1);
    }
    // What the web sockets did not get is said, and the rest of the profile stays good.
    await webSockets().catch(error => console.log(`web sockets : not trained : ${error.message}`));
}

main().catch(error => {
    console.error(error);
    process.exit(1);
});
