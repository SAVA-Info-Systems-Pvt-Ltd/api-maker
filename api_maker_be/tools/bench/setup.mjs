// Prepares what COMPARISION_BENCHMARKS.md measures, on the databases of the development stack :
//
//   - an admin account of its own (`bench@apimaker.dev`, api path `bench`), with a default secret, the instances
//     `mongodb` and `mysql_8`, a group with every permission and an API user;
//   - the ten rows of tools/bench/benchmark_dataset.json in two tables of the database `am_bench` of
//     both database servers : `customers_public` (its APIs are public) and `customers` (its APIs ask for the token of the API
//     user, `x-am-authorization`, and the token of a user of the table, `x-am-user-authorization`);
//   - a schema of each table, a DB token generator per server (users = the rows of `customers`, first name / last
//     name) and four custom APIs which read the same tables with `g.sys.db.getAll` : public, and with both tokens.
//
// The admin routes are asked of the server at BENCH_ADMIN_URL (the development server of scripts/dev/rust.sh by
// default), with its access token (BENCH_ACCESS_TOKEN). What the admin routes take encrypted is encrypted with the
// `passCommunication` of that server : BENCH_PASS_COMMUNICATION, else `am__passCommunication` of the `.env` of this
// repository. The databases are the test databases : BENCH_MONGODB and BENCH_MYSQL (connection strings).
// The answer (URLs, tokens) is written to $AMRS_RUN_DIR/bench.json for run.mjs. Running it again starts afresh.
//
// The server answers for the connection strings it is given : BENCH_MONGODB_SERVER and BENCH_MYSQL_SERVER name them as
// the server reaches the databases, when that is not as this script does (a server in a container). BENCH_NO_SANDBOX=1 :
// a server which starts no sandbox (no Docker) gets no generator of tokens (its code runs in one) : its APIs with tokens
// ask for the token of the API user alone.
//
// The packages are the ones of tools/package.json (`npm install` in tools/ once).
//
//   node tools/bench/setup.mjs [path/to/benchmark_dataset.json]
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../..');
const require = createRequire(import.meta.url);
const CryptoJS = require('crypto-js');
const { MongoClient, ObjectId } = require('mongodb');
const mysql = require('mysql2/promise');

const ADMIN_URL = process.env.BENCH_ADMIN_URL || `http://127.0.0.1:${process.env.AMRS_RUST_PORT || 48246}`;
const ACCESS_TOKEN = process.env.BENCH_ACCESS_TOKEN || 'abcd_6666666666';
const runDir = process.env.AMRS_RUN_DIR || path.join(process.env.TMPDIR || os.tmpdir(), 'amrs-dev');
const datasetPath = process.argv[2] || path.join(root, 'tools/bench/benchmark_dataset.json');

const ADMIN = { _id: '6be0be0c0000000000000001', name: 'Benchmark', email: 'bench@apimaker.dev', apiPath: 'bench' };
const DATABASE = 'am_bench';
const TABLES = { public: 'customers_public', tokens: 'customers' };
const API_USER = { username: 'benchApiUser', password: '12345' };
const DB_USER = { u: 'JENNIFER', p: 'DAVIS' };
const INSTANCES = ['mongodb', 'mysql_8'];
const NO_SANDBOX = process.env.BENCH_NO_SANDBOX === '1';

