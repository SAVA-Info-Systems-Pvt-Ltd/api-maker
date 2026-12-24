import * as fs from 'fs';
import * as os from 'os';
import * as path from 'path';
import * as crypto from 'crypto';
import { hashContent, hashUnit, IUnitRef } from './local_client_utils/sync-merge';
import { exportedOf, open as openSealed, seal as sealWith } from './local_client_utils/channel';
import {
    EGitSyncType,
    ELocalClientSubEventType,
    EVENT_LINE_PREFIX,
    EVENTS_ENV,
    EWSObjectType,
    ILocalClientEvent,
    IRepoFiles,
    ISyncStateFile,
    LocalClient,
    runCommand,
    TWatchEventType,
} from './local-client';

/**
 * The local client (`npm run start` / `npm run test` in the repository of an account), against a fake server : a
 * WebSocket which records what the local client sends & hands it the messages of the server, and a real folder on
 * the disk. Every kind of item the server writes ("src/<category>/<item>") goes through the full sync, the file
 * watcher, the deletions & the messages of the server.
 */

// ---- A WebSocket the tests control ----

class FakeWebSocket {
    static instances: FakeWebSocket[] = [];
    static readonly CONNECTING = 0;
    static readonly OPEN = 1;
    static readonly CLOSING = 2;
    static readonly CLOSED = 3;
    readyState = FakeWebSocket.OPEN;
    sent: any[] = [];
    closed = false;
    binaryType = 'blob';
    /** Inside the encrypted channel : the key of the session, and how many messages each side said (see FakeChannel). */
    channel: { key: Buffer; sent: number; received: number } | null = null;
    onopen: any = null;
    onmessage: any = null;
    onerror: any = null;
    onclose: any = null;

    constructor(public url: string) {
        FakeWebSocket.instances.push(this);
    }

    send(data: string | Buffer) {
        if (this.closed) throw new Error('the socket is closed');
        if (this.channel) {
            if (typeof data === 'string') throw new Error('a message in the clear inside the channel');
            const plain = openSealed(this.channel.key, Buffer.from(`am-sc1 ws c2s ${this.channel.received++}`), data);
            this.sent.push(JSON.parse(plain.toString('utf8')));
            return;
        }
        this.sent.push(JSON.parse(<string>data));
    }

    close() {
        this.closed = true;
        this.readyState = FakeWebSocket.CLOSED;
    }

    /** The server speaks. Awaits the handler of the local client, not the queue of the messages (see "settle"). */
    async receive(message: any) {
        const text = typeof message === 'string' ? message : JSON.stringify(message);
        if (this.channel) {
            const sealed = sealWith(this.channel.key, Buffer.from(`am-sc1 ws s2c ${this.channel.sent++}`), Buffer.from(text));
            await this.onmessage?.({ data: sealed.buffer.slice(sealed.byteOffset, sealed.byteOffset + sealed.byteLength) });
            return;
        }
        await this.onmessage?.({ data: text });
    }

    /** Messages of one kind the local client sent so far. */
    sentOf(eventType: string): any[] {
        return this.sent.filter(message => message.localClientWSReqRes?.eventType === eventType).map(message => message.localClientWSReqRes);
    }
}

// ---- The folder & the client ----

const WS_URL = 'ws://127.0.0.1:38245';
const SYNC_TOKEN = 'aaaaaaaaaa-bbbbbbbbbb-cccccccccc-dddddddddd';
const ADMIN_PATH = 'admin';

const sleep = (ms: number) => new Promise(resolve => setTimeout(resolve, ms));

interface IHarnessOptions {
    /** Written to local-client.config.js (the default config when omitted, none at all when null). */
    config?: any | null;
    /** The events mode of the desktop app. */
    events?: boolean;
    /** The real file watcher (chokidar) instead of a stub. */
    realWatcher?: boolean;
    /** A second local client on the folder of another harness. */
    root?: string;
}

class Harness {
    root: string;
    client: LocalClient;
    logs: string[] = [];
    errors: string[] = [];
    exitCodes: number[] = [];
    private spies: jest.SpyInstance[] = [];
    private startWatchCalls = 0;

    constructor(options: IHarnessOptions = {}) {
        this.root = options.root || fs.mkdtempSync(path.join(os.tmpdir(), 'am-lc-test-'));
        if (options.config !== null && !options.root) this.writeConfig(options.config);

        const previousEventsMode = process.env[EVENTS_ENV];
        if (options.events) process.env[EVENTS_ENV] = 'json';
        else delete process.env[EVENTS_ENV];
        this.client = new LocalClient();
        if (previousEventsMode === undefined) delete process.env[EVENTS_ENV];
        else process.env[EVENTS_ENV] = previousEventsMode;

        this.client.appRoot = this.root;
        // The protocol in the clear : the encrypted channel has tests of its own (see "the encrypted channel").
        this.client.secureChannel = false;
        this.client.reconnectDelayMs = 20;
        this.client.debounceMs = 30;
        this.client.writeSettleMs = 30;
        this.client.writeSettlePollMs = 10;
        this.client.saveStateDelayMs = 10;
        this.client.exitDelayMs = 5;
        if (!options.realWatcher) {
            this.client.startWatch = async () => {
                this.startWatchCalls++;
                if (this.client.fullSyncCounter === 1) this.client.emit({ type: 'watching' }, '✅ Local client started...');
            };
        }

        this.spies.push(
            jest.spyOn(console, 'log').mockImplementation((...args: any[]) => this.logs.push(args.map(arg => typeof arg === 'string' ? arg : JSON.stringify(arg)).join(' '))),
            jest.spyOn(console, 'error').mockImplementation((...args: any[]) => this.errors.push(args.map(arg => arg instanceof Error ? arg.message : (typeof arg === 'string' ? arg : JSON.stringify(arg))).join(' '))),
            jest.spyOn(console, 'warn').mockImplementation(() => undefined),
            jest.spyOn(process, 'exit').mockImplementation(((code: number) => {
                this.exitCodes.push(code);
            }) as any),
        );
    }

    writeConfig(config?: any) {
        const settings = config || {
            webSocketURL: WS_URL,
            syncToken: SYNC_TOKEN,
            adminUserPath: ADMIN_PATH,
        };
        fs.writeFileSync(path.join(this.root, 'local-client.config.js'), `module.exports = () => (${JSON.stringify(settings)});\n`);
    }

    get watchStarts(): number {
        return this.startWatchCalls;
    }

    get ws(): FakeWebSocket {
        return FakeWebSocket.instances[FakeWebSocket.instances.length - 1];
    }

    /** The events printed for the desktop app. */
    get events(): ILocalClientEvent[] {
        return this.logs.filter(line => line.startsWith(EVENT_LINE_PREFIX)).map(line => JSON.parse(line.slice(EVENT_LINE_PREFIX.length)));
    }

    eventsOf<T extends ILocalClientEvent['type']>(type: T): Extract<ILocalClientEvent, { type: T }>[] {
        return <any>this.events.filter(event => event.type === type);
    }

    get plainLogs(): string[] {
        return this.logs.filter(line => !line.startsWith(EVENT_LINE_PREFIX));
    }

    // ---- Files ----

    abs(relPath: string): string {
        return path.join(this.root, ...relPath.split('/'));
    }

    write(relPath: string, content: string | Buffer) {
        const absPath = this.abs(relPath);
        fs.mkdirSync(path.dirname(absPath), { recursive: true });
        fs.writeFileSync(absPath, content);
    }

    read(relPath: string): string {
        return fs.readFileSync(this.abs(relPath), 'utf8');
    }

    exists(relPath: string): boolean {
        return fs.existsSync(this.abs(relPath));
    }

    remove(relPath: string) {
        fs.rmSync(this.abs(relPath), {
            recursive: true,
            force: true,
        });
    }

    /** Every file under "src" & tsconfig.json, by their path from the root. */
    localFiles(): string[] {
        const out: string[] = [];
        const walk = (dir: string, rel: string) => {
            if (!fs.existsSync(dir)) return;
            for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
                const relPath = `${rel}/${entry.name}`;
                if (entry.isDirectory()) walk(path.join(dir, entry.name), relPath);
                else out.push(relPath);
            }
        };
        walk(path.join(this.root, 'src'), 'src');
        if (this.exists('tsconfig.json')) out.push('tsconfig.json');
        return out.sort();
    }

    /** The folders of the backups, oldest first. */
    backups(): string[] {
        const dir = path.join(this.root, '.local-client', 'backups');
        return fs.existsSync(dir) ? fs.readdirSync(dir).sort() : [];
    }

    syncStateFile(): ISyncStateFile | null {
        const statePath = path.join(this.root, '.local-client', 'sync-state.json');
        return fs.existsSync(statePath) ? JSON.parse(fs.readFileSync(statePath, 'utf8')) : null;
    }

    // ---- The protocol ----

    /** `npm run start` : until the local client asked the server for all the data. */
    async connect() {
        await this.client.start();
        await this.handshake();
    }

    /** The server accepts the socket & the registration. */
    async handshake() {
        const ws = this.ws;
        await ws.receive({
            type: EWSObjectType.CONNECTED,
            response: { connected: true },
        });
        await ws.receive({
            type: EWSObjectType.REGISTER,
            response: { validOnEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS' }] },
        });
    }

    /** Waits until every message of the server which was queued is processed, and what it saves later is saved. */
    async settle() {
        await this.client.serverMessages;
        await sleep(this.client.saveStateDelayMs + 5);
    }

    /** The server sends all its data, a full sync happens. Without "syncMeta" the server is an older one. */
    async fullSync(files: IRepoFiles, options: { merge?: boolean; serverTime?: number } = {}) {
        const merge = options.merge !== false;
        await this.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_SEND_ALL_DATA,
                eventData: files,
                ...(merge
                    ? {
                        syncMeta: {
                            serverTime: options.serverTime || Date.now(),
                            mergeVersion: 1,
                        },
                    }
                    : {}),
            },
        });
        await this.settle();
    }

    /** The server writes items the browser saved. */
    async serverPush(files: IRepoFiles, modelName = 'am_custom_apis', method = 'PUT') {
        await this.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE,
                eventData: {
                    modelName,
                    method,
                    data: files,
                },
            },
        });
        await this.settle();
    }

    /** The server answers a change of the local client. */
    async applied(requestId: string, category: string, options: { failedFolders?: string[]; isFailed?: boolean; errors?: any[]; failures?: any[]; warnings?: any[]; written?: IRepoFiles; moved?: any } = {}) {
        await this.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            ...(options.errors ? { errors: options.errors } : {}),
            response: {
                eventType: ELocalClientSubEventType.LC_LOCAL_CHANGES_APPLIED,
                eventData: {
                    requestId,
                    category,
                    failedFolders: options.failedFolders || (options.failures || []).map(failure => failure.folder),
                    isFailed: !!options.isFailed,
                    ...(options.failures ? { failures: options.failures } : {}),
                    ...(options.warnings ? { warnings: options.warnings } : {}),
                    ...(options.written ? { written: options.written } : {}),
                    ...(options.moved ? { moved: options.moved } : {}),
                },
            },
        });
        await this.settle();
    }

    /** An event of the file watcher for a path of the folder. */
    async watch(eventType: TWatchEventType, relPath: string) {
        await this.client.onWatchEvent(eventType, this.abs(relPath));
    }

    /** Waits for the debounced work of the watcher (deletions, full sync requests). */
    async debounced() {
        await sleep(this.client.debounceMs * 2 + 20);
    }

    /** The messages "send folder" sent to the server, the newest last. */
    foldersSent() {
        return this.ws.sentOf(ELocalClientSubEventType.LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM);
    }

    foldersDeleted() {
        return this.ws.sentOf(ELocalClientSubEventType.LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM);
    }

    fullSyncRequests() {
        return this.ws.sentOf(ELocalClientSubEventType.LC_SEND_ALL_DATA);
    }

    processHandler(event: string) {
        return this.client.processHandlers.find(handler => handler.event === event)!.handler;
    }

    async close() {
        this.client.removeProcessHooks();
        try {
            if (this.client.watcher) await this.client.watcher.close();
        } catch (e) {
        }
        clearTimeout(this.client.saveSyncStateTimer);
        for (const spy of this.spies) spy.mockRestore();
        fs.rmSync(this.root, {
            recursive: true,
            force: true,
        });
    }
}

// ---- The data of the server ----

const b64 = (content: string | Buffer) => Buffer.from(content).toString('base64');
const fromB64 = (content: string) => Buffer.from(content, 'base64').toString('utf8');

/** Files of the server, as it sends them : "/repo/<path>" → base64. */
function repoFiles(files: { [relPath: string]: string | Buffer }, updatedAt?: number): IRepoFiles {
    const out: IRepoFiles = {};
    for (const [relPath, content] of Object.entries(files)) {
        out[`/repo/${relPath}`] = {
            encoding: 'base64',
            content: b64(content),
            ...(updatedAt === undefined ? {} : { updatedAt }),
        };
    }
    return out;
}

/** One item of every category the server writes, plus the generated files, laid out the way the git writers do. */
function accountFixture(): { [relPath: string]: string } {
    const yaml = (name: string, extra = '') => `name: ${name}\nactive: true\n${extra}`;
    return {
        // The folder of the admin user is the whole category.
        'src/Admin user/data.yaml': yaml('admin', 'apiPath: admin\nemail: admin@admin.com\n'),
        // A custom API written the new way (one file), one written with versions & hooks.
        'src/Custom APIs/Hello World/Hello World.yaml': yaml('Hello World', 'path: hello-world\n'),
        'src/Custom APIs/Hello World/Hello World.ts': 'export default async (g: any) => ({ hello: "world" });\n',
        'src/Custom APIs/Hello World/pre-hooks/Auth.ts': 'export default async (g: any) => true;\n',
        'src/Custom APIs/Hello World/post-hooks/Log.ts': 'export default async (g: any) => g.logger.log("done");\n',
        'src/Custom APIs/Orders/Orders.yaml': yaml('Orders', 'path: orders\n'),
        'src/Custom APIs/Orders/versions/1.0.0/Orders.ts': 'export default async () => [];\n',
        'src/Custom APIs/Orders/versions/2.0.0/Orders.ts': 'export default async () => [{ id: 1 }];\n',
        'src/Auth Providers/Google/Google.yaml': yaml('Google'),
        'src/Auth Providers/Google/Google.ts': 'export default async () => ({ token: "x" });\n',
        'src/Database migrations/001 add index/001 add index.yaml': yaml('001 add index'),
        'src/Database migrations/001 add index/001 add index.ts': 'export default async (g: any) => g.sys.db.createIndex();\n',
        'src/Process initializers/Warm cache/Warm cache.yaml': yaml('Warm cache'),
        'src/Process initializers/Warm cache/Warm cache.ts': 'export default async () => undefined;\n',
        'src/Events/orders - created/orders - created.yaml': yaml('orders/created'),
        'src/Events/orders - created/listeners/notify.ts': 'export default async () => undefined;\n',
        'src/Instance API hooks/shop_pg - orders/shop_pg - orders.yaml': yaml('shop_pg - orders'),
        'src/Instance API hooks/shop_pg - orders/pre-hooks/validate.ts': 'export default async () => true;\n',
        'src/Instance hooks/shop_pg/shop_pg.yaml': yaml('shop_pg'),
        'src/Instance hooks/shop_pg/shop_pg.ts': 'export default async () => true;\n',
        'src/Database hooks/shop_pg - app_db/shop_pg - app_db.yaml': yaml('shop_pg - app_db'),
        'src/Database hooks/shop_pg - app_db/shop_pg - app_db.ts': 'export default async () => true;\n',
        'src/Collection hooks/shop_pg - app_db - orders/shop_pg - app_db - orders.yaml': yaml('shop_pg - app_db - orders'),
        'src/Collection hooks/shop_pg - app_db - orders/pre-hooks/check.ts': 'export default async () => true;\n',
        'src/Instance API settings/shop_pg - orders/shop_pg - orders.yaml': yaml('shop_pg - orders'),
        'src/Instance API settings/shop_pg - orders/shop_pg - orders.config.ts': 'export default { caching: true };\n',
        'src/Schedulers/Nightly/Nightly.yaml': yaml('Nightly', 'cron: 0 0 * * *\n'),
        'src/Schedulers/Nightly/Nightly.ts': 'export default async () => undefined;\n',
        'src/Schemas/Order/Order.yaml': yaml('Order'),
        'src/Schemas/Order/Order.config.ts': 'export default { fields: { id: "number" } };\n',
        'src/System API hooks/USERS_LOGIN/USERS_LOGIN.yaml': yaml('USERS_LOGIN'),
        'src/System API hooks/USERS_LOGIN/pre-hooks/captcha.ts': 'export default async () => true;\n',
        'src/System API settings/USERS_LOGIN/USERS_LOGIN.yaml': yaml('USERS_LOGIN', 'caching: false\n'),
        'src/Test cases/Orders test/Orders test.yaml': yaml('Orders test'),
        'src/Test cases/Orders test/Orders test.ts': 'export default async (g: any) => g.sys.test.expect(1).toBe(1);\n',
        'src/Utility classes/helpers -- Money/Money.yaml': yaml('Money', 'folderPath: helpers\n'),
        'src/Utility classes/helpers -- Money/Money.ts': 'export class Money { format(v: number) { return v.toFixed(2); } }\n',
        'src/WebSocket events/order-updates/order-updates.yaml': yaml('order-updates'),
        'src/WebSocket events/order-updates/order-updates.ts': 'export default async () => true;\n',
        'src/Groups/Admins/Admins.yaml': yaml('Admins'),
        'src/API testing states/Orders/Orders.yaml': yaml('Orders'),
        'src/API testing states/Orders/Orders.code.ts': 'export default {};\n',
        'src/API testing states/Orders/Orders.response.txt': '{"ok":true}\n',
        'src/API users/Default/Default.yaml': yaml('Default', 'password: x\n'),
        'src/Instances/shop_pg/shop_pg.yaml': yaml('shop_pg', 'type: POSTGRE_SQL_DB\n'),
        'src/Log profiles/Default/Default.yaml': yaml('Default'),
        // An SSR website, in the folder named as its category like every other one here (the server writes "src/ssr",
        // see "the folders of today & the SSR websites").
        'src/SSR Websites/news/website.yaml': yaml('news', 'title: News\n'),
        'src/SSR Websites/news/pages/index.tsx': 'export default () => <h1>News</h1>;\n',
        // Generated by the server, straight under "src" : never sent back.
        'src/am-types/types.ts': 'export interface IUser { name: string; }\n',
        'src/am-types/store-types.ts': 'export interface IStore {}\n',
        'src/db-interfaces.d.ts': 'declare namespace DB { interface Order { id: number; } }\n',
        'src/auto_increments/auto_increments_main.yml': 'shop_pg 👉 orders: 12\n',
        // Root files : tsconfig.json is kept, the others are the tooling of the repository.
        'tsconfig.json': '{ "compilerOptions": { "strict": true } }\n',
        'package.json': '{ "name": "am-migration", "scripts": { "start": "node localClient.js" } }\n',
        'localClient.js': '// the local client\n',
        'local-client-sample.config.js': 'module.exports = () => ({});\n',
        '.gitignore': 'node_modules\n.local-client\n',
        '.editorconfig': 'root = true\n',
        // The guide for AI agents : it comes to the folder with the commits of the branch, never from the local client.
        'AGENTS.md': '<!-- api-maker:begin -->\n# API Maker project\n<!-- api-maker:end -->\n',
    };
}

/** The first file of the item of a category in the fixture, and the folder of the item. */
function itemOf(category: string): { unitPath: string; file: string } {
    const files = Object.keys(accountFixture()).filter(relPath => relPath.startsWith(`src/${category}/`));
    if (!files.length) throw new Error(`No fixture for '${category}'`);
    const segments = files[0].split('/');
    const unitPath = category === EGitSyncType.ADMIN_USER ? segments.slice(0, 2).join('/') : segments.slice(0, 3).join('/');
    return {
        unitPath,
        file: files[0],
    };
}

const mergeableCategories = Object.values(EGitSyncType);
const deletableCategories = mergeableCategories.filter(category => category !== EGitSyncType.ADMIN_USER);

const originalWebSocket = (<any>globalThis).WebSocket;

beforeAll(() => {
    (<any>globalThis).WebSocket = FakeWebSocket;
});

afterAll(() => {
    (<any>globalThis).WebSocket = originalWebSocket;
});

beforeEach(() => {
    FakeWebSocket.instances = [];
});

// ---- Start & connection ----

describe('start', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    test('reads local-client.config.js from its own folder, not from the current directory, and opens the socket with the token & the admin path', async () => {
        h = new Harness();
        const cwd = process.cwd();
        expect(cwd).not.toBe(h.root); // The process runs elsewhere, as it does under jest & when node is started with a path.
        await h.client.start();

        expect(h.client.config).toEqual({
            webSocketURL: WS_URL,
            syncToken: SYNC_TOKEN,
            adminUserPath: ADMIN_PATH,
        });
        expect(h.ws.url).toBe(`${WS_URL}?authTokenInfo=ws-local-client-sync&authorization=${SYNC_TOKEN}&user-path=${ADMIN_PATH}`);
        expect(h.plainLogs.some(line => line.includes(`Current Dir : ${h.root}`))).toBe(true);
        expect(h.exitCodes).toEqual([]);
    });

    test('values with spaces are trimmed & the query string is encoded', async () => {
        h = new Harness({
            config: {
                webSocketURL: ` ${WS_URL} `,
                syncToken: ' a b&c ',
                adminUserPath: ' my admin ',
            },
        });
        await h.client.start();
        expect(h.client.config.syncToken).toBe('a b&c');
        expect(h.ws.url).toBe(`${WS_URL}?authTokenInfo=ws-local-client-sync&authorization=a%20b%26c&user-path=my%20admin`);
    });

    test('without local-client.config.js it says where the file is expected & leaves with code 1', async () => {
        h = new Harness({ config: null });
        await h.client.start();
        await sleep(20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.logs.some(line => line.includes(`Please provide settings in : ${path.join(h.root, 'local-client.config.js')}`))).toBe(true);
        expect(FakeWebSocket.instances).toHaveLength(0);
    });

    test('a config without one of its settings is reported by the name of the setting', async () => {
        h = new Harness({
            config: {
                webSocketURL: WS_URL,
                adminUserPath: ADMIN_PATH,
            },
        });
        await h.client.start();
        await sleep(20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.errors.some(line => line.includes(`please provide 'syncToken'`))).toBe(true);
        expect(FakeWebSocket.instances).toHaveLength(0);
    });

    test('a config which is not a function returning an object is refused', async () => {
        h = new Harness();
        fs.writeFileSync(path.join(h.root, 'local-client.config.js'), `module.exports = 42;\n`);
        await h.client.start();
        await sleep(20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.errors.some(line => line.includes('must export a function'))).toBe(true);
    });

    test('registers for the sync events once connected, then asks for all the data & starts watching', async () => {
        h = new Harness();
        await h.client.start();
        await h.ws.receive({
            type: EWSObjectType.CONNECTED,
            response: { connected: true },
        });
        expect(h.ws.sent).toEqual([{
            objType: EWSObjectType.REGISTER,
            onEvents: [{
                eventType: 'LOCAL_CLIENT_SYNC_EVENTS',
                // Who it is : the admin panel & the other local clients of the account list it.
                localClient: {
                    host: os.hostname(),
                    user: os.userInfo().username,
                    folder: path.basename(h.root),
                    platform: process.platform,
                    mode: 'sync',
                    version: '2',
                },
            }],
        }]);
        expect(h.fullSyncRequests()).toHaveLength(0);

        await h.ws.receive({
            type: EWSObjectType.REGISTER,
            response: { validOnEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS' }] },
        });
        expect(h.fullSyncRequests()).toHaveLength(1);
        expect(h.watchStarts).toBe(1);
        expect(h.plainLogs).toContain('✅ Connected to server via WS');
    });

    test('a refused registration (a wrong sync token) is printed & the process leaves with code 1', async () => {
        h = new Harness();
        await h.client.start();
        await h.ws.receive({
            type: EWSObjectType.CONNECTED,
            response: { connected: true },
        });
        await h.ws.receive({
            type: EWSObjectType.REGISTER,
            response: { invalidOnEvents: [{ errors: [{ message: 'Please provide valid sync token value.' }] }] },
        });
        await sleep(20);
        expect(h.plainLogs).toContain('❌ Please provide valid sync token value.');
        expect(h.exitCodes).toEqual([1]);
    });

    test('a message which is not JSON is reported & ignored', async () => {
        h = new Harness();
        await h.connect();
        await h.ws.receive('not json');
        expect(h.errors.some(line => line.startsWith('Unable to read a message of the server'))).toBe(true);
        expect(h.exitCodes).toEqual([]);
    });

    test('a Node.js older than 22 is refused', async () => {
        h = new Harness();
        const version = Object.getOwnPropertyDescriptor(process, 'version');
        Object.defineProperty(process, 'version', {
            value: 'v20.11.0',
            configurable: true,
        });
        try {
            await h.client.start();
        } finally {
            Object.defineProperty(process, 'version', version!);
        }
        await sleep(20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.errors.some(line => line.includes('Node.js 22+ is required. Current version: v20.11.0'))).toBe(true);
        expect(FakeWebSocket.instances).toHaveLength(0);
    });

    test('connects again after the socket closes or fails, and forgets the changes waiting for an answer', async () => {
        h = new Harness();
        await h.connect();
        const first = h.ws;
        h.client.pendingChanges.set('r1', {
            isDeletion: false,
            unitHashes: new Map(),
            fileHashes: new Map(),
        });

        first.onclose({});
        expect(first.closed).toBe(true);
        expect(h.client.pendingChanges.size).toBe(0);
        expect(h.plainLogs).toContain('Connection closed.');
        await sleep(h.client.reconnectDelayMs + 30);
        expect(FakeWebSocket.instances).toHaveLength(2);
        expect(h.ws).not.toBe(first);
        expect(h.ws.url).toBe(first.url);

        const second = h.ws;
        second.onerror();
        await sleep(h.client.reconnectDelayMs + 30);
        expect(FakeWebSocket.instances).toHaveLength(3);
        expect(second.closed).toBe(true);
    });
});

// ---- The full sync ----

describe('full sync', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    test('the first sync writes every category of the server & tsconfig.json, and leaves the tooling files of the repository alone', async () => {
        h = new Harness();
        await h.connect();
        const fixture = accountFixture();
        await h.fullSync(repoFiles(fixture));

        const kept = Object.keys(fixture).filter(relPath => relPath.startsWith('src/') || relPath === 'tsconfig.json').sort();
        expect(h.localFiles()).toEqual(kept);
        for (const relPath of kept) expect(h.read(relPath)).toBe(fixture[relPath]);
        for (const category of Object.values(EGitSyncType)) expect(h.localFiles().some(relPath => relPath.startsWith(`src/${category}/`))).toBe(true);
        for (const relPath of ['package.json', 'localClient.js', 'local-client-sample.config.js', '.gitignore', '.editorconfig', 'AGENTS.md']) expect(h.exists(relPath)).toBe(false);

        expect(h.client.fullSyncCounter).toBe(1);
        expect(h.client.serverSupportsMerge).toBe(true);
        expect(h.watchStarts).toBe(2); // once at the connection, once after the sync
        expect(h.plainLogs.some(line => line.startsWith('✅ Full Sync'))).toBe(true);
        expect(h.plainLogs).toContain('✅ Local client started...');
        expect(h.plainLogs.some(line => line.includes(`${kept.length} file(s) written, 0 file(s) removed`))).toBe(true);
        expect(h.foldersSent()).toHaveLength(0); // nothing changed locally

        const state = h.syncStateFile()!;
        expect(state.version).toBe(1);
        expect(state.serverKey).toBe(`${WS_URL}|${ADMIN_PATH}`);
        expect(Object.keys(state.base).sort()).toEqual(kept);
        expect(state.base['src/Custom APIs/Hello World/Hello World.ts']).toBe(hashContent(Buffer.from(fixture['src/Custom APIs/Hello World/Hello World.ts'])));
        expect(state.pushed).toEqual({});
    });

    test('line endings are written the way of this system, and a file which only differs by them is not rewritten', async () => {
        h = new Harness();
        await h.connect();
        const crlf = 'line 1\r\nline 2\r\n';
        await h.fullSync(repoFiles({ 'src/Custom APIs/A/A.ts': crlf }));
        const eol = path.sep === '\\' ? '\r\n' : '\n';
        expect(h.read('src/Custom APIs/A/A.ts')).toBe(`line 1${eol}line 2${eol}`);

        const mtime = fs.statSync(h.abs('src/Custom APIs/A/A.ts')).mtimeMs;
        await sleep(15);
        await h.fullSync(repoFiles({ 'src/Custom APIs/A/A.ts': 'line 1\nline 2\n' }));
        expect(fs.statSync(h.abs('src/Custom APIs/A/A.ts')).mtimeMs).toBe(mtime);
    });

    test('a binary file is written byte for byte', async () => {
        h = new Harness();
        await h.connect();
        const bytes = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x0d, 0x0a, 0xff]);
        await h.fullSync(repoFiles({ 'src/SSR Websites/news/public/logo.png': bytes }));
        expect(fs.readFileSync(h.abs('src/SSR Websites/news/public/logo.png'))).toEqual(bytes);
    });

    test('the first sync takes the server version of a file which differs locally and keeps the local one in a backup', async () => {
        h = new Harness();
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'my local version\n');
        h.write('src/Custom APIs/Local only/Local only.ts', 'never on the server\n');
        await h.connect();
        const fixture = accountFixture();
        await h.fullSync(repoFiles(fixture));

        expect(h.read('src/Custom APIs/Hello World/Hello World.ts')).toBe(fixture['src/Custom APIs/Hello World/Hello World.ts']);
        expect(h.exists('src/Custom APIs/Local only')).toBe(false);
        const [backup] = h.backups();
        expect(backup).toBeDefined();
        expect(h.read(`.local-client/backups/${backup}/local/src/Custom APIs/Hello World/Hello World.ts`)).toBe('my local version\n');
        expect(h.read(`.local-client/backups/${backup}/local/src/Custom APIs/Local only/Local only.ts`)).toBe('never on the server\n');
        expect(h.plainLogs.some(line => line.includes('First sync of this folder') && line.includes(`.local-client/backups/${backup}`.split('/').join(path.sep)))).toBe(true);
        expect(h.foldersSent()).toHaveLength(0);
    });

    test('empty folders & the metadata files of the operating system are cleaned up', async () => {
        h = new Harness();
        h.write('src/Custom APIs/Gone/.DS_Store', 'x');
        h.write('src/Schedulers/Old/Thumbs.db', 'x');
        fs.mkdirSync(h.abs('src/Events/empty/listeners'), { recursive: true });
        await h.connect();
        await h.fullSync(repoFiles({ 'src/Custom APIs/A/A.ts': 'a' }));
        expect(h.exists('src/Custom APIs/Gone')).toBe(false);
        expect(h.exists('src/Schedulers')).toBe(false);
        expect(h.exists('src/Events')).toBe(false);
        expect(h.localFiles()).toEqual(['src/Custom APIs/A/A.ts']);
    });

    test('an older server (no syncMeta) overwrites the folder with its data, local changes included', async () => {
        h = new Harness();
        h.write('src/Custom APIs/Mine/Mine.ts', 'only here\n');
        await h.connect();
        const fixture = accountFixture();
        await h.fullSync(repoFiles(fixture), { merge: false });

        expect(h.client.serverSupportsMerge).toBe(false);
        expect(h.exists('src/Custom APIs/Mine')).toBe(false);
        expect(h.read('src/Custom APIs/Orders/versions/2.0.0/Orders.ts')).toBe(fixture['src/Custom APIs/Orders/versions/2.0.0/Orders.ts']);
        expect(h.read('tsconfig.json')).toBe(fixture['tsconfig.json']);
        expect(h.backups()).toEqual([]);
        expect(h.syncStateFile()).toBeNull(); // nothing to merge with, no base
        expect(h.foldersSent()).toHaveLength(0);
    });

    test('an error of the server is printed and nothing is written', async () => {
        h = new Harness();
        await h.connect();
        await h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            errors: [{ message: 'Please generate sync token from user profile.' }],
            response: {
                eventType: ELocalClientSubEventType.LC_SEND_ALL_DATA,
                eventData: repoFiles({ 'src/Custom APIs/A/A.ts': 'a' }),
            },
        });
        await h.settle();
        expect(h.errors.some(line => line.includes('Please generate sync token from user profile.'))).toBe(true);
        expect(h.localFiles()).toEqual([]);
        expect(h.client.fullSyncCounter).toBe(0);
    });

    test('messages of the server are handled one after the other, in their order', async () => {
        h = new Harness();
        await h.connect();
        h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_SEND_ALL_DATA,
                eventData: repoFiles({ 'src/Custom APIs/A/A.ts': 'first' }),
                syncMeta: {
                    serverTime: Date.now(),
                    mergeVersion: 1,
                },
            },
        }).then();
        h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE,
                eventData: {
                    modelName: 'am_custom_apis',
                    method: 'PUT',
                    data: repoFiles({ 'src/Custom APIs/A/A.ts': 'second' }),
                },
            },
        }).then();
        await h.settle();
        expect(h.read('src/Custom APIs/A/A.ts')).toBe('second');
    });
});

// ---- The merge ----

describe('merge', () => {
    let h: Harness;
    let fixture: { [relPath: string]: string };

    beforeEach(async () => {
        h = new Harness();
        fixture = accountFixture();
        await h.connect();
        await h.fullSync(repoFiles(fixture));
    });

    afterEach(async () => {
        await h?.close();
    });

    test('an item changed locally while the local client was not running is sent to the server, with its whole folder', async () => {
        h.write('src/Custom APIs/Orders/versions/2.0.0/Orders.ts', 'export default async () => [{ id: 1 }, { id: 2 }];\n');
        await h.fullSync(repoFiles(fixture));

        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe(EGitSyncType.CUSTOM_APIS);
        expect(sent[0].shouldReplaceAllItemsOfCategory).toBe(false);
        expect(typeof sent[0].requestId).toBe('string');
        expect(Object.keys(sent[0].folderChangedOnLocalSystem).sort()).toEqual([
            '/repo/src/Custom APIs/Orders/Orders.yaml',
            '/repo/src/Custom APIs/Orders/versions/1.0.0/Orders.ts',
            '/repo/src/Custom APIs/Orders/versions/2.0.0/Orders.ts',
        ]);
        expect(fromB64(sent[0].folderChangedOnLocalSystem['/repo/src/Custom APIs/Orders/versions/2.0.0/Orders.ts'].content)).toContain('{ id: 2 }');
        expect(h.plainLogs.some(line => /✓ Send : \[\d\d:\d\d:\d\d] : src\/Custom APIs\/Orders \(changed locally\)/.test(line))).toBe(true);

        // Followed up until the server answers ; the base keeps the old hash of the sent file until the next full sync.
        expect(h.client.pendingChanges.size).toBe(1);
        const pending = h.client.pendingChanges.get(sent[0].requestId)!;
        expect(pending.isDeletion).toBe(false);
        expect([...(<any>pending.unitHashes.keys())]).toEqual(['src/Custom APIs/Orders']);
        expect(h.client.syncState.base!.get('src/Custom APIs/Orders/versions/2.0.0/Orders.ts')).toBe(hashContent(Buffer.from(fixture['src/Custom APIs/Orders/versions/2.0.0/Orders.ts'])));
        expect(h.backups()).toEqual([]);
    });

    test('a file changed only on the server is written, without a backup', async () => {
        const changed = {
            ...fixture,
            'src/Schedulers/Nightly/Nightly.ts': 'export default async () => "changed on the server";\n',
        };
        await h.fullSync(repoFiles(changed));
        expect(h.read('src/Schedulers/Nightly/Nightly.ts')).toBe(changed['src/Schedulers/Nightly/Nightly.ts']);
        expect(h.backups()).toEqual([]);
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.syncStateFile()!.base['src/Schedulers/Nightly/Nightly.ts']).toBe(hashContent(Buffer.from(changed['src/Schedulers/Nightly/Nightly.ts'])));
    });

    test('an item deleted on the server is removed locally, a new one is added', async () => {
        const changed: { [relPath: string]: string } = {
            ...fixture,
            'src/Schedulers/Weekly/Weekly.yaml': 'name: Weekly\n',
        };
        delete changed['src/Custom APIs/Orders/Orders.yaml'];
        delete changed['src/Custom APIs/Orders/versions/1.0.0/Orders.ts'];
        delete changed['src/Custom APIs/Orders/versions/2.0.0/Orders.ts'];
        await h.fullSync(repoFiles(changed));
        expect(h.exists('src/Custom APIs/Orders')).toBe(false);
        expect(h.read('src/Schedulers/Weekly/Weekly.yaml')).toBe('name: Weekly\n');
        expect(h.backups()).toEqual([]);
        expect(h.plainLogs.some(line => line.includes('1 file(s) written, 3 file(s) removed'))).toBe(true);
    });

    test('both sides changed an item & the local change is newer : it is sent, the server version is kept in the backup', async () => {
        const serverChange = {
            ...fixture,
            'src/Utility classes/helpers -- Money/Money.ts': 'server version\n',
        };
        h.write('src/Utility classes/helpers -- Money/Money.ts', 'local version\n');
        await h.fullSync(repoFiles(serverChange, Date.now() - 60_000)); // the server saved it a minute ago, the local file is newer

        expect(h.read('src/Utility classes/helpers -- Money/Money.ts')).toBe('local version\n');
        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe(EGitSyncType.UTILITY_CLASSES);
        expect(fromB64(sent[0].folderChangedOnLocalSystem['/repo/src/Utility classes/helpers -- Money/Money.ts'].content)).toBe('local version\n');
        const [backup] = h.backups();
        expect(h.read(`.local-client/backups/${backup}/server/src/Utility classes/helpers -- Money/Money.ts`)).toBe('server version\n');
        expect(h.plainLogs.some(line => line.includes('previous versions are kept in'))).toBe(true);
    });

    test('both sides changed an item & the server change is newer : the server version is taken, the local one is kept in the backup', async () => {
        const serverChange = {
            ...fixture,
            'src/Utility classes/helpers -- Money/Money.ts': 'server version\n',
        };
        h.write('src/Utility classes/helpers -- Money/Money.ts', 'local version\n');
        const past = (Date.now() - 120_000) / 1000;
        fs.utimesSync(h.abs('src/Utility classes/helpers -- Money/Money.ts'), past, past);
        await h.fullSync(repoFiles(serverChange, Date.now()));

        expect(h.read('src/Utility classes/helpers -- Money/Money.ts')).toBe('server version\n');
        expect(h.foldersSent()).toHaveLength(0);
        const [backup] = h.backups();
        expect(h.read(`.local-client/backups/${backup}/local/src/Utility classes/helpers -- Money/Money.ts`)).toBe('local version\n');
        expect(h.plainLogs.some(line => line.includes('src/Utility classes/helpers -- Money (changed on the server)'))).toBe(true);
        expect(h.plainLogs.some(line => line.includes('it is not known which change is newer'))).toBe(false);
    });

    test('both sides changed an item & the server does not date its change : the server wins with a warning', async () => {
        const serverChange = {
            ...fixture,
            'src/Schemas/Order/Order.config.ts': 'server version\n',
        };
        h.write('src/Schemas/Order/Order.config.ts', 'local version\n');
        await h.fullSync(repoFiles(serverChange)); // no updatedAt

        expect(h.read('src/Schemas/Order/Order.config.ts')).toBe('server version\n');
        expect(h.plainLogs.some(line => line.includes('it is not known which change is newer so the server version is taken : src/Schemas/Order'))).toBe(true);
        const [backup] = h.backups();
        expect(h.read(`.local-client/backups/${backup}/local/src/Schemas/Order/Order.config.ts`)).toBe('local version\n');
    });

    test('the version the server confirmed receiving is taken back as it is, even when the server tidied it', async () => {
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'export default async () => 1\n');
        await h.fullSync(repoFiles(fixture));
        const [sent] = h.foldersSent();
        const pending = h.client.pendingChanges.get(sent.requestId)!;
        await h.applied(sent.requestId, EGitSyncType.CUSTOM_APIS);
        expect(h.client.syncState.pushed.get('src/Custom APIs/Hello World')).toBe(pending.unitHashes.get('src/Custom APIs/Hello World'));

        // The server tidied the code (a semicolon) : no conflict, no backup, the tidied version is written.
        const tidied = {
            ...fixture,
            'src/Custom APIs/Hello World/Hello World.ts': 'export default async () => 1;\n',
        };
        await h.fullSync(repoFiles(tidied, Date.now() - 60_000));
        expect(h.read('src/Custom APIs/Hello World/Hello World.ts')).toBe('export default async () => 1;\n');
        expect(h.foldersSent()).toHaveLength(1);
        expect(h.backups()).toEqual([]);
        expect(h.client.syncState.pushed.size).toBe(0); // a full sync starts over
    });

    test('a change the server could not save is sent again by the next full sync', async () => {
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'broken (\n');
        await h.fullSync(repoFiles(fixture));
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, EGitSyncType.CUSTOM_APIS, {
            failedFolders: ['src/Custom APIs/Hello World'],
            errors: [{ message: 'Unexpected token' }],
        });
        expect(h.plainLogs.some(line => line.includes('✗ Not applied on server : Unexpected token'))).toBe(true);
        expect(h.client.syncState.pushed.size).toBe(0);
        await h.fullSync(repoFiles(fixture));
        expect(h.foldersSent()).toHaveLength(2);
    });

    test('a file lost from an item which did not change otherwise is written back, the item is not sent', async () => {
        h.remove('src/Custom APIs/Orders/versions/1.0.0/Orders.ts');
        await h.fullSync(repoFiles(fixture));
        expect(h.read('src/Custom APIs/Orders/versions/1.0.0/Orders.ts')).toBe(fixture['src/Custom APIs/Orders/versions/1.0.0/Orders.ts']);
        expect(h.foldersSent()).toHaveLength(0);
    });

    test('generated files under src (types, db interfaces) are always taken from the server, even when edited locally', async () => {
        h.write('src/am-types/types.ts', 'edited\n');
        h.write('src/db-interfaces.d.ts', 'edited\n');
        await h.fullSync(repoFiles(fixture));
        expect(h.read('src/am-types/types.ts')).toBe(fixture['src/am-types/types.ts']);
        expect(h.read('src/db-interfaces.d.ts')).toBe(fixture['src/db-interfaces.d.ts']);
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.backups()).toEqual([]); // not in a category : nothing anybody wrote by hand
    });

    test('the sync state belongs to one server & one admin : another one starts with a first sync', async () => {
        const other = new Harness({ root: h.root });
        try {
            // The config file of the folder is cached by the module system : the other admin is given straight to the client.
            other.client.loadConfig = () => ({
                webSocketURL: WS_URL,
                syncToken: SYNC_TOKEN,
                adminUserPath: 'other-admin',
            });
            other.write('src/Custom APIs/Hello World/Hello World.ts', 'local change\n');
            await other.connect();
            expect(other.client.syncState.base).toBeNull();
            await other.fullSync(repoFiles(fixture));
            // A first sync : the server wins, nothing is sent.
            expect(other.foldersSent()).toHaveLength(0);
            expect(other.read('src/Custom APIs/Hello World/Hello World.ts')).toBe(fixture['src/Custom APIs/Hello World/Hello World.ts']);
            expect(other.syncStateFile()!.serverKey).toBe(`${WS_URL}|other-admin`);
        } finally {
            other.client.removeProcessHooks();
            clearTimeout(other.client.saveSyncStateTimer);
        }
    });

    test('a second local client on the same folder goes on from the saved state : a local edit is sent, not overwritten', async () => {
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'edited while stopped\n');
        const again = new Harness({ root: h.root });
        try {
            await again.connect();
            expect(again.client.syncState.base!.size).toBe(h.client.syncState.base!.size);
            await again.fullSync(repoFiles(fixture));
            expect(again.foldersSent()).toHaveLength(1);
            expect(again.read('src/Custom APIs/Hello World/Hello World.ts')).toBe('edited while stopped\n');
        } finally {
            again.client.removeProcessHooks();
            clearTimeout(again.client.saveSyncStateTimer);
        }
    });
});