// The secret a caller outside the admin panel encrypts what it sends with : the one of the server, never printed.
function passCommunication() {
    if (process.env.BENCH_PASS_COMMUNICATION) return process.env.BENCH_PASS_COMMUNICATION;
    const file = path.join(root, '.env');
    const env = fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '';
    const found = env.match(/^\s*am__passCommunication\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s#]+))/m);
    const secret = found && (found[1] || found[2] || found[3]);
    if (!secret) throw new Error('no passCommunication : set BENCH_PASS_COMMUNICATION, or am__passCommunication in the .env of this repository');
    return secret;
}
const communication = passCommunication();
const forTheWay = text => CryptoJS.AES.encrypt(text, communication).toString();

// The connection strings of the test databases.
const FROM_ENV = { mongodb: 'BENCH_MONGODB', mysql_8: 'BENCH_MYSQL' };
const connectionString = name => {
    if (process.env[FROM_ENV[name]]) return process.env[FROM_ENV[name]];
    throw new Error(`no connection string for ${name} : set ${FROM_ENV[name]}`);
};

async function call(method, route, body) {
    const response = await fetch(ADMIN_URL + '/api' + route, {
        method,
        headers: { authorization: ACCESS_TOKEN, 'content-type': 'application/json' },
        body: body === undefined ? undefined : JSON.stringify(body),
    });
    const text = await response.text();
    let answer;
    try {
        answer = JSON.parse(text);
    } catch {
        answer = { success: false, text };
    }
    if (!response.ok || answer.success === false) throw new Error(`${method} ${route} : ${response.status} ${text.slice(0, 600)}`);
    return answer.data;
}

async function loadRows() {
    return JSON.parse(fs.readFileSync(datasetPath, 'utf8'));
}

async function fillMongoDb(rows) {
    const client = await MongoClient.connect(connectionString('mongodb'));
    try {
        const database = client.db(DATABASE);
        for (const table of Object.values(TABLES)) {
            await database.collection(table).drop().catch(() => undefined);
            await database.collection(table).insertMany(rows.map(row => ({
                ...row,
                _id: new ObjectId(row._id),
                last_update: new Date(row.last_update),
                dob: new Date(row.dob),
            })));
        }
    } finally {
        await client.close();
    }
}

async function fillMySql(rows) {
    // MySQL 8 hands out the key its passwords are encrypted with, and mysql2 takes it over a plain connection
    // only when told to : this server is a container of this machine, made for the measures
    const connection = await mysql.createConnection({ uri: connectionString('mysql_8'), allowPublicKeyRetrieval: true });
    try {
        await connection.query(`CREATE DATABASE IF NOT EXISTS ${DATABASE}`);
        for (const table of Object.values(TABLES)) {
            await connection.query(`DROP TABLE IF EXISTS ${DATABASE}.${table}`);
            await connection.query(`CREATE TABLE ${DATABASE}.${table} (
                customer_id INT NOT NULL PRIMARY KEY,
                first_name VARCHAR(45) NOT NULL,
                last_name VARCHAR(45) NOT NULL,
                phone BIGINT NULL,
                last_update DATETIME(3) NULL,
                pincode INT NULL,
                shipping_id INT NULL,
                dob DATETIME NULL,
                country VARCHAR(50) NULL
            )`);
            for (const row of rows) {
                await connection.query(`INSERT INTO ${DATABASE}.${table} (customer_id, first_name, last_name, phone, last_update, pincode, shipping_id, dob, country) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`, [
                    row.customer_id, row.first_name, row.last_name, row.phone, new Date(row.last_update), row.pincode, row.shipping_id ?? null, new Date(row.dob), row.country,
                ]);
            }
        }
    } finally {
        await connection.end();
    }
}

const settingsCode = (access, providers) => `import * as T from 'types';
let settings: T.IInstanceApiSettingsTypes = {
    enableCaching: false,
    apiAccessType: T.EAPIAccessType.${access},${providers ? `\n    authProviders: ${JSON.stringify(providers)},` : ''}
};
module.exports = settings;`;

const customApi = (instance, kind, providers) => {
    const name = `bench_${instance}_${kind}`;
    const table = TABLES[kind];
    return {
        user: ADMIN._id,
        apiDocs: '',
        functionBasicInfo: `import * as T from 'types';
let customApi: T.ICustomApiSettingsTypes = {
    name: '${name}',
    label: '${name}',
    path: '/${name}',
    enableCaching: false,
    requestMethod: T.ERequestMethod.GET,
    apiAccessType: T.EAPIAccessType.${kind === 'public' ? 'IS_PUBLIC' : 'TOKEN_ACCESS'},${providers ? `\n    authProviders: ${JSON.stringify(providers)},` : ''}
};
module.exports = customApi;`,
        functionCode: `import * as T from 'types';
async function main(g: T.IAMGlobal) {
    return await g.sys.db.getAll({ instance: '${instance}', database: '${DATABASE}', collection: '${table}' });
}
module.exports = main;`,
    };
};

async function main() {
    const rows = await loadRows();
    if (!Array.isArray(rows) || rows.length === 0) throw new Error('the benchmark dataset holds no rows');

    // A fresh admin account : the one of an earlier run goes, with everything it owns.
    for (const old of await call('GET', `/sites/users?email=${encodeURIComponent(ADMIN.email)}`)) await call('DELETE', `/sites/users/${old._id}`);
    for (const old of await call('GET', `/sites/users?apiPath=${ADMIN.apiPath}`)) await call('DELETE', `/sites/users/${old._id}`);
    await call('POST', '/sites/users', { ...ADMIN, password: forTheWay('bench-password'), userType: 'ADMIN', active: true, skipDefaultCreation: true });

    const keysCode = `import * as T from 'types';
let Secret: T.ISecretType = {
    common: {
        encryptionAlgorithm: 'AES',
        secret: 'password',
        encryptionAlgorithmFETransfer: 'AES',
        secretFETransfer: 'password_fe_transfer',
        feTransferDataValidityInSeconds: 15,
        nonce: 'my-nonce',
        hashingAlgorithm: 'SHA256',
        apiUserPasswords: { default: '${API_USER.password}' },
    },
    connectionString: {
        mongodb: ${JSON.stringify(process.env.BENCH_MONGODB_SERVER || connectionString('mongodb'))},
        mysql_8: ${JSON.stringify(process.env.BENCH_MYSQL_SERVER || connectionString('mysql_8'))},
    },
};
module.exports = Secret;`;
    await call('POST', '/sites/secrets', { user: ADMIN._id, name: 'Benchmark', isDefault: true, keysCode: forTheWay(keysCode) });

    const instances = [
        { name: 'mongodb', label: 'mongodb', active: true, type: 'MONGO_DB', formType: 'CONNECTION_STRING', connectionString: 'connectionString.mongodb', maxPoolConnections: 10 },
        { name: 'mysql_8', label: 'mysql_8', active: true, type: 'MYSQL_DB', formType: 'CONNECTION_STRING', connectionString: 'connectionString.mysql_8', maxPoolConnections: 10 },
    ].map(instance => ({ ...instance, user: ADMIN._id }));
    const made = await call('POST', '/sites/instances', instances);
    const instanceIds = Object.fromEntries(made.map(instance => [instance.name, instance._id]));

    await call('POST', '/sites/groups', {
        user: ADMIN._id,
        name: 'Benchmark',
        active: true,
        apisRegex: { allInstances: true, allDatabases: true, allCollections: true, allInstanceApis: true, allFields: true, allCustomApis: true, allSystemApis: true, allEvents: true, allSchedulers: true, allWebSocketEvents: true },
    });
    await call('POST', '/sites/api-users', {
        user: ADMIN._id,
        name: 'Benchmark',
        username: API_USER.username,
        groupNames: ['Benchmark'],
        enablePasswordPath: true,
        apiUserPasswordPath: 'common.apiUserPasswords.default',
    });

    await fillMongoDb(rows);
    await fillMySql(rows);

    for (const instance of INSTANCES) {
        for (const table of Object.values(TABLES)) {
            const meta = await call('GET', `/sites/instances/${ADMIN.apiPath}/${instance}/${DATABASE}/${table}/get-schema`);
            await call('POST', '/sites/schemas?__runningFromTestCase=true', {
                user: ADMIN._id,
                instance: instanceIds[instance],
                instanceName: instance,
                databaseName: DATABASE,
                collectionName: table,
                propertiesCode: meta.fieldsString,
                overrides: [],
                validations: [],
            });
        }
        const generator = `bench_token_${instance}`;
        if (!NO_SANDBOX) await call('POST', '/sites/token-generators', {
            user: ADMIN._id,
            name: generator,
            generatorType: 'DB_TOKEN_GENERATOR',
            dbTokenGeneratorJS: '',
            dbTokenGeneratorCode: `import * as T from 'types';
let dbTokenGenerator: T.IAuthTokenAMDB = {
    name: '${generator}',
    instance: '${instance}',
    database: '${DATABASE}',
    ${instance === 'mongodb' ? 'collection' : 'table'}: '${TABLES.tokens}',
    usernameColumn: 'first_name',
    passwordColumn: 'last_name',
    expiresInSeconds: 2592000,
    runOnNativeProcess: false,
};
module.exports = dbTokenGenerator;`,
        });
        for (const [kind, table] of Object.entries(TABLES)) {
            const providers = kind === 'tokens' && !NO_SANDBOX ? [generator] : undefined;
            await call('POST', '/sites/instance-api-settings', {
                user: ADMIN._id,
                instanceName: instance,
                databaseName: DATABASE,
                collectionName: table,
                apiId: '__COLLECTION_SETTINGS__',
                instanceApiSettingCode: settingsCode(kind === 'public' ? 'IS_PUBLIC' : 'TOKEN_ACCESS', providers),
            });
            await call('POST', '/sites/functions', customApi(instance, kind, providers));
        }
    }

    // The tokens : the one of the API user, and the one of a user of each `customers` table.
    const apiUserToken = (await call('POST', `/system-api/${ADMIN.apiPath}/token`, { u: API_USER.username, p: API_USER.password })).token;
    const userTokens = {};
    for (const instance of NO_SANDBOX ? [] : INSTANCES) {
        const answer = await call('POST', `/system-api/${ADMIN.apiPath}/token`, [{ name: `bench_token_${instance}`, ...DB_USER }]);
        userTokens[instance] = answer[0].token;
    }

    const scenarios = [];
    for (const instance of INSTANCES) {
        const tokens = { 'x-am-authorization': apiUserToken, ...(NO_SANDBOX ? {} : { 'x-am-user-authorization': userTokens[instance] }) };
        scenarios.push(
            { id: `${instance}:public`, label: 'Get all : public API', instance, path: `/api/schema/${ADMIN.apiPath}/${instance}/${DATABASE}/${TABLES.public}`, headers: {} },
            { id: `${instance}:tokens`, label: 'Get all : API with both tokens', instance, path: `/api/schema/${ADMIN.apiPath}/${instance}/${DATABASE}/${TABLES.tokens}`, headers: tokens },
            { id: `${instance}:custom-public`, label: 'Get all inside a public custom API', instance, path: `/api/custom-api/${ADMIN.apiPath}/bench_${instance}_public`, headers: {} },
            { id: `${instance}:custom-tokens`, label: 'Get all inside a custom API with both tokens', instance, path: `/api/custom-api/${ADMIN.apiPath}/bench_${instance}_tokens`, headers: tokens },
        );
    }
    const out = path.join(runDir, 'bench.json');
    fs.writeFileSync(out, JSON.stringify({ admin: ADMIN, rows: rows.length, scenarios }, null, 2));
    console.log(`bench setup done : ${out}`);
}

main().catch(error => {
    console.error(error);
    process.exit(1);
});