// ---- Deletions found by the full sync ----

describe('deletions found by the full sync', () => {
    let h: Harness;
    let fixture: { [relPath: string]: string };

    beforeEach(async () => {
        h = new Harness();
        fixture = accountFixture();
        await h.connect();
        await h.fullSync(repoFiles(fixture));
    });

    afterEach(async () => {
        await h?.close();
    });

    test('an item whose folder was deleted locally is deleted on the server, its files are kept in the backup until then', async () => {
        h.remove('src/Custom APIs/Orders');
        await h.fullSync(repoFiles(fixture));

        const deleted = h.foldersDeleted();
        expect(deleted).toHaveLength(1);
        expect(deleted[0].category).toBe(EGitSyncType.CUSTOM_APIS);
        expect(deleted[0].deletedFolders).toEqual(['/repo/src/Custom APIs/Orders']);
        expect(h.exists('src/Custom APIs/Orders')).toBe(false);
        const [backup] = h.backups();
        expect(h.read(`.local-client/backups/${backup}/server/src/Custom APIs/Orders/Orders.yaml`)).toBe(fixture['src/Custom APIs/Orders/Orders.yaml']);
        expect(h.plainLogs.some(line => line.includes('src/Custom APIs/Orders (deleted locally)'))).toBe(true);

        // The base keeps the files until the server confirms.
        expect(h.client.syncState.base!.has('src/Custom APIs/Orders/Orders.yaml')).toBe(true);
        await h.applied(deleted[0].requestId, EGitSyncType.CUSTOM_APIS);
        expect(h.client.syncState.base!.has('src/Custom APIs/Orders/Orders.yaml')).toBe(false);
        expect(h.client.syncState.base!.has('src/Custom APIs/Hello World/Hello World.yaml')).toBe(true);
    });

    test('a deletion the server refused is forgotten : the next sync brings the item back instead of asking again', async () => {
        h.remove('src/Schedulers/Nightly');
        await h.fullSync(repoFiles(fixture));
        const [deleted] = h.foldersDeleted();
        await h.applied(deleted.requestId, EGitSyncType.SCHEDULERS, {
            isFailed: true,
            errors: [{ message: 'used by a log profile' }],
        });
        expect(h.plainLogs.some(line => line.includes('✗ Not applied on server : used by a log profile'))).toBe(true);
        expect([...(<any>h.client.syncState.base!.keys())].some(relPath => relPath.startsWith('src/Schedulers/Nightly/'))).toBe(false);

        // The server sends all its data after a refusal (see deleteItemsOfFoldersDeletedOnLocalSystem) : the item is written back.
        await h.fullSync(repoFiles(fixture));
        expect(h.read('src/Schedulers/Nightly/Nightly.yaml')).toBe(fixture['src/Schedulers/Nightly/Nightly.yaml']);
        expect(h.foldersDeleted()).toHaveLength(1); // not asked again
        expect(h.client.syncState.base!.has('src/Schedulers/Nightly/Nightly.yaml')).toBe(true);
    });

    test('the admin user can not be deleted : its folder is written back', async () => {
        h.remove('src/Admin user');
        await h.fullSync(repoFiles(fixture));
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.read('src/Admin user/data.yaml')).toBe(fixture['src/Admin user/data.yaml']);
        expect(h.plainLogs.some(line => line.includes('Deleted locally but written back from the server : src/Admin user'))).toBe(true);
    });

    test('every item of a category which had several is written back, one of them can go', async () => {
        h.remove('src/Custom APIs/Orders');
        h.remove('src/Custom APIs/Hello World');
        await h.fullSync(repoFiles(fixture));
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.exists('src/Custom APIs/Orders/Orders.yaml')).toBe(true);
        expect(h.exists('src/Custom APIs/Hello World/Hello World.yaml')).toBe(true);
        expect(h.plainLogs.some(line => line.includes('Deleted locally but written back from the server : src/Custom APIs/Hello World, src/Custom APIs/Orders'))).toBe(true);
    });

    test('more items deleted at once than allowed look like an accident : everything is written back', async () => {
        h.client.maxUnitDeletions = 2;
        h.remove('src/Schedulers/Nightly');
        h.remove('src/Schemas/Order');
        h.remove('src/Groups/Admins');
        await h.fullSync(repoFiles(fixture));
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.exists('src/Schedulers/Nightly/Nightly.yaml')).toBe(true);
        expect(h.exists('src/Schemas/Order/Order.yaml')).toBe(true);
        expect(h.exists('src/Groups/Admins/Admins.yaml')).toBe(true);
        expect(h.plainLogs.some(line => line.includes('more than 2 items at once'))).toBe(true);
    });

    test('an emptied src folder (a wrong checkout) is written back whole, nothing is deleted on the server', async () => {
        h.remove('src');
        await h.fullSync(repoFiles(fixture));
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.localFiles()).toEqual(Object.keys(fixture).filter(relPath => relPath.startsWith('src/') || relPath === 'tsconfig.json').sort());
    });

    test('an item changed on the server after it was deleted locally is written back, the newer change wins', async () => {
        h.remove('src/Schedulers/Nightly');
        const changed = {
            ...fixture,
            'src/Schedulers/Nightly/Nightly.ts': 'changed after the deletion\n',
        };
        await h.fullSync(repoFiles(changed, Date.now()));
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.read('src/Schedulers/Nightly/Nightly.ts')).toBe('changed after the deletion\n');
    });
});

// ---- The file watcher ----

describe('file watcher', () => {
    let h: Harness;
    let fixture: { [relPath: string]: string };

    beforeEach(async () => {
        h = new Harness();
        fixture = accountFixture();
        await h.connect();
        await h.fullSync(repoFiles(fixture));
    });

    afterEach(async () => {
        await h?.close();
    });

    test.each(mergeableCategories)('a change in "%s" sends the folder of the item, followed up until the server answers', async (category) => {
        const { unitPath, file } = itemOf(category);
        h.write(file, 'changed in the editor\n');
        await h.watch('change', file);

        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe(category);
        expect(sent[0].shouldReplaceAllItemsOfCategory).toBe(false);
        const keys = Object.keys(sent[0].folderChangedOnLocalSystem);
        expect(keys.every(key => key.startsWith(`/repo/${unitPath}/`))).toBe(true);
        expect(keys).toContain(`/repo/${file}`);
        expect(fromB64(sent[0].folderChangedOnLocalSystem[`/repo/${file}`].content)).toBe('changed in the editor\n');
        expect(keys.length).toBe(Object.keys(fixture).filter(relPath => relPath.startsWith(`${unitPath}/`)).length);
        expect(h.plainLogs.some(line => line.includes(`[change] : ${file.split('/').join(path.sep)}`))).toBe(true);

        const pending = h.client.pendingChanges.get(sent[0].requestId)!;
        expect([...(<any>pending.unitHashes.keys())]).toEqual([unitPath]);
        await h.applied(sent[0].requestId, category);
        expect(h.client.pendingChanges.size).toBe(0);
        expect(h.client.syncState.pushed.get(unitPath)).toBe(pending.unitHashes.get(unitPath));
    });

    test('a new item is sent when its first file lands, an empty folder is not', async () => {
        fs.mkdirSync(h.abs('src/Custom APIs/Brand new'));
        await h.watch('addDir', 'src/Custom APIs/Brand new');
        expect(h.foldersSent()).toHaveLength(0);

        h.write('src/Custom APIs/Brand new/Brand new.ts', 'export default async () => 1;\n');
        await h.watch('add', 'src/Custom APIs/Brand new/Brand new.ts');
        const [sent] = h.foldersSent();
        expect(sent.category).toBe(EGitSyncType.CUSTOM_APIS);
        expect(Object.keys(sent.folderChangedOnLocalSystem)).toEqual(['/repo/src/Custom APIs/Brand new/Brand new.ts']);
    });

    test.each([
        ['.DS_Store of an item', 'src/Custom APIs/Orders/.DS_Store'],
        ['a swap file of vim', 'src/Custom APIs/Orders/.Orders.yaml.swp'],
        ['a backup file', 'src/Custom APIs/Orders/Orders.yaml~'],
        ['a temporary file of a JetBrains IDE', 'src/Custom APIs/Orders/Orders.yaml___jb_tmp___'],
        ['a hidden folder', 'src/Custom APIs/.git/config'],
        ['the sync state', '.local-client/sync-state.json'],
        ['a file outside of src', 'tsconfig.json'],
        ['a folder which is not a category', 'src/Not a category/x/x.ts'],
        ['a file straight in src', 'src/loose.ts'],
    ])('%s is never sent', async (_what, relPath) => {
        h.write(relPath, 'x');
        await h.watch('add', relPath);
        await h.watch('change', relPath);
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(1); // only the one of the connection
    });

    test('the swap files of editors inside an item are left out of what is sent', async () => {
        h.write('src/Custom APIs/Orders/.Orders.yaml.swp', 'x');
        h.write('src/Custom APIs/Orders/Orders.yaml~', 'x');
        h.write('src/Custom APIs/Orders/Orders.yaml', 'name: Orders\npath: orders-2\n');
        await h.watch('change', 'src/Custom APIs/Orders/Orders.yaml');
        const [sent] = h.foldersSent();
        expect(Object.keys(sent.folderChangedOnLocalSystem).sort()).toEqual([
            '/repo/src/Custom APIs/Orders/Orders.yaml',
            '/repo/src/Custom APIs/Orders/versions/1.0.0/Orders.ts',
            '/repo/src/Custom APIs/Orders/versions/2.0.0/Orders.ts',
        ]);
    });

    test('the files the server wrote are not sent back, a change typed in right after them is', async () => {
        await h.serverPush(repoFiles({ 'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: from-the-browser\n' }));
        await h.watch('change', 'src/Custom APIs/Orders/Orders.yaml');
        expect(h.foldersSent()).toHaveLength(0);
        // Typed in at once : no time is waited before the disk is listened to again.
        h.write('src/Custom APIs/Orders/Orders.yaml', 'name: Orders\npath: typed-at-once\n');
        await h.watch('change', 'src/Custom APIs/Orders/Orders.yaml');
        expect(h.foldersSent()).toHaveLength(1);
        expect(fromB64(h.foldersSent()[0].folderChangedOnLocalSystem['/repo/src/Custom APIs/Orders/Orders.yaml'].content)).toBe('name: Orders\npath: typed-at-once\n');
        // Back to what the server wrote : a change too.
        h.write('src/Custom APIs/Orders/Orders.yaml', 'name: Orders\npath: from-the-browser\n');
        await h.watch('change', 'src/Custom APIs/Orders/Orders.yaml');
        expect(h.foldersSent()).toHaveLength(2);
    });

    test('an item the server made, and the files and folders it took away, are not sent back', async () => {
        await h.serverPush(repoFiles({ 'src/Schedulers/Weekly/Weekly.yaml': 'name: Weekly\n', 'src/Schedulers/Weekly/Weekly.ts': 'export default 1;\n' }), 'am_schedulers', 'POST');
        await h.watch('addDir', 'src/Schedulers/Weekly');
        await h.watch('add', 'src/Schedulers/Weekly/Weekly.yaml');
        await h.watch('add', 'src/Schedulers/Weekly/Weekly.ts');
        expect(h.foldersSent()).toHaveLength(0);
        // The whole folder of an item, as the server sends it : a file it has no more is taken away, so is a folder
        // left empty. Neither deletes anything on the server.
        const orders = Object.fromEntries(Object.entries(fixture).filter(([relPath]) => relPath.startsWith('src/Custom APIs/Orders/') && !relPath.includes('/versions/1.0.0/')));
        await h.client.processReceivedEvent({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE,
                eventData: { modelName: 'am_custom_apis', method: 'PUT', data: repoFiles(orders), exact: true },
            },
        } as any);
        expect(h.exists('src/Custom APIs/Orders/versions/1.0.0')).toBe(false);
        await h.watch('unlink', 'src/Custom APIs/Orders/versions/1.0.0/Orders.ts');
        await h.watch('unlinkDir', 'src/Custom APIs/Orders/versions/1.0.0');
        await h.debounced();
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(1); // only the one of the connection
        // The person takes a file away themselves : that is sent.
        h.remove('src/Schedulers/Weekly/Weekly.ts');
        await h.watch('unlink', 'src/Schedulers/Weekly/Weekly.ts');
        await h.debounced();
        expect(h.fullSyncRequests()).toHaveLength(2);
    });

    test('a change of the server reads the folders of its items, not the whole folder', async () => {
        const read = jest.spyOn(h.client, 'readLocalSyncFiles');
        await h.client.processReceivedEvent({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE,
                eventData: { modelName: 'am_custom_apis', method: 'PUT', data: repoFiles({ 'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: v9\n' }), exact: true },
            },
        } as any);
        expect(read).toHaveBeenCalledTimes(1);
        expect(read.mock.calls[0][0]).toEqual(['src/Custom APIs/Orders']);
        expect(h.read('src/Custom APIs/Orders/Orders.yaml')).toBe('name: Orders\npath: v9\n');
    });

    test('a file removed from an item which still exists asks the server for all its data, once the removals stop', async () => {
        h.remove('src/Custom APIs/Orders/versions/1.0.0/Orders.ts');
        await h.watch('unlink', 'src/Custom APIs/Orders/versions/1.0.0/Orders.ts');
        await h.watch('unlinkDir', 'src/Custom APIs/Orders/versions/1.0.0');
        expect(h.fullSyncRequests()).toHaveLength(1);
        await h.debounced();
        expect(h.fullSyncRequests()).toHaveLength(2);
        expect(h.foldersDeleted()).toHaveLength(0);
    });

    test.each(deletableCategories)('deleting the folder of an item of "%s" deletes it on the server', async (category) => {
        const { unitPath, file } = itemOf(category);
        h.remove(unitPath);
        await h.watch('unlink', file);
        await h.watch('unlinkDir', unitPath);
        expect(h.foldersDeleted()).toHaveLength(0); // waits for the events of the other files of the folder
        await h.debounced();

        const deleted = h.foldersDeleted();
        expect(deleted).toHaveLength(1);
        expect(deleted[0].category).toBe(category);
        expect(deleted[0].deletedFolders).toEqual([`/repo/${unitPath}`]);
        expect(h.plainLogs.some(line => line.includes(`✓ Delete`) && line.includes(unitPath))).toBe(true);
        const pending = h.client.pendingChanges.get(deleted[0].requestId)!;
        expect(pending.isDeletion).toBe(true);
        expect([...(<any>pending.unitHashes.keys())]).toEqual([unitPath]);

        await h.applied(deleted[0].requestId, category);
        expect([...(<any>h.client.syncState.base!.keys())].some(relPath => relPath.startsWith(`${unitPath}/`))).toBe(false);
    });

    test('deleting the folder of the admin user writes it back', async () => {
        h.remove('src/Admin user');
        await h.watch('unlinkDir', 'src/Admin user');
        await h.debounced();
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(2);
        expect(h.plainLogs.some(line => line.includes('Deleted locally but written back from the server : src/Admin user'))).toBe(true);
    });

    test('deleting every item of a category which had several writes them back', async () => {
        h.remove('src/Custom APIs/Orders');
        h.remove('src/Custom APIs/Hello World');
        await h.watch('unlinkDir', 'src/Custom APIs/Orders');
        await h.watch('unlinkDir', 'src/Custom APIs/Hello World');
        await h.debounced();
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(2);
        expect(h.plainLogs.some(line => line.includes('Deleted locally but written back from the server : src/Custom APIs/Orders, src/Custom APIs/Hello World'))).toBe(true);
    });

    test('a folder which comes back before the deletion is sent (an undo) is not deleted', async () => {
        h.remove('src/Schedulers/Nightly');
        await h.watch('unlinkDir', 'src/Schedulers/Nightly');
        h.write('src/Schedulers/Nightly/Nightly.yaml', fixture['src/Schedulers/Nightly/Nightly.yaml']);
        await h.debounced();
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(1);
    });

    test('with an older server the deleted folders are written back instead', async () => {
        h.client.serverSupportsMerge = false;
        h.remove('src/Schedulers/Nightly');
        await h.watch('unlinkDir', 'src/Schedulers/Nightly');
        await h.debounced();
        expect(h.foldersDeleted()).toHaveLength(0);
        expect(h.fullSyncRequests()).toHaveLength(2);
        expect(h.plainLogs.some(line => line.includes('Deleting items needs a newer server'))).toBe(true);
    });

    test('with the real watcher, a file written in the editor is sent', async () => {
        const real = new Harness({ realWatcher: true });
        try {
            await real.connect();
            await real.fullSync(repoFiles(fixture));
            expect(real.client.watcher).toBeTruthy();
            await sleep(300); // the watcher settles after the files of the server were written
            real.write('src/Custom APIs/Orders/Orders.yaml', 'name: Orders\npath: orders-3\n');
            const deadline = Date.now() + 8000;
            while (!real.foldersSent().length && Date.now() < deadline) await sleep(50);
            const sent = real.foldersSent();
            expect(sent.length).toBeGreaterThanOrEqual(1);
            expect(sent[0].category).toBe(EGitSyncType.CUSTOM_APIS);
            expect(fromB64(sent[0].folderChangedOnLocalSystem['/repo/src/Custom APIs/Orders/Orders.yaml'].content)).toBe('name: Orders\npath: orders-3\n');
        } finally {
            await real.close();
        }
    }, 20_000);

    test('with the real watcher, what the server writes is not sent back and a file typed in right after it is', async () => {
        const real = new Harness({ realWatcher: true });
        try {
            await real.connect();
            await real.fullSync(repoFiles(fixture));
            await sleep(300); // the watcher is ready
            await real.serverPush(repoFiles({
                'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: from-the-browser\n',
                'src/Schedulers/Weekly/Weekly.yaml': 'name: Weekly\n',
            }));
            real.write('src/Custom APIs/Hello World/Hello World.yaml', 'name: Hello World\npath: typed-at-once\n');
            const deadline = Date.now() + 8000;
            while (!real.foldersSent().length && Date.now() < deadline) await sleep(20);
            await sleep(500); // what the server wrote would have come back by now
            const sent = real.foldersSent();
            expect(sent.map(o => Object.keys(o.folderChangedOnLocalSystem).some(key => key.includes('/Hello World/')))).toEqual([true]);
            expect(fromB64(sent[0].folderChangedOnLocalSystem['/repo/src/Custom APIs/Hello World/Hello World.yaml'].content)).toBe('name: Hello World\npath: typed-at-once\n');
        } finally {
            await real.close();
        }
    }, 20_000);
});

// ---- Changes coming from the browser ----

describe('items saved in the browser', () => {
    let h: Harness;
    let fixture: { [relPath: string]: string };

    beforeEach(async () => {
        h = new Harness();
        fixture = accountFixture();
        await h.connect();
        await h.fullSync(repoFiles(fixture));
    });

    afterEach(async () => {
        await h?.close();
    });

    test('the files of the saved item are written and remembered as the same on both sides', async () => {
        await h.serverPush(repoFiles({
            'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: orders-v2\n',
            'src/Custom APIs/Orders/versions/2.0.0/Orders.ts': 'export default async () => "v2";\n',
        }));
        expect(h.read('src/Custom APIs/Orders/Orders.yaml')).toBe('name: Orders\npath: orders-v2\n');
        expect(h.read('src/Custom APIs/Orders/versions/2.0.0/Orders.ts')).toBe('export default async () => "v2";\n');
        expect(h.backups()).toEqual([]);
        await sleep(h.client.saveStateDelayMs + 20);
        expect(h.syncStateFile()!.base['src/Custom APIs/Orders/Orders.yaml']).toBe(hashContent(Buffer.from('name: Orders\npath: orders-v2\n')));
    });

    test('the generated files which follow a save (tsconfig.json, the db interfaces) are written too', async () => {
        await h.serverPush(repoFiles({
            'tsconfig.json': '{ "compilerOptions": { "strict": false } }\n',
            'src/db-interfaces.d.ts': 'declare namespace DB {}\n',
        }), 'am_utility_classes');
        expect(h.read('tsconfig.json')).toBe('{ "compilerOptions": { "strict": false } }\n');
        expect(h.read('src/db-interfaces.d.ts')).toBe('declare namespace DB {}\n');
    });

    test('a local change the server never got is kept in a backup before the server version replaces it', async () => {
        h.write('src/Custom APIs/Orders/Orders.yaml', 'typed while it was saved in the browser\n');
        await h.serverPush(repoFiles({ 'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: from-the-browser\n' }));
        expect(h.read('src/Custom APIs/Orders/Orders.yaml')).toBe('name: Orders\npath: from-the-browser\n');
        const [backup] = h.backups();
        expect(h.read(`.local-client/backups/${backup}/local/src/Custom APIs/Orders/Orders.yaml`)).toBe('typed while it was saved in the browser\n');
        expect(h.plainLogs.some(line => line.includes('Changed on the server while it was also changed locally, the server version is taken : src/Custom APIs/Orders/Orders.yaml'))).toBe(true);
    });

    test('a local change the server confirmed receiving is not backed up : the server has it', async () => {
        h.write('src/Custom APIs/Orders/Orders.yaml', 'name: Orders\npath: sent\n');
        await h.watch('change', 'src/Custom APIs/Orders/Orders.yaml');
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, EGitSyncType.CUSTOM_APIS);
        await h.serverPush(repoFiles({ 'src/Custom APIs/Orders/Orders.yaml': 'name: Orders\npath: sent\n' }));
        expect(h.backups()).toEqual([]);
    });

    test('a file the local client does not have is simply written', async () => {
        await h.serverPush(repoFiles({ 'src/Schedulers/Weekly/Weekly.yaml': 'name: Weekly\n' }), 'am_schedulers', 'POST');
        expect(h.read('src/Schedulers/Weekly/Weekly.yaml')).toBe('name: Weekly\n');
        expect(h.backups()).toEqual([]);
    });
});

// ---- Answers of the server to the changes sent ----

describe('answers of the server', () => {
    let h: Harness;

    beforeEach(async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
    });

    afterEach(async () => {
        await h?.close();
    });

    test('an answer to a change nobody waits for only prints its errors', async () => {
        await h.applied('unknown', EGitSyncType.CUSTOM_APIS, { errors: [{ message: 'late error' }] });
        expect(h.plainLogs.some(line => line.includes('✗ Not applied on server : late error'))).toBe(true);
        expect(h.client.syncState.pushed.size).toBe(0);
    });

    test('with a whole change failed, none of its items is remembered as received', async () => {
        h.write('src/Schedulers/Nightly/Nightly.ts', 'a\n');
        await h.watch('change', 'src/Schedulers/Nightly/Nightly.ts');
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, EGitSyncType.SCHEDULERS, {
            isFailed: true,
            errors: [{ message: 'Schedulers is not available on this installation' }],
        });
        expect(h.client.pendingChanges.size).toBe(0);
        expect(h.client.syncState.pushed.size).toBe(0);
    });

    test('an older server never answers : nothing waits for it', async () => {
        h.client.serverSupportsMerge = false;
        h.write('src/Schedulers/Nightly/Nightly.ts', 'a\n');
        await h.watch('change', 'src/Schedulers/Nightly/Nightly.ts');
        expect(h.foldersSent()).toHaveLength(1);
        expect(h.client.pendingChanges.size).toBe(0);
    });
});

// ---- The sync state & the backups ----

describe('sync state & backups', () => {
    let h: Harness;

    beforeEach(() => {
        h = new Harness();
    });

    afterEach(async () => {
        await h?.close();
    });

    test('a state of another version or another server is not used', async () => {
        h.client.config = {
            webSocketURL: WS_URL,
            syncToken: SYNC_TOKEN,
            adminUserPath: ADMIN_PATH,
        };
        h.write('.local-client/sync-state.json', JSON.stringify({
            version: 2,
            serverKey: `${WS_URL}|${ADMIN_PATH}`,
            base: { 'src/a': 'x' },
            pushed: {},
        }));
        h.client.loadSyncState();
        expect(h.client.syncState.base).toBeNull();

        h.write('.local-client/sync-state.json', JSON.stringify({
            version: 1,
            serverKey: `ws://elsewhere|${ADMIN_PATH}`,
            base: { 'src/a': 'x' },
            pushed: {},
        }));
        h.client.loadSyncState();
        expect(h.client.syncState.base).toBeNull();

        h.write('.local-client/sync-state.json', JSON.stringify({
            version: 1,
            serverKey: `${WS_URL}|${ADMIN_PATH}`,
            base: { 'src/a': 'x' },
            pushed: { 'src/a': 'y' },
        }));
        h.client.loadSyncState();
        expect([...(<any>h.client.syncState.base!)]).toEqual([['src/a', 'x']]);
        expect([...(<any>h.client.syncState.pushed)]).toEqual([['src/a', 'y']]);

        h.write('.local-client/sync-state.json', '{ broken');
        h.client.loadSyncState();
        expect(h.client.syncState.base).toBeNull();
    });

    test('the state is saved through a temporary file, and only once a base is known', async () => {
        h.client.config = {
            webSocketURL: WS_URL,
            syncToken: SYNC_TOKEN,
            adminUserPath: ADMIN_PATH,
        };
        h.client.loadSyncState();
        h.client.saveSyncState();
        expect(h.syncStateFile()).toBeNull();

        h.client.syncState.base = new Map([['src/Custom APIs/A/A.ts', 'hash']]);
        h.client.saveSyncStateSoon();
        h.client.saveSyncStateSoon(); // one timer
        expect(h.syncStateFile()).toBeNull();
        await sleep(h.client.saveStateDelayMs + 20);
        expect(h.syncStateFile()).toEqual({
            version: 1,
            serverKey: `${WS_URL}|${ADMIN_PATH}`,
            base: { 'src/Custom APIs/A/A.ts': 'hash' },
            pushed: {},
            unsaved: {},
        });
        expect(h.exists('.local-client/sync-state.json.tmp')).toBe(false);
    });

    test('backups older than the retention are removed, a folder name is never reused', () => {
        const backups = path.join(h.root, '.local-client', 'backups');
        fs.mkdirSync(path.join(backups, 'old'), { recursive: true });
        fs.mkdirSync(path.join(backups, 'recent'), { recursive: true });
        const old = (Date.now() - 8 * 24 * 60 * 60 * 1000) / 1000;
        fs.utimesSync(path.join(backups, 'old'), old, old);
        h.client.removeOldBackups();
        expect(fs.readdirSync(backups).sort()).toEqual(['recent']);

        const first = h.client.getNewBackupFolder();
        fs.mkdirSync(first, { recursive: true });
        const second = h.client.getNewBackupFolder();
        expect(second).toBe(`${first}_2`);
        fs.mkdirSync(second, { recursive: true });
        expect(h.client.getNewBackupFolder()).toBe(`${first}_3`);
    });
});

// ---- Helpers ----

describe('helpers', () => {
    let h: Harness;

    beforeEach(() => {
        h = new Harness();
        h.client.syncCategories = h.client.getSyncCategories();
    });

    afterEach(async () => {
        await h?.close();
    });

    test('the categories : every one is written & merged, by its folder of today & the one of before, all but the admin user can be deleted', () => {
        const categories = h.client.getSyncCategories();
        const both = (category: string) => [category, h.client.getCategoryFolder(category)];
        expect([...(<any>categories.all)].sort()).toEqual([...new Set(Object.values(EGitSyncType).flatMap(both))].sort());
        for (const folder of both(EGitSyncType.ADMIN_USER)) {
            expect(categories.mergeable.has(folder)).toBe(true);
            expect(categories.deletable.has(folder)).toBe(false);
        }
        expect(categories.mergeable.size).toBe(categories.all.size);
        expect(categories.deletable.size).toBe(categories.all.size - 2);
        expect([...(<any>categories.singleFolder)].sort()).toEqual(['Admin user', 'admin_user']);
    });

    test('the folders of today are the ones the server writes (its "SyncType::folder")', () => {
        const server: { [category: string]: string } = {
            'Admin user': 'admin_user',
            'Custom APIs': 'custom_apis',
            'Auth Providers': 'auth_providers',
            'Database migrations': 'database_migrations',
            'Process initializers': 'process_initializers',
            'Events': 'events',
            'Instance API hooks': 'instance_api_hooks',
            'Instance hooks': 'instance_hooks',
            'Database hooks': 'database_hooks',
            'Collection hooks': 'collection_hooks',
            'Instance API settings': 'instance_api_settings',
            'Schedulers': 'schedulers',
            'Schemas': 'schemas',
            'System API hooks': 'system_api_hooks',
            'System API settings': 'system_api_settings',
            'Test cases': 'test_cases',
            'Utility classes': 'utility_classes',
            'WebSocket events': 'web_socket_events',
            'SSR Websites': 'ssr',
            'Groups': 'groups',
            'API testing states': 'api_testing_states',
            'API users': 'api_users',
            'Instances': 'instances',
            'Log profiles': 'log_profiles',
        };
        for (const [category, folder] of Object.entries(server)) {
            expect(h.client.getCategoryFolder(category)).toBe(folder);
            expect(h.client.getCategoryOfFolder(folder)).toBe(category);
            expect(h.client.getCategoryOfFolder(category)).toBe(category);
        }
        // No two categories in one folder.
        const folders = Object.values(EGitSyncType).map(category => h.client.getCategoryFolder(category));
        expect(new Set(folders).size).toBe(folders.length);
        expect(h.client.getCategoryOfFolder('Custom apis')).toBeUndefined();
    });

    test('the category & the folder of a changed path', () => {
        const p = (...segments: string[]) => segments.join(path.sep);
        expect(h.client.getCategoryOfPath(p('src', 'Custom APIs', 'Hello', 'Hello.ts'))).toBe(EGitSyncType.CUSTOM_APIS);
        expect(h.client.getCategoryOfPath(p('src', 'Unknown', 'Hello', 'Hello.ts'))).toBeUndefined();
        expect(h.client.getCategoryOfPath(p('other', 'Custom APIs', 'Hello', 'Hello.ts'))).toBeUndefined();
        expect(h.client.getChangedFolder(EGitSyncType.CUSTOM_APIS, p('src', 'Custom APIs', 'Hello', 'versions', '1.0.0', 'Hello.ts'))).toBe(p('src', 'Custom APIs', 'Hello'));
        expect(h.client.getChangedFolder(EGitSyncType.ADMIN_USER, p('src', 'Admin user', 'data.yaml'))).toBe(p('src', 'Admin user'));
        // The folders of today : the category is the folder as the disk has it.
        expect(h.client.getCategoryOfPath(p('src', 'custom_apis', 'Hello', 'Hello.ts'))).toBe('custom_apis');
        expect(h.client.getCategoryOfPath(p('src', 'ssr', 'shop', 'pages', 'index.tsx'))).toBe('ssr');
        expect(h.client.getChangedFolder('ssr', p('src', 'ssr', 'shop', 'pages', 'blog', '[slug].tsx'))).toBe(p('src', 'ssr', 'shop'));
        expect(h.client.getChangedFolder('admin_user', p('src', 'admin_user', 'data.yaml'))).toBe(p('src', 'admin_user'));
    });

    test('paths of the server & of the disk', () => {
        expect(h.client.getRelPathOfRepoKey('/repo/src/Custom APIs/Hello/Hello.ts')).toBe('src/Custom APIs/Hello/Hello.ts');
        expect(h.client.getRelPathOfRepoKey('/repo/tsconfig.json')).toBe('tsconfig.json');
        expect(h.client.getRelPathOfRepoKey('/repo/package.json')).toBeNull();
        // Git refuses a pull which would write a file of the branch over one it does not track : AGENTS.md comes with the
        // commits of the branch only.
        expect(h.client.getRelPathOfRepoKey('/repo/AGENTS.md')).toBeNull();
        // The skills for AI agents too : they come with the commits of the branch, into .agents/skills and .claude/skills.
        expect(h.client.getRelPathOfRepoKey('/repo/.agents/skills/am-editing-items/SKILL.md')).toBeNull();
        expect(h.client.getRelPathOfRepoKey('/repo/.claude/skills/am-editing-items/references/hooks.md')).toBeNull();
        expect(h.client.getRelPathOfRepoKey('/repo/srcx/a')).toBeNull();
        expect(h.client.getRelPathOfRepoKey('src/a')).toBeNull();
        expect(h.client.getRelPathOfRepoKey('/repo/src/Caf\u0065\u0301/a.ts')).toBe('src/Caf\u00e9/a.ts'); // normalized unicode
        expect(h.client.getRepoKey('src/a')).toBe('/repo/src/a');
        expect(h.client.getAbsPath('src/Custom APIs/a.ts')).toBe(path.join(h.root, 'src', 'Custom APIs', 'a.ts'));
        expect(h.client.toRelPath(path.join('src', 'Custom APIs', 'a.ts'))).toBe('src/Custom APIs/a.ts');
    });

    test('line endings : text files are normalized, binary files are left alone', () => {
        const crlf = b64('a\r\nb\rc\n');
        const eol = path.sep === '\\' ? '\r\n' : '\n';
        expect(fromB64(h.client.normalizeEOLBase64(crlf))).toBe(`a${eol}b${eol}c${eol}`);
        expect(fromB64(h.client.normalizeEOLToLFBase64(crlf))).toBe('a\nb\nc\n');
        const binary = Buffer.from([1, 0, 13, 10]).toString('base64');
        expect(h.client.normalizeEOLBase64(binary)).toBe(binary);
        expect(h.client.normalizeEOLToLFBase64(binary)).toBe(binary);
    });

    test('a file with the same content up to its line endings is the same file', async () => {
        h.write('src/a.ts', 'a\r\nb\r\n');
        expect(await h.client.fsIsFileContentSame(h.root, h.abs('src/a.ts'), b64('a\nb\n'))).toBe(true);
        expect(await h.client.fsIsFileContentSame(h.root, h.abs('src/a.ts'), b64('a\nb\nc\n'))).toBe(false);
        expect(await h.client.fsIsFileContentSame(h.root, h.abs('src/missing.ts'), b64('a'))).toBe(false);
    });

    test('the hash of an item does not depend on the order of its files, and leaves out what the local client does not keep', () => {
        const a = h.client.getUnitHashOfFiles({
            '/repo/src/Custom APIs/A/A.ts': {
                encoding: 'base64',
                content: b64('1'),
            },
            '/repo/src/Custom APIs/A/A.yaml': {
                encoding: 'base64',
                content: b64('2'),
            },
        });
        const b = h.client.getUnitHashOfFiles({
            '/repo/src/Custom APIs/A/A.yaml': {
                encoding: 'base64',
                content: b64('2'),
            },
            '/repo/src/Custom APIs/A/A.ts': {
                encoding: 'base64',
                content: b64('1'),
            },
            '/repo/package.json': {
                encoding: 'base64',
                content: b64('3'),
            },
        });
        expect(a).toBe(b);
        expect(a).toBe(hashUnit(new Map([['src/Custom APIs/A/A.ts', hashContent(Buffer.from('1'))], ['src/Custom APIs/A/A.yaml', hashContent(Buffer.from('2'))]])));
    });

    test('units are grouped by category, in their order', () => {
        const units: IUnitRef[] = [
            {
                category: 'Custom APIs',
                unitPath: 'src/Custom APIs/A',
            },
            {
                category: 'Schedulers',
                unitPath: 'src/Schedulers/B',
            },
            {
                category: 'Custom APIs',
                unitPath: 'src/Custom APIs/C',
            },
        ];
        expect([...(<any>h.client.groupUnitsByCategory(units))]).toEqual([
            ['Custom APIs', [units[0], units[2]]],
            ['Schedulers', [units[1]]],
        ]);
        expect(h.client.getUnitsOfPaths(['src/Custom APIs/A/A.ts', 'src/Custom APIs/A/A.yaml', 'tsconfig.json', 'src/Unknown/P/x.ts'])).toEqual([units[0]]);
    });

    test('a debounced function runs once, after the calls stop, on the local client', async () => {
        const calls: any[] = [];
        const debounced = h.client.debounce(function(this: LocalClient, arg: string) {
            calls.push([this === h.client, arg]);
        });
        debounced.call(h.client, 'a');
        debounced.call(h.client, 'b');
        expect(calls).toEqual([]);
        await sleep(h.client.debounceMs * 2 + 10);
        expect(calls).toEqual([[true, 'b']]);
    });

    test('the items still on the disk', () => {
        expect(h.client.hasAnyLocalUnit()).toBe(false);
        h.write('src/Unknown/P/x.ts', 'x');
        expect(h.client.hasAnyLocalUnit()).toBe(false);
        h.write('src/Custom APIs/.DS_Store', 'x');
        expect(h.client.hasAnyLocalUnit()).toBe(false);
        h.write('src/Custom APIs/A/A.ts', 'x');
        expect(h.client.hasAnyLocalUnit()).toBe(true);
    });

    test('the serialized folder : base64 by the path in the repository, without the files of editors, nested folders included', async () => {
        h.write('src/Custom APIs/A/A.yaml', 'y');
        h.write('src/Custom APIs/A/versions/1.0.0/A.ts', 'v1');
        h.write('src/Custom APIs/A/.DS_Store', 'x');
        const files = await h.client.serializeFolderWithBinary(h.abs('src/Custom APIs/A'), path.join(path.sep + 'repo', 'src', 'Custom APIs', 'A'));
        expect(files).toEqual({
            '/repo/src/Custom APIs/A/A.yaml': {
                encoding: 'base64',
                content: b64('y'),
            },
            '/repo/src/Custom APIs/A/versions/1.0.0/A.ts': {
                encoding: 'base64',
                content: b64('v1'),
            },
        });
        expect(await h.client.serializeFolderWithBinary(h.abs('src/Custom APIs/missing'), '/repo/x')).toEqual({});
    });
});

// ---- Shutdown & signals ----

describe('shutdown', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    test('SIGINT & SIGTERM save the state, close the watcher and leave with code 0', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        h.client.syncState.base!.set('src/x', 'y');
        h.client.saveSyncStateSoon();
        const closed: string[] = [];
        h.client.watcher = { close: async () => closed.push('closed') };

        h.processHandler('SIGINT')();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([0]);
        expect(closed).toEqual(['closed']);
        expect(h.syncStateFile()!.base['src/x']).toBe('y');
        expect(h.plainLogs).toContain('SIGINT received — shutting down');

        h.processHandler('SIGTERM')(); // a second shutdown does nothing
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([0]);
    });

    test('an unexpected error leaves with code 1', async () => {
        h = new Harness();
        await h.connect();
        h.processHandler('uncaughtException')(new Error('boom'));
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.errors.some(line => line.includes('boom'))).toBe(true);
    });

    test('the process hooks are added once per start and can be removed', async () => {
        h = new Harness();
        const before = process.listenerCount('SIGINT');
        await h.connect();
        expect(process.listenerCount('SIGINT')).toBe(before + 1);
        h.client.removeProcessHooks();
        expect(process.listenerCount('SIGINT')).toBe(before);
    });
});

// ---- npm run test ----

describe('test mode', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    const passedResult = () => ({
        runId: 'ignored',
        status: 'PASSED',
        source: 'LOCAL_CLIENT',
        startedAt: 1,
        finishedAt: 2,
        durationMS: 1,
        plan: [],
        results: [],
        summary: {
            total: 2,
            passed: 2,
            failed: 0,
            testCases: 1,
            testCasesFailed: 0,
            durationMS: 1,
        },
        coverage: {
            files: [{
                path: 'src/Custom APIs/Orders/Orders.ts',
                kind: 'CUSTOM_API',
                name: 'Orders',
                lines: {
                    1: 1,
                    2: 0,
                },
                totals: {
                    lines: 2,
                    covered: 1,
                    percent: 50,
                },
            }],
            totals: {
                lines: 2,
                covered: 1,
                percent: 50,
            },
            warnings: [],
        },
    });

    test('--help prints the usage and leaves with 0, an unknown option with 2', async () => {
        h = new Harness();
        await h.client.startTestMode(['--help']);
        expect(h.exitCodes).toEqual([0]);
        expect(h.logs.some(line => line.includes('--filter'))).toBe(true);

        const other = new Harness();
        try {
            await other.client.startTestMode(['--wat']);
            expect(other.exitCodes).toEqual([2]);
            expect(other.errors.some(line => line.includes(`Unknown option '--wat'`))).toBe(true);
        } finally {
            await other.close();
        }
    });

    test('the run starts once registered, its steps are printed, its files are written and the exit code follows the result', async () => {
        h = new Harness();
        await h.client.startTestMode(['orders', '--json', 'out/run.json', '--bail', '--timeout', '9000', '--no-sync']);
        await h.handshake();

        const [run] = h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES);
        expect(run.testRunOptions).toEqual({
            runId: h.client.testMode!.runId,
            filter: 'orders',
            coverage: true,
            bail: true,
            timeoutMS: 9000,
        });
        expect(h.fullSyncRequests()).toHaveLength(0); // nothing is synced with --no-sync
        expect(h.watchStarts).toBe(0);

        const progress = (eventData: any) => h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_TEST_RUN_PROGRESS,
                eventData,
            },
        });
        await progress({
            runId: 'somebody else',
            eventType: 'PLAN',
            plan: [],
            totalSmallTests: 99,
        });
        await progress({
            runId: h.client.testMode!.runId,
            eventType: 'PLAN',
            at: Date.now(),
            plan: [{
                _id: 'a',
                name: 'Orders test',
                testCaseType: 'CUSTOM_API',
                target: 'Orders',
                smallTests: ['one', 'two'],
            }],
            totalSmallTests: 2,
        });
        await progress({
            runId: h.client.testMode!.runId,
            eventType: 'TEST_CASE_FINISHED',
            result: {
                _id: 'a',
                name: 'Orders test',
                testCaseType: 'CUSTOM_API',
                target: 'Orders',
                testCasePass: true,
                durationMS: 5,
                smallTestCases: [{
                    name: 'one',
                    testCasePass: true,
                    durationMS: 1,
                }, {
                    name: 'two',
                    testCasePass: true,
                    durationMS: 1,
                }],
            },
        });
        await h.settle();
        expect(h.logs.some(line => line.includes('Running 1 test case file, 2 tests'))).toBe(true);
        expect(h.logs.some(line => line.includes('99 tests'))).toBe(false);
        expect(h.logs.some(line => line.includes('Orders test'))).toBe(true);

        await h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_TEST_RUN_FINISHED,
                eventData: passedResult(),
            },
        });
        await h.settle();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([0]);
        expect(h.read('coverage/lcov.info')).toBe(`TN:\nSF:${path.join(h.root, 'src', 'Custom APIs', 'Orders', 'Orders.ts')}\nDA:1,1\nDA:2,0\nLF:2\nLH:1\nend_of_record\n`);
        expect(JSON.parse(h.read('coverage/coverage-summary.json')).total.lines.pct).toBe(50);
        expect(JSON.parse(h.read('out/run.json')).status).toBe('PASSED');
        expect(h.logs.some(line => line.includes('Coverage written to coverage'))).toBe(true);
    });

    test('a failed run leaves with 1, a run which did not complete with 2, and --no-coverage writes no coverage', async () => {
        h = new Harness();
        await h.client.startTestMode(['--no-coverage', '--no-sync']);
        await h.handshake();
        const [run] = h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES);
        expect(run.testRunOptions.coverage).toBe(false);
        await h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_TEST_RUN_FINISHED,
                eventData: {
                    ...passedResult(),
                    status: 'FAILED',
                    coverage: undefined,
                    summary: {
                        total: 2,
                        passed: 1,
                        failed: 1,
                        testCases: 1,
                        testCasesFailed: 1,
                        durationMS: 1,
                    },
                },
            },
        });
        await h.settle();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([1]);
        expect(h.exists('coverage')).toBe(false);

        const errored = new Harness();
        try {
            await errored.client.startTestMode(['--no-sync']);
            await errored.handshake();
            await errored.ws.receive({
                type: EWSObjectType.LC_DATA_REQ_RES,
                errors: [{ message: 'No sandbox' }],
                response: {
                    eventType: ELocalClientSubEventType.LC_TEST_RUN_FINISHED,
                    eventData: { runId: 'x' },
                },
            });
            await errored.settle();
            await sleep(errored.client.exitDelayMs + 20);
            expect(errored.exitCodes).toEqual([2]);
            expect(errored.errors.some(line => line.includes('✖ No sandbox'))).toBe(true);
        } finally {
            await errored.close();
        }
    });

    test('the socket closing before the end is reported with code 2', async () => {
        h = new Harness();
        await h.client.startTestMode(['--no-sync']);
        await h.handshake();
        h.ws.onclose({});
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([2]);
        expect(h.errors.some(line => line.includes('closed before the run finished'))).toBe(true);
        expect(FakeWebSocket.instances).toHaveLength(1); // no reconnection for a run
    });

    test('Ctrl+C cancels the run on the server and leaves with 130', async () => {
        h = new Harness();
        await h.client.startTestMode(['--no-sync']);
        await h.handshake();
        h.processHandler('SIGINT')();
        const [cancel] = h.ws.sentOf(ELocalClientSubEventType.LC_CANCEL_TEST_RUN);
        expect(cancel.runId).toBe(h.client.testMode!.runId);
        await sleep(300 + h.client.exitDelayMs + 30);
        expect(h.exitCodes).toEqual([130]);
    });

    test('a missing config leaves with code 2', async () => {
        h = new Harness({ config: null });
        await h.client.startTestMode([]);
        await sleep(20);
        expect(h.exitCodes).toEqual([2]);
    });

    test('the folder is synced with the server first : the first time the server wins, and the run starts at once', async () => {
        h = new Harness();
        const fixture = accountFixture();
        h.write('src/Custom APIs/Orders/versions/2.0.0/Orders.ts', 'a stale copy\n');
        await h.client.startTestMode([]);
        await h.handshake();
        expect(h.fullSyncRequests()).toHaveLength(1);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(0);
        await h.fullSync(repoFiles(fixture));
        expect(h.read('src/Custom APIs/Orders/versions/2.0.0/Orders.ts')).toBe(fixture['src/Custom APIs/Orders/versions/2.0.0/Orders.ts']);
        expect(h.backups()).toHaveLength(1); // the stale copy, kept
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1);
        expect(h.syncStateFile()!.base['src/Custom APIs/Orders/Orders.yaml']).toBeTruthy(); // "npm run start" goes on from here
        expect(h.watchStarts).toBe(0);
        expect(h.logs.some(line => line.includes('sent to the server first'))).toBe(true);
    });

    test('an item changed in the folder is sent first, and the run waits until the server saved it', async () => {
        const start = new Harness();
        const fixture = accountFixture();
        try {
            await start.connect();
            await start.fullSync(repoFiles(fixture));
            start.client.unmarkRunning(); // "npm run start" is stopped
        } finally {
            start.client.removeProcessHooks();
            for (const spy of (<any>start).spies) spy.mockRestore();
        }
        h = new Harness({ root: start.root });
        h.write('src/Test cases/Orders test/Orders test.ts', 'export default async (g: any) => g.sys.test.expect(2).toBe(2);\n');
        await h.client.startTestMode(['orders']);
        await h.handshake();
        await h.fullSync(repoFiles(fixture));
        const [sent] = h.foldersSent();
        expect(sent.category).toBe(EGitSyncType.TEST_CASES);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(0); // not before the server saved it
        expect(h.logs.some(line => line.includes('Waiting for the server to save 1 item of this folder'))).toBe(true);
        await h.applied(sent.requestId, sent.category);
        const [run] = h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES);
        expect(run.testRunOptions.filter).toBe('orders');
        expect(h.errors.filter(line => line.includes('could not be saved'))).toEqual([]);
    });

    test('an item the server could not save is said, and the run goes on with what the server has', async () => {
        const start = new Harness();
        const fixture = accountFixture();
        try {
            await start.connect();
            await start.fullSync(repoFiles(fixture));
            start.client.unmarkRunning();
        } finally {
            start.client.removeProcessHooks();
            for (const spy of (<any>start).spies) spy.mockRestore();
        }
        h = new Harness({ root: start.root });
        h.write('src/Custom APIs/Orders/versions/2.0.0/Orders.ts', 'export default async () => [ // does not compile\n');
        await h.client.startTestMode([]);
        await h.handshake();
        await h.fullSync(repoFiles(fixture));
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, sent.category, { failedFolders: ['src/Custom APIs/Orders'], errors: [{ message: 'Orders : the code does not compile' }] });
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1);
        expect(h.logs.some(line => line.includes('1 item of this folder could not be saved on the server'))).toBe(true);
    });

    test('--push : a folder which never synced (a CI job) sends what differs from the server, and deletes nothing there', async () => {
        h = new Harness();
        const fixture = accountFixture();
        // The commit : a test case changed, a new custom API, and no folder of the scheduler the server has.
        for (const [relPath, content] of Object.entries(fixture)) if (relPath.startsWith('src/') && !relPath.startsWith('src/Schedulers/')) h.write(relPath, content);
        h.write('src/Test cases/Orders test/Orders test.ts', 'export default async (g: any) => g.sys.test.expect(3).toBe(3);\n');
        h.write('src/Custom APIs/Refunds/Refunds.yaml', 'name: Refunds\nactive: true\n');
        await h.client.startTestMode(['--push']);
        await h.handshake();
        await h.fullSync(repoFiles(fixture));
        const sent = h.foldersSent();
        const sentUnits = sent.flatMap(message => [...new Set(Object.keys(message.folderChangedOnLocalSystem).map(key => key.split('/').slice(2, 5).join('/')))]).sort();
        expect(sentUnits).toEqual(['src/Custom APIs/Refunds', 'src/Test cases/Orders test']);
        expect(h.foldersDeleted()).toEqual([]);
        expect(h.read('src/Schedulers/Nightly/Nightly.ts')).toBe(fixture['src/Schedulers/Nightly/Nightly.ts']); // written from the server
        expect(h.read('src/Test cases/Orders test/Orders test.ts')).toContain('expect(3)'); // the folder won
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(0);
        for (const message of sent) await h.applied(message.requestId, message.category);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1);
    });

    test('another local client of the account syncs : the registration is refused, the run goes on without the sync', async () => {
        h = new Harness();
        await h.client.startTestMode(['orders']);
        await h.ws.receive({ type: EWSObjectType.CONNECTED, response: { connected: true } });
        await h.ws.receive({ type: EWSObjectType.REGISTER, response: { invalidOnEvents: [{ errors: [{ message: 'A local client is already connected, and only one local client connection is allowed at a time.' }] }] } });
        expect(h.fullSyncRequests()).toHaveLength(0);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1);
        expect(h.logs.some(line => line.includes('This folder is not synced : the test cases run with what the server has.'))).toBe(true);
        expect(h.exitCodes).toEqual([]);
    });

    test('a sync the server refuses (an account without its git repository) stops the run with code 2', async () => {
        h = new Harness();
        await h.client.startTestMode([]);
        await h.handshake();
        await h.ws.receive({ type: EWSObjectType.LC_DATA_REQ_RES, errors: [{ message: 'Please provide JSON object.' }] });
        await h.settle();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([2]);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(0);
        expect(h.errors.some(line => line.includes('The server did not sync this folder (Please provide JSON object.)') && line.includes('--no-sync'))).toBe(true);
    });

    test('a folder where "npm run start" runs is not synced again : the run starts at once, without a registration', async () => {
        h = new Harness();
        h.write('.local-client/running.json', JSON.stringify({ pid: process.ppid, startedAt: Date.now() }));
        await h.client.startTestMode([]);
        await h.ws.receive({ type: EWSObjectType.CONNECTED, response: { connected: true } });
        // The one registration of the account is the one of "npm run start" : this socket asks for none.
        expect(h.ws.sent.filter(message => message.objType === EWSObjectType.REGISTER)).toHaveLength(0);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1);
        await h.ws.receive({ type: EWSObjectType.REGISTER, response: { validOnEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS' }] } });
        expect(h.fullSyncRequests()).toHaveLength(0);
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(1); // once
        expect(h.logs.some(line => line.includes('"npm run start" runs in this folder'))).toBe(true);
        // A mark of a process which is gone is no reason : that folder is synced.
        const other = new Harness();
        try {
            other.write('.local-client/running.json', JSON.stringify({ pid: 2 ** 30, startedAt: 1 }));
            await other.client.startTestMode([]);
            await other.handshake();
            expect(other.fullSyncRequests()).toHaveLength(1);
        } finally {
            await other.close();
        }
    });

    test('the settings can be variables of the environment : a CI job has no config file', async () => {
        const names = ['AM_WEB_SOCKET_URL', 'AM_SYNC_TOKEN', 'AM_ADMIN_USER_PATH'];
        const before = names.map(name => process.env[name]);
        process.env.AM_WEB_SOCKET_URL = 'ws://ci.example:4646';
        process.env.AM_SYNC_TOKEN = SYNC_TOKEN;
        process.env.AM_ADMIN_USER_PATH = 'shop';
        try {
            h = new Harness({ config: null });
            await h.client.startTestMode(['--no-sync']);
            expect(h.client.config).toEqual({ webSocketURL: 'ws://ci.example:4646', syncToken: SYNC_TOKEN, adminUserPath: 'shop' });
            expect(h.ws.url.startsWith('ws://ci.example:4646')).toBe(true);
            // A variable wins over the file.
            delete process.env.AM_WEB_SOCKET_URL;
            delete process.env.AM_SYNC_TOKEN;
            const filed = new Harness();
            try {
                expect(filed.client.loadConfig()).toEqual({ webSocketURL: WS_URL, syncToken: SYNC_TOKEN, adminUserPath: 'shop' });
            } finally {
                await filed.close();
            }
        } finally {
            names.forEach((name, i) => (before[i] === undefined ? delete process.env[name] : (process.env[name] = before[i])));
        }
    });
});

// ---- The events of the desktop app ----

describe('events mode', () => {
    let h: Harness;
    let fixture: { [relPath: string]: string };

    beforeEach(async () => {
        h = new Harness({ events: true });
        fixture = accountFixture();
    });

    afterEach(async () => {
        await h?.close();
    });

    test('the terminal lines are replaced by one JSON line per event, from the start to the exit', async () => {
        await h.connect();
        await h.fullSync(repoFiles(fixture));
        expect(h.plainLogs).toEqual([]); // no banner, no plain lines

        const types = h.events.map(event => event.type);
        expect(types).toEqual(['start', 'connecting', 'connected', 'full-sync', 'watching']);
        const [start] = h.eventsOf('start');
        expect(start).toMatchObject({
            mode: 'sync',
            appRoot: h.root,
            webSocketURL: WS_URL,
            adminUserPath: ADMIN_PATH,
            nodeVersion: process.version,
        });
        expect(typeof (<any>start).at).toBe('number');
        const [sync] = h.eventsOf('full-sync');
        expect(sync).toMatchObject({
            isFirstSync: true,
            merge: true,
            written: Object.keys(fixture).filter(relPath => relPath.startsWith('src/') || relPath === 'tsconfig.json').length,
            removed: 0,
            sent: [],
            deleted: [],
            restored: [],
            conflicts: [],
        });
        expect(sync.durationMs).toBeGreaterThanOrEqual(0);
        expect(sync.backupPath).toBeUndefined();

        h.processHandler('SIGTERM')();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.eventsOf('exit')).toEqual([expect.objectContaining({
            code: 0,
            reason: 'SIGTERM',
        })]);
    });

    test('what is sent, deleted, received and answered names its category and its item', async () => {
        await h.connect();
        await h.fullSync(repoFiles(fixture));

        h.write('src/Utility classes/helpers -- Money/Money.ts', 'edited\n');
        await h.watch('change', 'src/Utility classes/helpers -- Money/Money.ts');
        expect(h.eventsOf('send')).toEqual([expect.objectContaining({
            category: EGitSyncType.UTILITY_CLASSES,
            unitPath: 'src/Utility classes/helpers -- Money',
            files: 2,
            trigger: 'change',
            path: 'src/Utility classes/helpers -- Money/Money.ts',
        })]);
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, EGitSyncType.UTILITY_CLASSES);
        expect(h.eventsOf('applied')).toEqual([expect.objectContaining({
            requestId: sent.requestId,
            category: EGitSyncType.UTILITY_CLASSES,
            isDeletion: false,
            applied: ['src/Utility classes/helpers -- Money'],
            failed: [],
            isFailed: false,
            errors: [],
        })]);

        h.remove('src/Schedulers/Nightly');
        await h.watch('unlinkDir', 'src/Schedulers/Nightly');
        await h.debounced();
        expect(h.eventsOf('delete')).toEqual([expect.objectContaining({
            category: EGitSyncType.SCHEDULERS,
            unitPaths: ['src/Schedulers/Nightly'],
        })]);

        h.write('src/Custom APIs/Orders/Orders.yaml', 'local\n');
        await h.serverPush(repoFiles({
            'src/Custom APIs/Orders/Orders.yaml': 'browser\n',
            'src/Custom APIs/Orders/versions/2.0.0/Orders.ts': 'browser\n',
        }), 'am_custom_apis', 'PUT');
        const [receive] = h.eventsOf('receive');
        expect(receive).toMatchObject({
            modelName: 'am_custom_apis',
            method: 'PUT',
            units: [{
                category: EGitSyncType.CUSTOM_APIS,
                unitPath: 'src/Custom APIs/Orders',
            }],
            files: 2,
            overwritten: ['src/Custom APIs/Orders/Orders.yaml'],
        });
        expect(receive.backupPath).toMatch(/^\.local-client\/backups\//);
        expect(h.eventsOf('warning')).toEqual([expect.objectContaining({
            code: 'overwritten-by-server',
            unitPaths: ['src/Custom APIs/Orders/Orders.yaml'],
        })]);
    });

    test('a full sync with local changes lists what it sent, deleted, restored and where the backup is', async () => {
        await h.connect();
        await h.fullSync(repoFiles(fixture));
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'edited\n');
        h.remove('src/Schemas/Order');
        h.remove('src/Admin user');
        h.write('src/Test cases/Orders test/Orders test.ts', 'local\n');
        await h.fullSync(repoFiles({
            ...fixture,
            'src/Test cases/Orders test/Orders test.ts': 'server\n',
        }));

        const sync = h.eventsOf('full-sync')[1];
        expect(sync.isFirstSync).toBe(false);
        expect(sync.sent).toEqual([{
            category: EGitSyncType.CUSTOM_APIS,
            unitPath: 'src/Custom APIs/Hello World',
        }]);
        expect(sync.deleted).toEqual([{
            category: EGitSyncType.SCHEMAS,
            unitPath: 'src/Schemas/Order',
        }]);
        expect(sync.restored).toEqual([{
            category: EGitSyncType.ADMIN_USER,
            unitPath: 'src/Admin user',
        }]);
        expect(sync.conflicts).toEqual([{
            unit: {
                category: EGitSyncType.TEST_CASES,
                unitPath: 'src/Test cases/Orders test',
            },
            winner: 'server',
            isWinnerNewer: false,
        }]);
        expect(sync.backupPath).toMatch(/^\.local-client\/backups\//);
        expect(h.eventsOf('warning').map(event => event.code).sort()).toEqual(['restored', 'undated-conflict']);
    });

    test('a lost connection and a refused registration are events too', async () => {
        await h.connect();
        h.ws.onclose({});
        expect(h.eventsOf('disconnected')).toEqual([expect.objectContaining({
            reason: 'closed',
            retryInMs: h.client.reconnectDelayMs,
        })]);
        await sleep(h.client.reconnectDelayMs + 30);
        expect(h.eventsOf('connecting')).toHaveLength(2);

        await h.ws.receive({
            type: EWSObjectType.CONNECTED,
            response: { connected: true },
        });
        await h.ws.receive({
            type: EWSObjectType.REGISTER,
            response: { invalidOnEvents: [{ errors: [{ message: 'Please provide valid sync token value.' }] }] },
        });
        await sleep(h.client.exitDelayMs + 20);
        expect(h.eventsOf('error')).toEqual([expect.objectContaining({
            message: 'Please provide valid sync token value.',
            fatal: true,
        })]);
        expect(h.eventsOf('exit')).toEqual([expect.objectContaining({ code: 1 })]);
    });

    test('an older server : the full sync says it was not a merge', async () => {
        await h.connect();
        await h.fullSync(repoFiles({ 'src/Custom APIs/A/A.ts': 'a' }), { merge: false });
        expect(h.eventsOf('full-sync')).toEqual([expect.objectContaining({
            merge: false,
            isFirstSync: true,
            written: 1,
            removed: 0,
        })]);
    });
});

describe('the folders of today & the SSR websites', () => {
    let h: Harness;
    const yaml = (name: string, extra = '') => `name: ${name}\nactive: true\n${extra}`;
    const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x01, 0x02]);
    const hidden = 'src/ssr/shop/public/.well-known/security.txt';

    /** An account as the server writes it today : folders without spaces, a folder per SSR website in "src/ssr". */
    const fixture = (): { [relPath: string]: string | Buffer } => ({
        'src/admin_user/data.yaml': yaml('admin', 'apiPath: admin\n'),
        'src/custom_apis/Hello_World/Hello_World.yaml': yaml('Hello World', 'path: hello-world\n'),
        'src/custom_apis/Hello_World/Hello_World.ts': 'export default async () => ({ hello: "world" });\n',
        'src/custom_apis/Orders/Orders.yaml': yaml('Orders', 'path: orders\n'),
        'src/custom_apis/Orders/Orders.ts': 'export default async () => [];\n',
        'src/ssr/shop/website.yaml': yaml('shop', 'title: Shop\n'),
        'src/ssr/shop/site.config.ts': 'export default { title: "Shop" };\n',
        'src/ssr/shop/pages/index.tsx': 'export default () => <h1>Shop</h1>;\n',
        'src/ssr/shop/pages/blog/[slug].tsx': 'export default ({ params }) => <h1>{params.slug}</h1>;\n',
        'src/ssr/shop/public/logo.png': PNG,
        [hidden]: 'Contact: mailto:a@example.com\n',
        'src/ssr/shop/tsconfig.json': '{ "compilerOptions": { "jsx": "preserve" } }\n',
        'src/ssr/shop/am-ssr.d.ts': "declare module 'am-ssr' {}\n",
        'src/ssr/blog/website.yaml': yaml('blog'),
        'src/ssr/blog/pages/index.tsx': 'export default () => <h1>Blog</h1>;\n',
        'tsconfig.json': '{ "exclude": ["node_modules", "src/ssr"] }\n',
    });

    beforeEach(async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(fixture()));
    });

    afterEach(async () => {
        await h?.close();
    });

    test('the full sync writes the websites file by file, but the files the local client never reads ; nothing is sent back', async () => {
        expect(h.read('src/ssr/shop/pages/blog/[slug].tsx')).toContain('params.slug');
        expect(fs.readFileSync(h.abs('src/ssr/shop/public/logo.png'))).toEqual(PNG);
        expect(h.read('src/ssr/shop/am-ssr.d.ts')).toContain("declare module 'am-ssr'");
        expect(h.exists(hidden)).toBe(false);
        expect([...(<any>h.client.syncState.base!.keys())].some(relPath => relPath.includes('.well-known'))).toBe(false);
        expect(h.foldersSent()).toHaveLength(0);

        // The same data again : nothing looks changed or deleted locally.
        await h.fullSync(repoFiles(fixture()));
        expect(h.foldersSent()).toHaveLength(0);
        expect(h.foldersDeleted()).toHaveLength(0);
    });

    test('a page taken out of a website is sent as the website without it, once for every page taken out together', async () => {
        h.remove('src/ssr/shop/pages/blog');
        await h.watch('unlink', 'src/ssr/shop/pages/blog/[slug].tsx');
        await h.watch('unlinkDir', 'src/ssr/shop/pages/blog');
        await h.debounced();
        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe('ssr');
        const keys = Object.keys(sent[0].folderChangedOnLocalSystem);
        expect(keys).toContain('/repo/src/ssr/shop/pages/index.tsx');
        expect(keys.some(key => key.includes('/blog/'))).toBe(false);
        // No full sync, which would write the page back.
        expect(h.fullSyncRequests()).toHaveLength(1);
        await h.applied(sent[0].requestId, 'ssr');
        expect(h.exists('src/ssr/shop/pages/blog/[slug].tsx')).toBe(false);
    });

    test('a page taken out of a website while the local client was stopped is taken out on the server too', async () => {
        h.remove('src/ssr/shop/pages/blog/[slug].tsx');
        await h.fullSync(repoFiles(fixture()));
        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(Object.keys(sent[0].folderChangedOnLocalSystem).some(key => key.includes('/blog/'))).toBe(false);
        expect(h.exists('src/ssr/shop/pages/blog/[slug].tsx')).toBe(false);
        // A file an item of another kind lost is still written back : a hook taken away changes the yaml too.
        h.remove('src/custom_apis/Orders/Orders.ts');
        await h.fullSync(repoFiles(fixture()));
        expect(h.exists('src/custom_apis/Orders/Orders.ts')).toBe(true);
    });

    test('a change in a page sends the whole folder of its website, as the category "ssr"', async () => {
        h.write('src/ssr/shop/pages/blog/[slug].tsx', 'export default () => <h1>Changed in the editor</h1>;\n');
        await h.watch('change', 'src/ssr/shop/pages/blog/[slug].tsx');

        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe('ssr');
        const prefix = '/repo/src/ssr/shop/';
        const expected = Object.keys(fixture()).filter(relPath => relPath.startsWith('src/ssr/shop/') && relPath !== hidden).map(relPath => `/repo/${relPath}`).sort();
        expect(Object.keys(sent[0].folderChangedOnLocalSystem).sort()).toEqual(expected);
        expect(fromB64(sent[0].folderChangedOnLocalSystem[`${prefix}pages/blog/[slug].tsx`].content)).toContain('Changed in the editor');
        expect(Buffer.from(sent[0].folderChangedOnLocalSystem[`${prefix}public/logo.png`].content, 'base64')).toEqual(PNG);

        await h.applied(sent[0].requestId, 'ssr');
        expect(h.client.syncState.pushed.has('src/ssr/shop')).toBe(true);
    });

    test('an item of a folder of today changed while the local client was not running is sent, not overwritten', async () => {
        h.write('src/custom_apis/Orders/Orders.ts', 'export default async () => [{ id: 2 }];\n');
        await h.fullSync(repoFiles(fixture()));

        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe('custom_apis');
        expect(Object.keys(sent[0].folderChangedOnLocalSystem).sort()).toEqual(['/repo/src/custom_apis/Orders/Orders.ts', '/repo/src/custom_apis/Orders/Orders.yaml']);
        expect(h.read('src/custom_apis/Orders/Orders.ts')).toContain('{ id: 2 }');
        expect(h.backups()).toEqual([]);
    });

    test('a change in a folder of today is sent by the watcher', async () => {
        h.write('src/custom_apis/Orders/Orders.ts', 'export default async () => [{ id: 3 }];\n');
        await h.watch('change', 'src/custom_apis/Orders/Orders.ts');
        const sent = h.foldersSent();
        expect(sent).toHaveLength(1);
        expect(sent[0].category).toBe('custom_apis');
        expect(Object.keys(sent[0].folderChangedOnLocalSystem).sort()).toEqual(['/repo/src/custom_apis/Orders/Orders.ts', '/repo/src/custom_apis/Orders/Orders.yaml']);
    });

    test('deleting the folder of a website deletes the website on the server', async () => {
        h.remove('src/ssr/blog');
        await h.watch('unlink', 'src/ssr/blog/pages/index.tsx');
        await h.watch('unlink', 'src/ssr/blog/website.yaml');
        await h.watch('unlinkDir', 'src/ssr/blog');
        await h.debounced();

        const deleted = h.foldersDeleted();
        expect(deleted).toHaveLength(1);
        expect(deleted[0].category).toBe('ssr');
        expect(deleted[0].deletedFolders).toEqual(['/repo/src/ssr/blog']);
        await h.applied(deleted[0].requestId, 'ssr');
        expect([...(<any>h.client.syncState.base!.keys())].some(relPath => relPath.startsWith('src/ssr/blog/'))).toBe(false);
    });

    test('the files of a website saved in the panel are written and remembered as the same on both sides', async () => {
        const page = 'export default () => <h1>Saved in the panel</h1>;\n';
        await h.serverPush(repoFiles({ 'src/ssr/shop/pages/index.tsx': page, 'src/ssr/shop/website.yaml': yaml('shop', 'title: Shop\n') }), 'am_ssr_files');
        expect(h.read('src/ssr/shop/pages/index.tsx')).toBe(page);
        expect(h.client.syncState.base!.get('src/ssr/shop/pages/index.tsx')).toBe(hashContent(Buffer.from(page)));
        expect(h.backups()).toEqual([]);
    });
});

// ---- The encrypted channel ----

/**
 * The server side of the encrypted channel (am-sc1), as `crates/am-server/src/secure.rs` speaks it : the handshake
 * answered through a stand-in of `fetch`, the query string of a socket opened with the key of its session.
 */
class FakeChannel {
    sessions: Map<string, Buffer> = new Map();
    handshakes: any[] = [];
    /** What the handshake answers instead : a status, or a failure of the network. */
    refuse: { status?: number; network?: boolean } | null = null;
    private originalFetch: any;

    install() {
        this.originalFetch = (<any>globalThis).fetch;
        (<any>globalThis).fetch = async (url: string, init: any) => {
            this.handshakes.push({ url, body: JSON.parse(init.body) });
            if (this.refuse?.network) throw Object.assign(new TypeError('fetch failed'), { cause: { code: 'ECONNREFUSED' } });
            if (this.refuse?.status) return new Response('Not found', { status: this.refuse.status });
            const client = Buffer.from(JSON.parse(init.body).key, 'base64url');
            const ecdh = crypto.createECDH('prime256v1');
            const server = ecdh.generateKeys();
            const key = Buffer.from(crypto.hkdfSync('sha256', ecdh.computeSecret(client), Buffer.concat([client, server]), Buffer.from('am-sc1 session key'), 32));
            const ticket = crypto.randomBytes(16).toString('base64url');
            this.sessions.set(ticket, key);
            return new Response(JSON.stringify({ success: true, data: { v: 1, key: server.toString('base64url'), ticket, expiresIn: 43200, now: Date.now() } }), { status: 200, headers: { 'content-type': 'application/json' } });
        };
    }

    uninstall() {
        (<any>globalThis).fetch = this.originalFetch;
    }

    /** The query string a socket came with, opened, and the socket put inside the channel. */
    accept(ws: FakeWebSocket): URLSearchParams {
        const url = new URL(ws.url);
        const key = this.sessions.get(url.searchParams.get('amsc'));
        if (!key) throw new Error(`no session for ${ws.url}`);
        const query = openSealed(key, Buffer.from('am-sc1 ws query'), Buffer.from(url.searchParams.get('q'), 'base64url')).toString('utf8');
        ws.channel = { key, sent: 0, received: 0 };
        return new URLSearchParams(query);
    }

    /** The proof of the sync token of a session, for the client or for the server. */
    static proof(key: Buffer, label: 'am-lc1 client ' | 'am-lc1 server ', token = SYNC_TOKEN): string {
        return crypto.createHmac('sha256', token).update(Buffer.concat([Buffer.from(label), exportedOf(key)])).digest('base64url');
    }
}

describe('the encrypted channel', () => {
    let h: Harness;
    let channel: FakeChannel;

    beforeEach(() => {
        channel = new FakeChannel();
        channel.install();
    });

    afterEach(async () => {
        channel.uninstall();
        await h?.close();
        h = undefined;
    });

    /** A local client of the channel, its socket opened : the query string the server read. */
    async function started(): Promise<URLSearchParams> {
        h = new Harness();
        h.client.secureChannel = true;
        await h.client.start();
        return channel.accept(h.ws);
    }

    test('the sync token never travels : the local client proves it inside the channel, and the server proves it back', async () => {
        const query = await started();
        expect(channel.handshakes).toHaveLength(1);
        expect(channel.handshakes[0].url).toBe('http://127.0.0.1:38245/api/secure/handshake');
        expect(channel.handshakes[0].body.v).toBe(1);
        // The address carries a ticket and a sealed query, nothing of the account.
        expect(h.ws.url).not.toContain(SYNC_TOKEN);
        expect(h.ws.url).not.toContain('user-path');
        expect(h.ws.binaryType).toBe('arraybuffer');
        expect(query.get('authorization')).toBeNull();
        expect(query.get('authTokenInfo')).toBe('ws-local-client-sync');
        expect(query.get('user-path')).toBe(ADMIN_PATH);
        expect(query.get('syncProof')).toBe(FakeChannel.proof(h.ws.channel.key, 'am-lc1 client '));

        await h.ws.receive({ type: EWSObjectType.CONNECTED, response: { connected: true, syncProof: FakeChannel.proof(h.ws.channel.key, 'am-lc1 server ') } });
        expect(h.ws.sent).toHaveLength(1);
        expect(h.ws.sent[0].objType).toBe(EWSObjectType.REGISTER);
        await h.ws.receive({ type: EWSObjectType.REGISTER, response: { validOnEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS', wsClientId: 'me' }] } });
        expect(h.plainLogs).toContain('✅ Connected to server via WS (encrypted, the server proved the sync token)');
        expect(h.client.clientId).toBe('me');
        // Everything goes sealed, in both directions : a full sync too.
        expect(h.fullSyncRequests()).toHaveLength(1);
        await h.fullSync(repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'export default 1;\n' }));
        expect(h.read('src/Custom APIs/Hello/Hello.ts')).toBe('export default 1;\n');
    });

    test.each([
        ['no proof', () => undefined],
        ['the proof of the client sent back', (key: Buffer) => FakeChannel.proof(key, 'am-lc1 client ')],
        ['the proof of another token', (key: Buffer) => FakeChannel.proof(key, 'am-lc1 server ', 'another token')],
        ['the proof of another session', () => FakeChannel.proof(crypto.randomBytes(32), 'am-lc1 server ')],
    ])('nothing is said to a server which does not prove the sync token : %s', async (_, proofOf: (key: Buffer) => string) => {
        await started();
        const ws = h.ws;
        const syncProof = proofOf(ws.channel.key);
        await ws.receive({ type: EWSObjectType.CONNECTED, response: { connected: true, ...(syncProof ? { syncProof } : {}) } });
        await sleep(20);
        expect(ws.sent).toEqual([]);
        expect(ws.closed).toBe(true);
        expect(h.exitCodes).toEqual([1]);
        expect(h.plainLogs.some(line => line.includes('The server did not prove that it knows the sync token'))).toBe(true);
    });

    test('a message which can not be opened closes the socket, and a new one is made', async () => {
        await started();
        const first = h.ws;
        await first.onmessage({ data: new Uint8Array([1, 2, 3]).buffer });
        expect(first.closed).toBe(true);
        expect(h.errors.some(line => line.startsWith('Unable to read a message of the server'))).toBe(true);
        // A text frame is no message of the channel either.
        first.closed = false;
        await first.onmessage({ data: JSON.stringify({ type: EWSObjectType.CONNECTED, response: { connected: true } }) });
        expect(first.closed).toBe(true);
        expect(first.sent).toEqual([]);
    });

    test('a server which can not be reached is said once, and asked again', async () => {
        channel.refuse = { network: true };
        h = new Harness();
        h.client.secureChannel = true;
        await h.client.start();
        await sleep(h.client.reconnectDelayMs * 3 + 30);
        expect(FakeWebSocket.instances).toHaveLength(0);
        expect(channel.handshakes.length).toBeGreaterThan(1);
        const said = h.plainLogs.filter(line => line.includes('The connection could not be started'));
        expect(said).toHaveLength(1);
        expect(said[0]).toContain('ECONNREFUSED');
        // A server which answers once more : the socket is made.
        channel.refuse = null;
        await sleep(h.client.reconnectDelayMs * 2 + 30);
        expect(FakeWebSocket.instances.length).toBeGreaterThanOrEqual(1);
        h.client.shuttingDown = true; // no more tries
    });

    test('npm run test leaves at once (2) when the channel can not be started', async () => {
        channel.refuse = { status: 404 };
        h = new Harness();
        h.client.secureChannel = true;
        await h.client.startTestMode([]);
        await sleep(20);
        expect(h.exitCodes).toEqual([2]);
        expect(h.errors.some(line => line.includes('the encrypted channel could not be started at http://127.0.0.1:38245/api/secure/handshake (HTTP 404)'))).toBe(true);
    });
});

// ---- Several local clients of an account ----

describe('several local clients of an account', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
        h = undefined;
    });

    const jane = { id: 'jane', name: 'Jane', host: 'thinkpad', user: 'jane', folder: 'shop-api', platform: 'linux', mode: 'sync', encrypted: true, since: 2 };
    const mike = { id: 'mike', host: 'dell', user: 'mike', folder: 'api', mode: 'test', since: 3 };

    async function connected(events = false) {
        h = new Harness({ events });
        await h.client.start();
        await h.ws.receive({ type: EWSObjectType.CONNECTED, response: { connected: true } });
        await h.ws.receive({ type: EWSObjectType.REGISTER, response: { validOnEvents: [{ eventType: 'LOCAL_CLIENT_SYNC_EVENTS', wsClientId: 'me' }] } });
        await h.fullSync(repoFiles({}));
    }

    async function clients(...list: any[]) {
        await h.ws.receive({ type: EWSObjectType.LC_DATA_REQ_RES, response: { eventType: ELocalClientSubEventType.LC_LOCAL_CLIENTS, eventData: { clients: list } } });
        await h.settle();
    }

    test('who else syncs the account is printed, then who comes and who goes', async () => {
        await connected();
        await clients({ id: 'me', host: 'here', since: 1 }, jane);
        expect(h.plainLogs.some(line => /^👥 Local clients : \[\d\d:\d\d:\d\d\] : 2 local clients sync this account : Jane \(jane@thinkpad, shop-api\) and this one$/.test(line))).toBe(true);
        await clients({ id: 'me', host: 'here', since: 1 }, jane, mike);
        expect(h.plainLogs.some(line => /^👥 Joined : .* : mike@dell \(api\) \(npm run test\) · 3 local clients sync this account$/.test(line))).toBe(true);
        await clients({ id: 'me', host: 'here', since: 1 }, mike);
        expect(h.plainLogs.some(line => /^👥 Left : .* : Jane \(jane@thinkpad, shop-api\) · 2 local clients sync this account$/.test(line))).toBe(true);
        expect(h.client.localClients.map(client => client.id)).toEqual(['me', 'mike']);
    });

    test('alone, nothing is printed ; the desktop app gets every list as an event', async () => {
        await connected(true);
        await clients({ id: 'me', since: 1 });
        await clients({ id: 'me', since: 1 }, jane);
        const events = h.eventsOf('clients');
        expect(events).toHaveLength(2);
        expect(events[0]).toMatchObject({ you: 'me', joined: [], left: [] });
        expect(events[1].joined.map(client => client.id)).toEqual(['jane']);
        expect(h.plainLogs.some(line => line.startsWith('👥'))).toBe(false);
    });

    test('the desktop app gets who made a change, and the files taken away, in the event of the change', async () => {
        await connected(true);
        await h.ws.receive({ type: EWSObjectType.LC_DATA_REQ_RES, response: { eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE, eventData: { modelName: 'am_custom_apis', method: 'PUT', data: repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'a\n' }), origin: { kind: 'panel', name: 'Mayur' }, exact: true } } });
        await h.settle();
        const [received] = h.eventsOf('receive');
        expect(received).toMatchObject({ origin: { kind: 'panel', name: 'Mayur' }, written: 1, removedFiles: [], files: 1 });
        // "removed" is a number in the events of the full sync, which the desktop app reads as such.
        expect((<any>received).removed).toBeUndefined();
        expect(h.plainLogs.some(line => line.startsWith('✓ Receive'))).toBe(false);
    });

    test('a change says who made it : the panel, another local client, a git pull', async () => {
        await connected();
        const push = async (files: IRepoFiles, origin?: any, exact = false) => {
            await h.ws.receive({ type: EWSObjectType.LC_DATA_REQ_RES, response: { eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE, eventData: { modelName: 'am_custom_apis', method: 'PUT', data: files, origin, exact } } });
            await h.settle();
        };
        await push(repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'a\n' }), { kind: 'panel', name: 'Mayur' });
        expect(h.plainLogs.some(line => /^✓ Receive : .* : src\/Custom APIs\/Hello ← the admin panel \(Mayur\)$/.test(line))).toBe(true);
        await push(repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'b\n' }), { kind: 'local-client', ...jane });
        expect(h.plainLogs.some(line => line.endsWith('src/Custom APIs/Hello ← the local client of Jane (jane@thinkpad, shop-api)'))).toBe(true);
        await push(repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'b\n' }), { kind: 'git-pull' });
        expect(h.plainLogs.some(line => line.endsWith('src/Custom APIs/Hello (no change) ← a git pull'))).toBe(true);
        await push(repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'c\n' }));
        expect(h.plainLogs.some(line => line.endsWith('src/Custom APIs/Hello ← the server'))).toBe(true);
        expect(h.read('src/Custom APIs/Hello/Hello.ts')).toBe('c\n');
    });

    test('a file the server has no more in a folder which comes whole is taken away, unless it was changed here', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles({
            'src/SSR Websites/shop/pages/index.tsx': 'index\n',
            'src/SSR Websites/shop/pages/old.tsx': 'old\n',
            'src/SSR Websites/shop/pages/mine.tsx': 'mine\n',
            'src/SSR Websites/blog/pages/index.tsx': 'blog\n',
        }));
        h.write('src/SSR Websites/shop/pages/mine.tsx', 'mine, changed here\n');
        h.write('src/SSR Websites/shop/pages/new.tsx', 'new here\n');
        // Another computer took old.tsx and mine.tsx away : the website comes whole.
        await h.ws.receive({ type: EWSObjectType.LC_DATA_REQ_RES, response: { eventType: ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE, eventData: { modelName: 'am_ssr_files', method: 'PUT', data: repoFiles({ 'src/SSR Websites/shop/pages/index.tsx': 'index, again\n' }), origin: { kind: 'local-client', ...jane }, exact: true } } });
        await h.settle();
        expect(h.exists('src/SSR Websites/shop/pages/old.tsx')).toBe(false);
        expect(h.read('src/SSR Websites/shop/pages/mine.tsx')).toBe('mine, changed here\n');
        expect(h.read('src/SSR Websites/shop/pages/new.tsx')).toBe('new here\n');
        expect(h.read('src/SSR Websites/shop/pages/index.tsx')).toBe('index, again\n');
        expect(h.exists('src/SSR Websites/blog/pages/index.tsx')).toBe(true); // another folder, not sent : untouched
        expect(h.plainLogs.some(line => line.endsWith('src/SSR Websites/shop/pages/old.tsx ← the local client of Jane (jane@thinkpad, shop-api)'))).toBe(true);
        await h.settle();
        expect(Object.keys(h.syncStateFile().base)).not.toContain('src/SSR Websites/shop/pages/old.tsx');
        // Without "exact" (an older server), nothing is taken away.
        await h.serverPush(repoFiles({ 'src/SSR Websites/shop/pages/index.tsx': 'index\n' }), 'am_ssr_files');
        expect(h.exists('src/SSR Websites/shop/pages/new.tsx')).toBe(true);
    });

    test('a full sync after a change of another computer says who made it, and what the server saved is printed', async () => {
        h = new Harness();
        await h.connect();
        await h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: { eventType: ELocalClientSubEventType.LC_SEND_ALL_DATA, eventData: repoFiles({}), syncMeta: { serverTime: Date.now(), mergeVersion: 1, origin: { kind: 'local-client', ...mike } } },
        });
        await h.settle();
        expect(h.plainLogs.some(line => /^✅ Full Sync : \[\d\d:\d\d:\d\d\] ← the local client of mike@dell \(api\)$/.test(line))).toBe(true);
        h.write('src/Custom APIs/Hello/Hello.ts', 'x\n');
        await h.watch('add', 'src/Custom APIs/Hello/Hello.ts');
        const [sent] = h.foldersSent();
        await h.applied(sent.requestId, 'Custom APIs');
        expect(h.plainLogs.some(line => /^✓ Saved on server : .* : src\/Custom APIs\/Hello$/.test(line))).toBe(true);
    });
});

// ---- What the server names is written inside the folder only ----

describe('paths which would leave the folder', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
        h = undefined;
    });

    test('are never written, whatever the server sends', async () => {
        h = new Harness();
        await h.connect();
        const outside = path.join(path.dirname(h.root), `am-lc-escaped-${path.basename(h.root)}.txt`);
        const evil = {
            [`/repo/src/../../${path.basename(outside)}`]: { encoding: 'base64' as const, content: b64('escaped') },
            '/repo/src/Custom APIs/../../../escaped.txt': { encoding: 'base64' as const, content: b64('escaped') },
            '/repo/../tsconfig.json': { encoding: 'base64' as const, content: b64('{}') },
            '/repo/src/Custom APIs/a\\..\\..\\..\\b.txt': { encoding: 'base64' as const, content: b64('escaped') },
            ...repoFiles({ 'src/Custom APIs/Hello/Hello.ts': 'safe\n' }),
        };
        await h.fullSync(evil);
        await h.serverPush(evil);
        expect(fs.existsSync(outside)).toBe(false);
        expect(fs.existsSync(path.join(path.dirname(h.root), 'tsconfig.json'))).toBe(false);
        expect(h.read('src/Custom APIs/Hello/Hello.ts')).toBe('safe\n');
        expect(h.localFiles()).toEqual(['src/Custom APIs/Hello/Hello.ts']);
        expect(h.plainLogs.some(line => line.includes('The server sent files whose paths leave this folder'))).toBe(true);
    });

    test('a path is one of the folder : tsconfig.json or a file of src, without parts which climb', () => {
        h = new Harness();
        const safe = (relPath: string) => h.client.isSafeRelPath(relPath);
        expect(safe('tsconfig.json')).toBe(true);
        expect(safe('src/Custom APIs/Hello/Hello.ts')).toBe(true);
        expect(safe('src/ssr/shop/public/.well-known/security.txt')).toBe(true);
        for (const relPath of ['src/../x', 'src/./x', 'src//x', 'src/', '../src/x', 'package.json', 'src\\..\\x', 'src/a\\b', 'src/a\u0000b', 'srcx/y', '/etc/passwd']) {
            expect([relPath, safe(relPath)]).toEqual([relPath, false]);
        }
    });
});

// ---- The bundle the server writes into the repositories, run as a process ----

// ---- What the process is for ----

describe('the arguments of the process', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    test('--help and --version print and end, a word nobody knows prints the help text and ends with 2 : none of them starts anything', () => {
        h = new Harness();
        for (const [argv, code, said] of <[string[], number, string][]>[
            [['--help'], 0, 'Usage : node localClient.js'],
            [['-h'], 0, 'npm run security'],
            [['--version'], 0, '__AM_VERSION__'],
            [['--halp'], 2, 'Usage : node localClient.js'],
            [['tests'], 2, 'npm run test'],
        ]) {
            h.logs.length = 0;
            h.exitCodes.length = 0;
            runCommand(argv);
            expect([argv, h.exitCodes]).toEqual([argv, [code]]);
            expect(h.logs.join('\n')).toContain(said);
        }
        expect(h.errors).toEqual(["Unknown option '--halp'.", "Unknown command 'tests'."]);
        expect(FakeWebSocket.instances).toHaveLength(0);
    });
});

describe('one local client in a folder', () => {
    let h: Harness;
    const running = '.local-client/running.json';

    afterEach(async () => {
        await h?.close();
    });

    test('a second start ends with a message which names the process, and leaves the mark of the first one', async () => {
        h = new Harness({ events: true });
        // The process which runs the tests stands for the other local client.
        const mark = JSON.stringify({ pid: process.ppid, startedAt: Date.now() - 5000, renewed: true });
        h.write(running, mark);
        await h.client.start();
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([1]);
        expect(FakeWebSocket.instances).toHaveLength(0);
        expect(h.read(running)).toBe(mark);
        const [error] = h.eventsOf('error');
        expect(error.fatal).toBe(true);
        expect(error.message).toContain(`(process ${process.ppid}, since `);
        expect(error.message).toContain('npm run start -- --force');
    });

    test('--force starts a second one, and its end leaves no mark', async () => {
        h = new Harness();
        h.write(running, JSON.stringify({ pid: process.ppid, startedAt: Date.now(), renewed: true }));
        await h.client.start(true);
        expect(FakeWebSocket.instances).toHaveLength(1);
        expect(JSON.parse(h.read(running)).pid).toBe(process.pid);
        await h.client.shutdownAndExit(0);
        expect(h.exists(running)).toBe(false);
    });

    test('the mark of a process which was killed stops nobody, whoever has its number now', async () => {
        h = new Harness();
        const mark = (more: any, renewedAgo = 0) => {
            h.write(running, JSON.stringify({ pid: process.ppid, startedAt: Date.now(), ...more }));
            const at = new Date(Date.now() - renewedAgo);
            fs.utimesSync(h.abs(running), at, at);
            return h.client.isAnotherClientRunning();
        };
        expect(mark({ renewed: true })).toBe(true);
        expect(mark({})).toBe(true); // one of a local client of before, which does not renew it
        expect(mark({ renewed: true }, h.client.runningMarkMs * 7)).toBe(false); // killed a while ago
        expect(mark({ startedAt: Date.now() - (os.uptime() + 3600) * 1000 })).toBe(false); // before the computer was started
        expect(mark({ pid: 0 })).toBe(false);
        expect(mark({ pid: process.pid })).toBe(false);
        h.write(running, 'not json');
        expect(h.client.isAnotherClientRunning()).toBe(false);
    });

    test('the mark is renewed while it runs', async () => {
        h = new Harness();
        h.client.runningMarkMs = 20;
        h.client.markRunning();
        const old = new Date(Date.now() - 60_000);
        fs.utimesSync(h.abs(running), old, old);
        await sleep(120);
        expect(Date.now() - fs.statSync(h.abs(running)).mtimeMs).toBeLessThan(10_000);
        h.client.unmarkRunning();
        expect(h.exists(running)).toBe(false);
    });
});

// ---- The security report ----

describe('npm run security', () => {
    let h: Harness;

    afterEach(async () => {
        await h?.close();
    });

    const scanned = (more: any = {}) => ({
        outcome: 'CHANGED',
        message: 'The report changed.',
        at: '2026-12-24T08:32:00.000Z',
        durationMs: 640,
        score: 64,
        grade: 'C',
        open: 2,
        skipped: 1,
        fixed: 0,
        counts: { CRITICAL: 1, HIGH: 0, MEDIUM: 0, LOW: 1, INFO: 0 },
        findings: [
            { key: 'a', severity: 'CRITICAL', title: 'Every person reads every order', file: 'findings/ROW_SCOPE_MISSING/orders.md' },
            { key: 'b', severity: 'LOW', title: 'A public API', file: 'findings/CUSTOM_API_PUBLIC/health.md' },
        ],
        ...more,
    });
    const answer = async (eventData: any) => {
        await h.ws.receive({
            type: EWSObjectType.LC_DATA_REQ_RES,
            response: {
                eventType: ELocalClientSubEventType.LC_SECURITY_SCANNED,
                eventData,
            },
        });
        await h.settle();
        await sleep(h.client.exitDelayMs + 20);
    };
    const asked = () => h.ws.sentOf(ELocalClientSubEventType.LC_RUN_SECURITY_SCAN);

    test('--help prints the usage, an unknown option ends with 2, a missing config too', async () => {
        h = new Harness({ config: null });
        await h.client.startSecurityMode(['--help']);
        expect(h.logs.join('\n')).toContain('--fail-on');
        await h.client.startSecurityMode(['--wat']);
        await h.client.startSecurityMode([]);
        await sleep(h.client.exitDelayMs + 20);
        expect(h.exitCodes).toEqual([0, 2, 2]);
        expect(FakeWebSocket.instances).toHaveLength(0);
    });

    test('the folder is synced first, then the account is scanned, and what is open is printed with its files', async () => {
        h = new Harness();
        await h.client.startSecurityMode(['--json', 'out/security.json']);
        await h.handshake();
        expect((<any>h.ws.sent[0]).onEvents[0].localClient.mode).toBe('security');
        expect(asked()).toHaveLength(0);
        await h.fullSync(repoFiles(accountFixture()));
        expect(h.ws.sentOf(ELocalClientSubEventType.LC_RUN_TEST_CASES)).toHaveLength(0);
        const [scan] = asked();
        expect(scan.scanId).toBeTruthy();

        await answer(scanned({ scanId: 'one of somebody else' }));
        expect(h.exitCodes).toEqual([]);
        await answer(scanned({ scanId: scan.scanId }));
        expect(h.exitCodes).toEqual([1]); // a critical one is open
        const text = h.plainLogs.join('\n');
        expect(text).toContain('CRITICAL Every person reads every order');
        expect(text).toContain('src/api_security_report/findings/ROW_SCOPE_MISSING/orders.md');
        expect(text).toContain('Score 64 / 100, grade C : 2 open (1 critical, 1 low), 1 skipped');
        expect(JSON.parse(h.read('out/security.json')).findings).toHaveLength(2);
        // Git ignores the folder : the time of a scan makes no commit.
        const state = JSON.parse(h.read('.local-client/security-state.json'));
        expect([state.at, state.open, state.findings]).toEqual(['2026-12-24T08:32:00.000Z', 2, undefined]);
    });

    test('what is open decides the exit code : --fail-on says from which severity on', async () => {
        const mild = scanned({ counts: { LOW: 1 }, open: 1, findings: [{ key: 'b', severity: 'LOW', title: 'A public API' }] });
        for (const [argv, said, code] of <[string[], any, number][]>[
            [['--no-sync'], mild, 0],
            [['--no-sync', '--fail-on', 'low'], mild, 1],
            [['--no-sync', '--fail-on=none'], scanned(), 0],
            [['--no-sync'], scanned({ outcome: 'FAILED', message: 'The scan failed : no database', findings: undefined }), 2],
        ]) {
            h = new Harness();
            await h.client.startSecurityMode(argv);
            await h.handshake();
            expect(h.fullSyncRequests()).toHaveLength(0);
            expect(asked()).toHaveLength(1);
            await answer(said);
            expect([argv, h.exitCodes]).toEqual([argv, [code]]);
            await h.close();
        }
    });

    test('a server which does not answer ends the wait with 2', async () => {
        h = new Harness();
        h.client.securityScanWaitMs = 30;
        await h.client.startSecurityMode(['--no-sync']);
        await h.handshake();
        await sleep(80);
        expect(h.exitCodes).toEqual([2]);
        expect(h.errors.join('\n')).toContain('The server did not answer the scan in time');
    });

    test('a scan which ran on its own is said in one line, and to the desktop app', async () => {
        const state = async () => {
            await h.ws.receive({
                type: EWSObjectType.LC_DATA_REQ_RES,
                response: {
                    eventType: ELocalClientSubEventType.LC_SECURITY_STATE,
                    eventData: { ...scanned(), findings: undefined },
                },
            });
            await h.settle();
        };
        h = new Harness();
        await h.connect();
        await state();
        expect(h.plainLogs.some(line => /^🔒 Security : \[\d\d:\d\d:\d\d\] : scanned, 2 open \(score 64, C\)$/.test(line))).toBe(true);
        expect(JSON.parse(h.read('.local-client/security-state.json')).grade).toBe('C');
        await h.close();

        h = new Harness({ events: true });
        await h.connect();
        await state();
        expect(h.eventsOf('security')).toEqual([expect.objectContaining({
            message: 'Security : scanned, 2 open (score 64, C)',
            open: 2,
            grade: 'C',
        })]);
    });

    test('a finding which is fixed leaves the folder of the report, a file of the person stays', async () => {
        h = new Harness();
        const report = 'src/api_security_report';
        await h.connect();
        await h.fullSync(repoFiles({
            ...accountFixture(),
            [`${report}/report.md`]: '# Report\n',
            [`${report}/findings/ROW_SCOPE_MISSING/orders.md`]: 'orders\n',
            [`${report}/findings/ROW_SCOPE_MISSING/invoices.md`]: 'invoices\n',
        }));
        h.write(`${report}/notes.md`, 'mine\n');
        h.write(`${report}/findings/ROW_SCOPE_MISSING/invoices.md`, 'invoices, with a note of mine\n');
        await h.serverPush(repoFiles({ [`${report}/report.md`]: '# Report, nothing open\n' }), 'am_security_reports');
        expect(h.localFiles().filter(relPath => relPath.startsWith(report))).toEqual([
            `${report}/findings/ROW_SCOPE_MISSING/invoices.md`,
            `${report}/notes.md`,
            `${report}/report.md`,
        ]);
        // A change of another part takes nothing of it away.
        await h.serverPush(repoFiles({ 'src/Schemas/Order/Order.yaml': 'name: Order\nactive: false\n' }));
        expect(h.exists(`${report}/report.md`)).toBe(true);
    });
});

// ---- Items the server did not save, and what it made of the ones it saved ----

describe('items the server did not save', () => {
    let h: Harness;
    const test1 = 'src/Test cases/Partner test';
    const errorsFile = '.local-client/errors.md';

    afterEach(async () => {
        await h?.close();
    });

    const writeTest = (more = '') => {
        h.write(`${test1}/Partner test.yaml`, `name: Partner test\nactive: true\n${more}`);
        h.write(`${test1}/Partner test.ts`, 'export default async (g: any) => g.sys.test.expect(1).toBe(1);\n');
    };
    const send = async () => {
        h.write(`${test1}/Partner test.ts`, `export default async (g: any) => g.sys.test.expect(${Date.now()}).toBeTruthy();\n`);
        await h.watch('change', `${test1}/Partner test.ts`);
        return h.foldersSent().slice(-1)[0];
    };
    const refusal = { failures: [{ folder: test1, errors: ['Utility class Partner not found.'] }], errors: [{ message: 'Test cases › Partner test : Utility class Partner not found.' }] };

    test('a refused item is written into errors.md with its reason, kept over a full sync and a restart, and sent again', async () => {
        h = new Harness();
        const fixture = accountFixture();
        await h.connect();
        await h.fullSync(repoFiles(fixture));
        writeTest();
        const sent = await send();
        expect(sent.foldersOnDisk).toEqual(['Orders test', 'Partner test']);
        expect(h.exists(errorsFile)).toBe(false);
        await h.applied(sent.requestId, sent.category, refusal);
        expect(h.read(errorsFile)).toContain('- `src/Test cases/Partner test` : Utility class Partner not found.');
        expect(h.syncStateFile()!.unsaved).toEqual({ [test1]: 'Utility class Partner not found.' });

        // The server does not have it : it stays on the disk, and is sent again.
        await h.fullSync(repoFiles(fixture));
        expect(h.exists(`${test1}/Partner test.ts`)).toBe(true);
        expect(h.foldersSent()).toHaveLength(2);

        // The next start knows it too.
        const root = h.root;
        h.client.removeProcessHooks();
        h.client.unmarkRunning();
        for (const spy of (<any>h).spies) spy.mockRestore();
        h = new Harness({ root });
        await h.connect();
        await h.fullSync(repoFiles(fixture));
        expect(h.exists(`${test1}/Partner test.ts`)).toBe(true);
        const [again] = h.foldersSent();
        await h.applied(again.requestId, again.category);
        expect(h.exists(errorsFile)).toBe(false);
        expect(h.syncStateFile()!.unsaved).toEqual({});
    });

    test('an item the server had and lost is not deleted here when its last save was refused, or was never answered', async () => {
        for (const isAnswered of [true, false]) {
            h = new Harness();
            const fixture = {
                ...accountFixture(),
                [`${test1}/Partner test.yaml`]: 'name: Partner test\nactive: true\n',
                [`${test1}/Partner test.ts`]: 'export default async (g: any) => g.sys.test.expect(1).toBe(1);\n',
            };
            await h.connect();
            await h.fullSync(repoFiles(fixture)); // both sides have it
            const sent = await send();
            if (isAnswered) await h.applied(sent.requestId, sent.category, refusal);
            await h.fullSync(repoFiles(accountFixture())); // the server has it no more
            expect([isAnswered, h.exists(`${test1}/Partner test.ts`)]).toEqual([isAnswered, true]);
            expect(h.foldersSent()).toHaveLength(2);
            expect(h.foldersDeleted()).toHaveLength(0);
            await h.close();
        }
        // One which was saved and is gone since was deleted there : it goes here too.
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles({ ...accountFixture(), [`${test1}/Partner test.yaml`]: 'name: Partner test\n' }));
        await h.fullSync(repoFiles(accountFixture()));
        expect(h.exists(test1)).toBe(false);
    });

    test('a refused item is sent again when the server has a new one : what it needed may be there now', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        writeTest();
        let sent = await send();
        await h.applied(sent.requestId, sent.category, refusal);
        // A change of an item which was there before brings nothing new.
        h.write('src/Custom APIs/Hello World/Hello World.ts', 'export default async () => "changed";\n');
        await h.watch('change', 'src/Custom APIs/Hello World/Hello World.ts');
        sent = h.foldersSent().slice(-1)[0];
        await h.applied(sent.requestId, sent.category);
        expect(h.foldersSent()).toHaveLength(2);
        h.write('src/Utility classes/Partner/Partner.yaml', 'name: Partner\n');
        await h.watch('add', 'src/Utility classes/Partner/Partner.yaml');
        sent = h.foldersSent().slice(-1)[0];
        await h.applied(sent.requestId, sent.category);
        expect(h.foldersSent()).toHaveLength(4);
        sent = h.foldersSent().slice(-1)[0];
        expect(Object.keys(sent.folderChangedOnLocalSystem)).toEqual([`/repo/${test1}/Partner test.ts`, `/repo/${test1}/Partner test.yaml`]);
        await h.applied(sent.requestId, sent.category);
        expect(h.exists(errorsFile)).toBe(false);
        expect(h.foldersSent()).toHaveLength(4);
    });

    test('a refused item whose folder is deleted is nobody\'s any more', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        writeTest();
        const sent = await send();
        await h.applied(sent.requestId, sent.category, refusal);
        expect(h.exists(errorsFile)).toBe(true);
        h.remove(test1);
        await h.watch('unlinkDir', test1);
        await h.debounced();
        expect(h.exists(errorsFile)).toBe(false);
    });

    test('a setting nobody reads is told with the file which counts, until the item is saved without it', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        const yaml = 'src/Custom APIs/Orders/Orders.yaml';
        const change = async (more: string) => {
            h.write(yaml, `name: Orders\nactive: true\npath: orders\n${more}`);
            await h.watch('change', yaml);
            return h.foldersSent().slice(-1)[0];
        };
        let sent = await change('customApiTimeoutInSeconds: 120\n');
        const message = '`customApiTimeoutInSeconds` in Orders.yaml is not used : Orders.config.ts gives it. Write it there.';
        await h.applied(sent.requestId, sent.category, { warnings: [{ folder: 'src/Custom APIs/Orders', message }] });
        expect(h.plainLogs.some(line => line.includes(`⚠ src/Custom APIs/Orders : ${message}`))).toBe(true);
        expect(h.read(errorsFile)).toContain('# Saved, but not used');
        expect(h.read(errorsFile)).toContain(`- \`src/Custom APIs/Orders\` : ${message}`);
        expect(h.read(errorsFile)).not.toContain('# Not saved on the server');
        sent = await change('');
        await h.applied(sent.requestId, sent.category);
        expect(h.exists(errorsFile)).toBe(false);
    });

    test('npm run test and npm run security repeat what was refused', async () => {
        for (const mode of ['test', 'security']) {
            h = new Harness();
            h.write(errorsFile, '# Not saved on the server\n\n- `src/Test cases/Partner test` : Utility class Partner not found.\n');
            await (mode === 'test' ? h.client.startTestMode(['--no-sync']) : h.client.startSecurityMode(['--no-sync']));
            expect(h.logs.join('\n')).toContain('- `src/Test cases/Partner test` : Utility class Partner not found.');
            await h.close();
        }
    });
});

describe('what the server made of an item', () => {
    let h: Harness;
    const refunds = 'src/Custom APIs/Refunds';
    const yaml = 'name: Refunds\nactive: true\n';
    const withGuid = `guid: 01MAKSY07VWB0DCC3PNCP4ZZTY\n${yaml}`;

    afterEach(async () => {
        await h?.close();
    });

    const saved = async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        h.write(`${refunds}/Refunds.yaml`, yaml);
        h.write(`${refunds}/Refunds.ts`, 'export default async () => 1;\n');
        await h.watch('add', `${refunds}/Refunds.yaml`);
        return h.foldersSent().slice(-1)[0];
    };

    test('the guid of a new item is written into its file, and is no change of the person', async () => {
        const sent = await saved();
        await h.applied(sent.requestId, sent.category, { written: repoFiles({ [`${refunds}/Refunds.yaml`]: withGuid }) });
        expect(h.read(`${refunds}/Refunds.yaml`)).toBe(withGuid);
        await h.watch('change', `${refunds}/Refunds.yaml`);
        expect(h.foldersSent()).toHaveLength(1);
        // The server has exactly this : the next full sync has nothing to send, and nothing to back up.
        await h.fullSync(repoFiles({ ...accountFixture(), [`${refunds}/Refunds.yaml`]: withGuid, [`${refunds}/Refunds.ts`]: 'export default async () => 1;\n' }));
        expect(h.foldersSent()).toHaveLength(1);
        expect(h.backups()).toEqual([]);
    });

    test('a file which was changed meanwhile is left as the person has it', async () => {
        const sent = await saved();
        const mine = `${yaml}path: refunds\n`;
        h.write(`${refunds}/Refunds.yaml`, mine);
        await h.applied(sent.requestId, sent.category, { written: repoFiles({ [`${refunds}/Refunds.yaml`]: withGuid }) });
        expect(h.read(`${refunds}/Refunds.yaml`)).toBe(mine);
    });

    test('nothing is written for an item which was not saved, nor outside of the folder', async () => {
        const sent = await saved();
        await h.applied(sent.requestId, sent.category, {
            failures: [{ folder: refunds, errors: ['no'] }],
            written: { ...repoFiles({ [`${refunds}/Refunds.yaml`]: withGuid }), '/repo/../out.yaml': { encoding: 'base64', content: b64('x') }, '/repo/src/../../out.yaml': { encoding: 'base64', content: b64('x') } },
        });
        expect(h.read(`${refunds}/Refunds.yaml`)).toBe(yaml);
        expect(fs.existsSync(path.join(h.root, '..', 'out.yaml'))).toBe(false);
    });

    test('an item which has another folder on the server moves to it, and nothing of that is sent back', async () => {
        const sent = await saved();
        const moved = 'src/Custom APIs/Money back';
        const files = { [`${moved}/Money back.yaml`]: 'guid: g1\nname: Money back\n', [`${moved}/Money back.ts`]: 'export default async () => 1;\n' };
        await h.applied(sent.requestId, sent.category, { written: repoFiles(files), moved: { [refunds]: moved } });
        expect(h.exists(refunds)).toBe(false);
        for (const [relPath, content] of Object.entries(files)) expect(h.read(relPath)).toBe(content);
        expect(h.plainLogs.some(line => line.includes(`${refunds} → ${moved}`))).toBe(true);
        await h.watch('unlink', `${refunds}/Refunds.yaml`);
        await h.watch('unlinkDir', refunds);
        await h.watch('addDir', moved);
        await h.watch('add', `${moved}/Money back.yaml`);
        await h.debounced();
        expect(h.foldersSent()).toHaveLength(1);
        expect(h.foldersDeleted()).toHaveLength(0);
        await h.fullSync(repoFiles({ ...accountFixture(), ...files }));
        expect(h.foldersSent()).toHaveLength(1);
        expect(h.foldersDeleted()).toHaveLength(0);
    });

    test('it stays when its new folder is taken, or when something in it changed meanwhile', async () => {
        const moved = 'src/Custom APIs/Orders';
        let sent = await saved();
        await h.applied(sent.requestId, sent.category, { written: repoFiles({ [`${moved}/Orders.yaml`]: 'name: Orders\n' }), moved: { [refunds]: moved } });
        expect(h.read(`${refunds}/Refunds.yaml`)).toBe(yaml);
        expect(h.read(`${moved}/Orders.yaml`)).toBe(accountFixture()[`${moved}/Orders.yaml`]);
        await h.close();

        sent = await saved();
        h.write(`${refunds}/Refunds.ts`, 'export default async () => 2;\n');
        await h.applied(sent.requestId, sent.category, { written: repoFiles({ 'src/Custom APIs/Money back/Money back.yaml': 'name: Money back\n' }), moved: { [refunds]: 'src/Custom APIs/Money back' } });
        expect(h.read(`${refunds}/Refunds.ts`)).toContain('=> 2');
        expect(h.exists('src/Custom APIs/Money back')).toBe(false);
        // A folder outside of the ones it keeps is none.
        expect(h.client.isSafeRelPath('src/../x/_')).toBe(false);
    });

    test('a folder which only changed its capitals is gone by its old name, and no item is deleted for it', async () => {
        h = new Harness();
        await h.connect();
        await h.fullSync(repoFiles(accountFixture()));
        fs.renameSync(h.abs('src/Custom APIs/Orders'), h.abs('src/Custom APIs/orders'));
        const isSameName = h.exists('src/Custom APIs/Orders'); // the disks of macOS and Windows
        expect(h.client.fsExistsByName(h.abs('src/Custom APIs/Orders'))).toBe(false);
        expect(h.client.fsExistsByName(h.abs('src/Custom APIs/orders/Orders.yaml'))).toBe(true);
        await h.watch('unlink', 'src/Custom APIs/Orders/Orders.yaml');
        expect(h.foldersSent()).toHaveLength(0); // never sent under a name it has no more
        await h.debounced();
        if (isSameName) expect(h.foldersDeleted()).toHaveLength(0);
    });
});

describe('the bundle, run as "npm run test" runs it', () => {
    const bundle = path.join(__dirname, '../crates/am-core/assets/standalone/localClient.js');

    test('everything it reads when it starts is there : the settings of the file, or of the environment', () => {
        const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'am-lc-bundle-'));
        try {
            // The bundle sits next to its config file in a repository : a copy of it here.
            fs.copyFileSync(bundle, path.join(folder, 'localClient.js'));
            const local = (args: string[], env: NodeJS.ProcessEnv = {}) => require('child_process').spawnSync(process.execPath, ['localClient.js', ...args], {
                cwd: folder,
                env: { ...process.env, AM_WEB_SOCKET_URL: '', AM_SYNC_TOKEN: '', AM_ADMIN_USER_PATH: '', ...env },
                encoding: 'utf8',
                timeout: 20000,
            });
            const help = local(['test', '--help']);
            expect(help.status).toBe(0);
            expect(help.stdout).toContain('--no-sync');
            // No server there : the run does not complete (2), and nothing failed before the connection.
            fs.writeFileSync(path.join(folder, 'local-client.config.js'), `module.exports = () => (${JSON.stringify({ webSocketURL: 'ws://127.0.0.1:9', syncToken: SYNC_TOKEN, adminUserPath: ADMIN_PATH })});\n`);
            for (const args of [['test', '--no-sync'], ['test'], ['test', '--push']]) {
                const filed = local(args);
                expect(`${filed.stdout}${filed.stderr}`).not.toMatch(/before initialization|is not defined|Unable to read|Cannot convert|unhandledRejection/);
                expect(filed.status).toBe(2);
            }
            fs.rmSync(path.join(folder, 'local-client.config.js'));
            const fromEnvironment = local(['test', '--no-sync'], { AM_WEB_SOCKET_URL: 'ws://127.0.0.1:9', AM_SYNC_TOKEN: SYNC_TOKEN, AM_ADMIN_USER_PATH: ADMIN_PATH });
            expect(`${fromEnvironment.stdout}${fromEnvironment.stderr}`).not.toMatch(/before initialization|is not defined|Please provide settings/);
            expect(fromEnvironment.stdout).toContain('ws://127.0.0.1:9');
            expect(fromEnvironment.status).toBe(2);
        } finally {
            fs.rmSync(folder, { recursive: true, force: true });
        }
    });
});
