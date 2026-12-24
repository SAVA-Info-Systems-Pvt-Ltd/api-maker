import * as crypto from 'crypto';
import * as fs from 'fs';
import { Dirent } from 'fs';
import * as os from 'os';
import * as path from 'path';
import * as chokidar from './local_client_utils/chokidar'; // Vendored & bundled into the local client, so it runs without npm install.
import {
    getLocalChangesOverwrittenByServer,
    getUnitOfPath,
    getUnitsOfBase,
    guardUnitDeletions,
    hashContent,
    hashUnit,
    isIgnoredName,
    isIgnoredPath,
    ISyncCategories,
    ISyncConflict,
    ISyncFileState,
    ISyncPlan,
    IUnitRef,
    planFullSync,
} from './local_client_utils/sync-merge'; // Two way merge of the full sync, bundled like chokidar.
import {
    coverageSummaryJson,
    exitCodeOf,
    ITestRunCliArgs,
    lcovReport,
    parseTestArgs,
    TestRunReporter,
    usage,
} from './local_client_utils/test-run'; // "npm run test", bundled like the two above.
import type { ITestRunOptions, ITestRunProgress, ITestRunResult } from './shared/ITestRun';
import { CLIENT_VERSION, cliUsage, parseCommand } from './local_client_utils/cli'; // What the process is for, bundled like the others.
import {
    exitCodeOfScan,
    ISecurityCliArgs,
    ISecurityScanned,
    parseSecurityArgs,
    scanLine,
    scanLines,
    securityUsage,
} from './local_client_utils/security-run'; // "npm run security", bundled like the others.
import {
    CLIENT_PROOF,
    isSameProof,
    ISecureSession,
    proofOf,
    secureAddressOf,
    SERVER_PROOF,
    SESSION_OVER,
    startSession,
    WsSealing,
} from './local_client_utils/channel'; // The encrypted channel of the server, bundled like the others.

/**
 * "AM_LOCAL_CLIENT_EVENTS=json" : every event of the local client is printed as one line "@amlc {json}" (see
 * "ILocalClientEvent") instead of the plain line of the terminal. "API Maker Launchpad", the desktop app, starts the
 * local client that way and draws the events : the items which are sent, received, deleted, the full syncs...
 */
export const EVENTS_ENV = 'AM_LOCAL_CLIENT_EVENTS';
export const EVENT_LINE_PREFIX = '@amlc ';
/**
 * The variables of the environment which give the settings, in the place of local-client.config.js or over it (a CI
 * job). Up here : the local client is made and started before the declarations at the end of this file are reached.
 */
export const CONFIG_ENV: { webSocketURL: string; syncToken: string; adminUserPath: string } = {
    webSocketURL: 'AM_WEB_SOCKET_URL',
    syncToken: 'AM_SYNC_TOKEN',
    adminUserPath: 'AM_ADMIN_USER_PATH',
};
/** The name the other developers and the admin panel know this local client by ("name" of the config wins). */
export const NAME_ENV = 'AM_LOCAL_CLIENT_NAME';
/**
 * The version of what the local client says to the server : 2 is the one which comes inside the encrypted channel,
 * says who it is, is told who else syncs the account and takes the folders of items whole.
 */
export const PROTOCOL_VERSION = '2';

// $$$$_change
export class LocalClient {
    EL = false; // enable logs // $$$$_change
    appRoot = path.resolve(__dirname);

    projectDirectory: string = '';
    config: IConfig;
    C = {
        localClientPath: './local-client.config',
        src: 'src',
        repo: 'repo',
        types: 'types',
        versions: 'versions',
        apis: 'apis',
        listeners: 'listeners',

        // Merge
        tsConfigJson: 'tsconfig.json',
        localClientDir: '.local-client', // Sync state & backups of this folder. ".gitignore" of the repository leaves it out.
        syncStateFile: 'sync-state.json',
        backups: 'backups',
        errorsFile: 'errors.md', // The items the server refused to save, while there are any : a coding agent reads it.
        securityStateFile: 'security-state.json', // The last scan of the security report.

        // Written by the server only, whole : a file which is not sent any more is gone.
        securityReport: 'api_security_report',
    };

    ws: WebSocket;
    /**
     * The socket goes inside the encrypted channel of the server (see "local_client_utils/channel.ts") : the sync token
     * never travels, everything said is sealed, and the server proves that it knows the token. The tests of the
     * protocol turn it off to speak in the clear.
     */
    secureChannel = true;
    /** What seals & opens the messages of the socket, inside the encrypted channel. */
    sealing: WsSealing | null = null;
    /** The session of the socket : what the proof of the server is checked with. */
    secureSession: ISecureSession | null = null;
    /** The server proved that it knows the sync token on this socket. */
    serverProved = false;
    /** The id the server knows this local client by (its "wsClientId"). */
    clientId = '';
    /** The local clients of the account, this one among them, as the server last said ; null until it said. */
    localClients: ILocalClientInfo[] | null = null;
    /** Who could not be reached is said once until it answers again. */
    channelProblem = '';
    /**
     * What this local client itself wrote or removed in the folder lately, by the absolute path : the events of the
     * watcher for them are its own, not changes of the person, and nothing is sent for them (see "isOwnChange"). A file
     * keeps the hash of the bytes written, so a change typed in right after is still sent.
     */
    ownChanges: Map<string, IOwnChange> = new Map();
    skipFileWritingForLocal: any = {};
    orangeStart = '\x1b[38;2;255;165;0m';
    cyanStart = '\x1b[36m';
    colorEnd = '\x1b[0m';
    watcher: any;
    shuttingDown: boolean;
    fullSyncCounter: number = 0;

    /**
     * The server sends "syncMeta" with all the data when it can merge (see "performMergeSync"). An older server does not,
     * then the full sync overwrites the local files with the data of the server, the way it always did.
     */
    serverSupportsMerge = false;
    syncState: ISyncState;
    saveSyncStateTimer: any;
    /** Changes sent to the server which it did not answer yet, by "requestId". See "onLocalChangesApplied". */
    pendingChanges: Map<string, IPendingChange> = new Map();
    /** Saved items whose files hold something nobody reads, with what the server says of it, by their folders. */
    unusedSettings: Map<string, string[]> = new Map();
    /** Items whose folder was deleted locally, sent to the server together once the deletions stop coming. */
    deletedUnits: Map<string, IUnitRef> = new Map();
    /** Websites files were taken out of, by their folders : sent without them once the removals stop coming. */
    unitsToSend: Map<string, string> = new Map();
    /** Messages of the server are processed one after the other, in the order they came. See "queueServerMessage". */
    serverMessages: Promise<void> = Promise.resolve();
    /** More items than this deleted locally at once are written back instead of being deleted on the server. */
    maxUnitDeletions = 10;
    backupRetentionDays = 7;
    /** Written into folders by the file managers of the operating systems, a folder with only these in it is empty. */
    osMetadataFiles = new Set(['.DS_Store', 'Thumbs.db', 'desktop.ini']);
    /** Set in "start" : the enums are declared at the end of this file, after the line which creates the local client. */
    syncCategories: ISyncCategories;
    /** "npm run test" : the run this process is for, nothing is synced then. See "startTestMode". */
    testMode: ITestMode | null = null;

    // Delays, in one place so the tests can shorten them.
    /** A closed or failed connection is opened again after this. */
    reconnectDelayMs = 3000;
    /** Events of the disk which come together (a folder deleted, files removed one after the other) are handled together. */
    debounceMs = 500;
    /** A file is sent once its size stayed the same this long (a save which writes it in parts is sent whole), looked at this often. */
    writeSettleMs = 75;
    writeSettlePollMs = 25;
    /** How long a write or a removal of this local client is known as its own : its events come well within it. */
    ownChangeMemoryMs = 10_000;
    /** The sync state is saved this long after it changed. */
    saveStateDelayMs = 500;
    /** The process leaves this long after the shutdown started, whatever hangs. */
    exitDelayMs = 200;
    /** A run of the test cases waits this long at most for the server to save what its sync sent. */
    testRunSyncWaitMs = 120_000;
    /** A scan somebody asked for ("npm run security") is waited for this long at most. */
    securityScanWaitMs = 10 * 60_000;
    /** ".local-client/running.json" is renewed this often while "npm run start" runs. */
    runningMarkMs = 5000;
    runningTimer: any;
    /** See "EVENTS_ENV". Read once, when the local client is created. */
    eventsMode = process.env[EVENTS_ENV] === 'json';
    /** The handlers of "addProcessHooks", so they can be removed again (the tests create many local clients). */
    processHandlers: { event: string; handler: (...args: any[]) => void }[] = [];

    async start(force = false) {
        this.addProcessHooks();
        if (!this.checkForNodeVersion()) return;
        if (!this.hasConfig()) {
            this.printNotesToProvideLocalClient();
            await this.shutdownAndExit(1);
            return;
        }

        try {
            this.config = this.loadConfig();
        } catch (e) {
            this.printConfigError(e);
            await this.shutdownAndExit(1);
            return;
        }
        // Two of them in one folder would send each change twice, and answer each other's writes.
        const another = force ? null : this.getAnotherClient();
        if (another) {
            const since = another.startedAt ? `, since ${new Date(another.startedAt).toLocaleString()}` : '';
            const message = `Another local client keeps this folder in sync already (process ${another.pid}${since}) : nothing was started. Stop that one first, or start a second one with "npm run start -- --force".`;
            console.error(`${this.orangeStart}✖ ${message}${this.colorEnd}`);
            this.emit({
                type: 'error',
                message,
                fatal: true,
            });
            await this.shutdownAndExit(1);
            return;
        }
        await this.printNotes();
        this.emit({
            type: 'start',
            mode: 'sync',
            appRoot: this.appRoot,
            webSocketURL: this.config.webSocketURL,
            adminUserPath: this.config.adminUserPath,
            nodeVersion: process.version,
        });
        this.syncCategories = this.getSyncCategories();
        this.removeEmptyDirsSync(path.join(this.appRoot, this.C.src));
        this.loadSyncState();
        this.removeOldBackups();
        this.markRunning();
        await this.connectToServerViaWS();
    }

    /**
     * `npm run test [filter] [options]` : the test cases run on the server, in the sandbox of the account, with their
     * mocks, and every step comes back here over the same socket the sync uses. First the folder is merged with the
     * server the way `npm run start` merges it when it starts (see "performMergeSync") and the run waits until the
     * server saved what was sent : the run is the code of this folder. Not when `npm run start` runs in this folder
     * (it keeps it in sync already), nor with `--no-sync`. The coverage of the run is written to "coverage/lcov.info"
     * for the IDE. The exit code says how it went.
     */
    async startTestMode(argv: string[]) {
        const args = parseTestArgs(argv);
        if (args.help) {
            console.log(usage());
            process.exit(0);
            return;
        }
        if (args.errors.length) {
            for (const error of args.errors) console.error(`${this.orangeStart}${error}${this.colorEnd}`);
            console.log(usage());
            process.exit(2);
            return;
        }
        this.addProcessHooks();
        if (!this.checkForNodeVersion()) return;
        if (!this.hasConfig()) {
            this.printNotesToProvideLocalClient();
            await this.shutdownAndExit(2);
            return;
        }
        try {
            this.config = this.loadConfig();
        } catch (e) {
            this.printConfigError(e);
            await this.shutdownAndExit(2);
            return;
        }
        const running = args.sync && this.isAnotherClientRunning();
        this.testMode = {
            args,
            runId: crypto.randomUUID(),
            reporter: new TestRunReporter(line => console.log(line), !!process.stdout.isTTY && !process.env.NO_COLOR, args.verbose),
            words: {
                command: 'npm run test',
                run: 'the test cases run',
                didNotRun: 'the test cases did not run',
            },
            finished: false,
            sync: args.sync && !running,
            waitingForSync: false,
            notApplied: [],
            syncTimer: null,
            syncAsked: false,
            synced: false,
            runSent: false,
        };
        console.log(`${this.cyanStart}Test cases${this.colorEnd} ${this.dimText(`· ${this.config.webSocketURL} · ${this.config.adminUserPath}${args.filter ? ` · filter "${args.filter}"` : ''}${args.coverage ? '' : ' · no coverage'}`)}`);
        if (this.testMode.sync) {
            console.log(this.dimText('The changes of this folder are sent to the server first, then its test cases run (--no-sync : run what the server has).'));
        } else if (running) {
            console.log(this.dimText('"npm run start" runs in this folder : it keeps the files in sync, the test cases run as the server has them.'));
        } else {
            console.log(this.dimText('Nothing is synced (--no-sync) : the test cases saved on the server run.'));
        }
        this.printRefusedItems();
        await this.connectToServerViaWS();
    }

    /**
     * `npm run security [options]` : the account is scanned on the server and what is open is listed here. The folder is
     * synced first, the way `npm run test` does it, so the scan is of the code of this folder. The exit code says whether
     * something bad is open (a CI job).
     */
    async startSecurityMode(argv: string[]) {
        const args = parseSecurityArgs(argv);
        if (args.help) {
            console.log(securityUsage());
            process.exit(0);
            return;
        }
        if (args.errors.length) {
            for (const error of args.errors) console.error(`${this.orangeStart}${error}${this.colorEnd}`);
            console.log(securityUsage());
            process.exit(2);
            return;
        }
        this.addProcessHooks();
        if (!this.checkForNodeVersion()) return;
        if (!this.hasConfig()) {
            this.printNotesToProvideLocalClient();
            await this.shutdownAndExit(2);
            return;
        }
        try {
            this.config = this.loadConfig();
        } catch (e) {
            this.printConfigError(e);
            await this.shutdownAndExit(2);
            return;
        }
        const running = args.sync && this.isAnotherClientRunning();
        this.testMode = {
            args: { ...parseTestArgs([]), push: args.push },
            security: args,
            runId: crypto.randomUUID(),
            reporter: null,
            words: {
                command: 'npm run security',
                run: 'the scan runs',
                didNotRun: 'nothing was scanned',
            },
            finished: false,
            sync: args.sync && !running,
            waitingForSync: false,
            notApplied: [],
            syncTimer: null,
            syncAsked: false,
            synced: false,
            runSent: false,
        };
        console.log(`${this.cyanStart}Security scan${this.colorEnd} ${this.dimText(`· ${this.config.webSocketURL} · ${this.config.adminUserPath}`)}`);
        if (this.testMode.sync) console.log(this.dimText('The changes of this folder are sent to the server first, then the account is scanned (--no-sync : scan what the server has).'));
        else if (running) console.log(this.dimText('"npm run start" runs in this folder : it keeps the files in sync, the account is scanned as the server has it.'));
        this.printRefusedItems();
        await this.connectToServerViaWS();
    }

    /** Asks for the scan of "npm run security", once. */
    sendRunSecurityScan() {
        console.log(this.dimText('Scanning…'));
        this.testMode.syncTimer = setTimeout(() => {
            console.error(`${this.orangeStart}✖ The server did not answer the scan in time. A server of an older version of API Maker does not know "npm run security" : update it, or scan from the page of the report.${this.colorEnd}`);
            this.testMode.finished = true;
            this.shutdownAndExit(2).then();
        }, this.securityScanWaitMs);
        this.sendToServer({
            objType: EWSObjectType.LC_DATA_REQ_RES,
            localClientWSReqRes: {
                eventType: ELocalClientSubEventType.LC_RUN_SECURITY_SCAN,
                scanId: this.testMode.runId,
            },
        });
    }

    /** What the scan of "npm run security" found : printed, written with "--json", and the process ends. */
    async onSecurityScanned(serverResp: IWSResponse) {
        const scanned: ISecurityScanned = serverResp.response.eventData || <any>{};
        if (scanned.scanId && scanned.scanId !== this.testMode.runId) return; // one started elsewhere.
        this.testMode.finished = true;
        const args = this.testMode.security;
        console.log('');
        for (const line of scanLines(scanned, !!process.stdout.isTTY && !process.env.NO_COLOR, `${this.C.src}/${this.C.securityReport}`)) console.log(line);
        let exitCode = exitCodeOfScan(scanned, args.failOn);
        this.writeSecurityState(scanned);
        if (args.json) {
            try {
                const jsonPath = path.resolve(this.appRoot, args.json);
                fs.mkdirSync(path.dirname(jsonPath), { recursive: true });
                fs.writeFileSync(jsonPath, JSON.stringify(scanned, null, 4));
                console.log(this.dimText(`Result written to ${path.relative(this.appRoot, jsonPath) || jsonPath}`));
            } catch (e) {
                console.error(`${this.orangeStart}Unable to write ${args.json} : ${e?.message || e}${this.colorEnd}`);
                if (exitCode === 0) exitCode = 2;
            }
        }
        await this.shutdownAndExit(exitCode);
    }

    /** The server scanned the account on its own (after a save, or when the time came) : said, so nobody has to guess. */
    onSecurityState(scanned: ISecurityScanned) {
        if (!scanned?.outcome) return;
        this.writeSecurityState(scanned);
        const line = scanLine(scanned);
        this.emit({
            type: 'security',
            outcome: scanned.outcome,
            message: `Security : ${line}`,
            score: scanned.score,
            grade: scanned.grade,
            open: scanned.open,
            counts: scanned.counts,
        }, this.testMode ? undefined : `🔒 Security : [${this.getCurrentTime()}] : ${line}`);
    }

    /** ".local-client/security-state.json" : when the report last looked, and what it found. Git ignores the folder. */
    writeSecurityState(scanned: ISecurityScanned) {
        try {
            const { findings, scanId, ...state } = scanned;
            const statePath = path.join(this.appRoot, this.C.localClientDir, this.C.securityStateFile);
            fs.mkdirSync(path.dirname(statePath), { recursive: true });
            fs.writeFileSync(statePath, JSON.stringify(state, null, 4));
        } catch (e) { // Not a reason to stop.
        }
    }

    /** The full sync of a run is done : the run starts once the server saved everything this folder sent. */
    async onTestRunSynced(summary: IFullSyncSummary | undefined) {
        if (!summary) {
            const { command, didNotRun } = this.testMode.words;
            console.error(`${this.orangeStart}✖ The folder could not be synced with the server : ${didNotRun}. "${command} -- --no-sync" takes what the server has.${this.colorEnd}`);
            this.testMode.finished = true;
            await this.shutdownAndExit(2);
            return;
        }
        if (!this.pendingChanges.size) {
            this.startTestRunAfterSync();
            return;
        }
        this.testMode.waitingForSync = true;
        console.log(this.dimText(`Waiting for the server to save ${summary.sent.length + summary.deleted.length} item${summary.sent.length + summary.deleted.length === 1 ? '' : 's'} of this folder…`));
        this.testMode.syncTimer = setTimeout(() => {
            this.warn('test-run-sync-timeout', `The server did not say it saved every item of this folder in time : ${this.testMode.words.run} with what it has.`);
            this.startTestRunAfterSync();
        }, this.testRunSyncWaitMs);
    }

    /** The server did not send its files for the sync of a run : the run does not start, the process says why. */
    async onTestRunSyncRefused(errors: any[]) {
        this.testMode.finished = true;
        const said = errors.map(error => error?.message || JSON.stringify(error)).join(' ; ');
        const { command, didNotRun } = this.testMode.words;
        console.error(`${this.orangeStart}✖ The server did not sync this folder (${said}) : ${didNotRun}. The folder syncs with an account whose git repository is set (the Git page of the panel) ; "${command} -- --no-sync" takes what the server has.${this.colorEnd}`);
        await this.shutdownAndExit(2);
    }

    /** The changes of the folder are on the server (or could not be saved there) : the run starts. */
    startTestRunAfterSync() {
        const testMode = this.testMode;
        if (!testMode || testMode.finished) return;
        testMode.waitingForSync = false;
        clearTimeout(testMode.syncTimer);
        testMode.syncTimer = null;
        if (testMode.notApplied.length) {
            const count = testMode.notApplied.length;
            this.warn('test-run-not-applied', `${count} item${count === 1 ? '' : 's'} of this folder could not be saved on the server (see above) : ${testMode.words.run} with what the server has for ${count === 1 ? 'it' : 'them'}.`, testMode.notApplied);
        }
        this.sendRunTestCases();
    }

    dimText(text: string) {
        return `\x1b[2m${text}\x1b[22m`;
    }

    /** The socket is connected (and synced) : the run starts, once. */
    sendRunTestCases() {
        if (this.testMode.runSent) return;
        this.testMode.runSent = true;
        if (this.testMode.security) {
            this.sendRunSecurityScan();
            return;
        }
        const args = this.testMode.args;
        const testRunOptions: ITestRunOptions = {
            runId: this.testMode.runId,
            filter: args.filter,
            coverage: args.coverage,
            bail: args.bail,
            timeoutMS: args.timeoutMS,
        };
        this.sendToServer({
            objType: EWSObjectType.LC_DATA_REQ_RES,
            localClientWSReqRes: {
                eventType: ELocalClientSubEventType.LC_RUN_TEST_CASES,
                testRunOptions,
            },
        });
    }

    /** One message of the run : a step, or the end. The process exits at the end. */
    async onTestRunMessage(serverResp: IWSResponse) {
        const eventType = serverResp.response?.eventType;
        if (eventType === ELocalClientSubEventType.LC_TEST_RUN_PROGRESS) {
            const progress: ITestRunProgress = serverResp.response.eventData;
            if (progress?.runId && progress.runId !== this.testMode.runId) return; // a run started elsewhere.
            this.testMode.reporter.onProgress(progress);
            return;
        }
        if (eventType !== ELocalClientSubEventType.LC_TEST_RUN_FINISHED) return;
        this.testMode.finished = true;
        if (serverResp.errors?.length) {
            for (const error of serverResp.errors) console.error(`${this.orangeStart}✖ ${error?.message || JSON.stringify(error)}${this.colorEnd}`);
            await this.shutdownAndExit(2);
            return;
        }
        const result: ITestRunResult = serverResp.response.eventData;
        let exitCode = this.testMode.reporter.onFinished(result);
        try {
            this.writeTestRunFiles(result);
        } catch (e) {
            console.error(`${this.orangeStart}Unable to write the files of the run : ${e?.message || e}${this.colorEnd}`);
            if (exitCode === 0) exitCode = 2;
        }
        if (exitCode !== exitCodeOf(result) && exitCode === 0) exitCode = exitCodeOf(result);
        await this.shutdownAndExit(exitCode);
    }

    /** "coverage/lcov.info" and "coverage/coverage-summary.json" for the IDE, the whole result when "--json" asked for it. */
    writeTestRunFiles(result: ITestRunResult) {
        const args = this.testMode.args;
        if (args.json) {
            const jsonPath = path.resolve(this.appRoot, args.json);
            fs.mkdirSync(path.dirname(jsonPath), { recursive: true });
            fs.writeFileSync(jsonPath, JSON.stringify(result, null, 4));
            console.log(this.dimText(`Result written to ${path.relative(this.appRoot, jsonPath) || jsonPath}`));
        }
        if (!result.coverage) return;
        const coverageDir = path.resolve(this.appRoot, args.coverageDir || 'coverage');
        fs.mkdirSync(coverageDir, { recursive: true });
        const lcovPath = path.join(coverageDir, 'lcov.info');
        // Absolute paths, with the separators of this system : the ones the IDEs read without a doubt (istanbul writes the same).
        const resolvePath = (repoPath: string) => path.join(this.appRoot, ...repoPath.split('/'));
        fs.writeFileSync(lcovPath, lcovReport(result.coverage, resolvePath));
        fs.writeFileSync(path.join(coverageDir, 'coverage-summary.json'), JSON.stringify(coverageSummaryJson(result.coverage, resolvePath), null, 4));
        const relative = path.relative(this.appRoot, lcovPath) || lcovPath;
        console.log('');
        console.log(`${this.cyanStart}Coverage written to ${relative}${this.colorEnd}`);
        console.log(this.dimText('  VS Code  : "Coverage Gutters" extension → Coverage Gutters: Watch, the covered lines are marked in the editor.'));
        console.log(this.dimText('  WebStorm : Run → Show Coverage Data… → "+" → pick coverage/lcov.info.'));
    }

    /**
     * Categories the merge knows about, by their folders in "src" : the folder of today ("custom_apis") & the one of a
     * repository written before ("Custom APIs"), see "getCategoryFolder". The admin user can not be deleted.
     */
    getSyncCategories(): ISyncCategories {
        const foldersOf = (categories: string[]) => new Set(categories.flatMap(category => [category, this.getCategoryFolder(category)]));
        const all: string[] = Object.values(EGitSyncType);
        return {
            all: foldersOf(all),
            mergeable: foldersOf(all),
            deletable: foldersOf(all.filter(category => category !== EGitSyncType.ADMIN_USER)),
            singleFolder: foldersOf([EGitSyncType.ADMIN_USER]),
            looseFiles: foldersOf([EGitSyncType.SSR_WEBSITES]),
        };
    }

    /**
     * The folder of a category in "src" as the server writes it : the category in small letters, "_" where it has a
     * space ("Custom APIs" is "src/custom_apis", "SyncType::folder" of the server). A repository written before has
     * the category itself as its folder ("src/Custom APIs"), the server reads both.
     */
    getCategoryFolder(category: string): string {
        if (category === EGitSyncType.EVENTS_WS) return 'web_socket_events';
        if (category === EGitSyncType.SSR_WEBSITES) return 'ssr';
        return category.toLowerCase().replace(/ /g, '_');
    }

    /** The category of a folder of "src", by its folder of today or the one of before. Undefined for any other folder. */
    getCategoryOfFolder(folder: string): EGitSyncType | undefined {
        return Object.values(EGitSyncType).find(category => category === folder || this.getCategoryFolder(category) === folder);
    }

    /** False when this Node.js is too old : the process is leaving, nothing else must run. */
    checkForNodeVersion(): boolean {
        const requiredMajorVersion = 22;
        const currentVersion = process.version; // e.g., 'v20.5.1'
        const majorVersion = parseInt(currentVersion.split('.')[0].replace('v', ''), 10); // Extract major version number

        if (majorVersion < requiredMajorVersion) {
            const message = `Node.js ${requiredMajorVersion}+ is required. Current version: ${currentVersion}`;
            console.error(`${this.orangeStart}${message}${this.colorEnd}`);
            this.emit({
                type: 'error',
                message,
            });
            this.shutdownAndExit(1).then();
            return false;
        }
        return true;
    }

    async printNotes() {
        if (this.eventsMode) return; // The desktop app shows the "start" event instead.
        console.log(this.orangeStart);
        console.log('—————————————————————————————————————— Note ——————————————————————————————————————');
        console.log(' The local client will pull the latest changes from the server and keep them synchronized between the IDE and the server.');
        console.log(` Changes made while it was not running are merged with the server : the newer change wins, and what it replaces is kept in "${this.C.localClientDir}/${this.C.backups}".`);
        console.log(' Several developers can sync the account with the same sync token : each line says where a change comes from (the panel, a git pull, another local client).');
        console.log(` The connection is encrypted end to end : the sync token never leaves this computer, and the server proves it knows it.`);
        console.log(` Current Dir : ${this.appRoot}`);
        console.log(' Run the test cases of the account from here with "npm run test" in another terminal (options : "npm run test -- --help").');
        console.log('——————————————————————————————————————————————————————————————————————————————————');
        console.log(this.colorEnd);
        console.log('');
    }

    printNotesToProvideLocalClient() {
        const message = `Please provide settings in : ${this.getConfigPath()} (or the variables ${Object.values(CONFIG_ENV).join(', ')})`;
        console.log('\x1b[38;2;255;165;0m');
        console.log(` ${message}`);
        console.log('\x1b[0m');
        console.log('');
        this.emit({
            type: 'error',
            message,
        });
    }

    printConfigError(e: any) {
        const message = `Unable to read ${this.getConfigPath()} : ${e?.message || e}`;
        console.error(`${this.orangeStart}${message}${this.colorEnd}`);
        this.emit({
            type: 'error',
            message,
        });
    }

    // <editor-fold desc="Configuration">

    /** "local-client.config.js" next to this file : the folder of the local client, wherever the process was started from. */
    getConfigPath(): string {
        return path.join(this.appRoot, `${this.C.localClientPath}.js`);
    }

    /** Settings are there : the config file, or every setting in the environment (a CI job, see "CONFIG_ENV"). */
    hasConfig(): boolean {
        return this.fsExistsSync(this.getConfigPath()) || Object.values(CONFIG_ENV).every(name => !!process.env[name]?.trim());
    }

    /**
     * The config file exports a function which returns the settings. A variable of the environment (see "CONFIG_ENV")
     * wins over the file, and without the file the variables are the settings : a CI job gives them as its secrets.
     * Whatever is missing is reported by its name, so a copy of the sample config which was not filled in does not
     * fail somewhere deep inside the connection.
     */
    loadConfig(): IConfig {
        const configPath = this.getConfigPath();
        let config: IConfig = <IConfig>{};
        if (this.fsExistsSync(configPath)) {
            const exported = require(/* webpackIgnore: true */ configPath);
            config = typeof exported === 'function' ? exported() : exported;
            if (!config || typeof config !== 'object') throw new Error('the file must export a function which returns the settings, see local-client-sample.config.js');
        }
        config = { ...config };
        for (const [key, name] of Object.entries(CONFIG_ENV) as [keyof IConfig, string][]) {
            if (process.env[name]?.trim()) config[key] = process.env[name];
        }
        for (const key of ['webSocketURL', 'syncToken', 'adminUserPath'] as const) {
            if (typeof config[key] !== 'string' || !config[key].trim()) throw new Error(`please provide '${key}' (or the variable ${CONFIG_ENV[key]})`);
        }
        // Optional : the name the other developers & the admin panel know this local client by.
        const name = process.env[NAME_ENV]?.trim() || (typeof config.name === 'string' ? config.name.trim() : '');
        return {
            webSocketURL: config.webSocketURL.trim(),
            syncToken: config.syncToken.trim(),
            adminUserPath: config.adminUserPath.trim(),
            ...(name ? { name } : {}),
        };
    }

    // </editor-fold>

    // <editor-fold desc="Events">

    /**
     * Something happened which is worth showing. In the events mode (see "EVENTS_ENV") the event is printed as one JSON
     * line, which the desktop app draws; otherwise "plainLine" is printed for the terminal, when there is one.
     */
    emit(event: ILocalClientEvent, plainLine?: string) {
        if (this.eventsMode) {
            console.log(`${EVENT_LINE_PREFIX}${JSON.stringify({
                at: Date.now(),
                ...event,
            })}`);
        } else if (plainLine !== undefined) console.log(plainLine);
    }

    /** A warning : orange in the terminal, an event for the desktop app. */
    warn(code: string, message: string, unitPaths?: string[]) {
        this.emit({
            type: 'warning',
            code,
            message,
            unitPaths,
        }, `${this.orangeStart}⚠ ${message}${this.colorEnd}`);
    }

    // </editor-fold>

    // async parseYaml(text: string): Promise<any> {
    //     // @ts-ignore
    //     const jsyaml = await import('js-yaml');
    //     return jsyaml.load(text);
    // }

    async startWatch() {
        const watchPath = path.join(this.appRoot, this.C.src);

        const watcher = chokidar.watch(watchPath, {
            persistent: true,
            ignoreInitial: true,
            depth: Infinity,
            awaitWriteFinish: {
                stabilityThreshold: this.writeSettleMs,
                pollInterval: this.writeSettlePollMs,
            },
        });

        // wire chokidar events
        watcher
            // @ts-ignore
            .on('add', (p) => this.onWatchEvent('add', p))
            .on('change', (p) => this.onWatchEvent('change', p))
            .on('unlink', (p) => this.onWatchEvent('unlink', p))
            .on('addDir', (p) => this.onWatchEvent('addDir', p))
            .on('unlinkDir', (p) => this.onWatchEvent('unlinkDir', p))
            .on('error', (error: any) => console.error('Watcher error:', error));

        // optional: expose watcher so you can close it later
        this.watcher = watcher;
        if (this.fullSyncCounter === 1) {
            this.emit({ type: 'watching' }, '✅ Local client started...');
        }
    }

    /** True for the paths the watcher never reports : outside of "src", hidden, backup files of editors. */
    shouldIgnoreWatchedPath(fullPath: string): boolean {
        // normalize to posix-like relative path from basePath if needed
        const rel = path.relative(this.appRoot, fullPath);
        if (!rel) return true;
        if (rel.startsWith('.')) return true;
        if (rel.endsWith('~')) return true;
        if (!rel.startsWith(this.C.src)) return true;
        return false;
    }

    /**
     * One event of the file watcher. The folder of the item the file belongs to is sent as a whole (the server saves
     * items, not files); a file which is gone brings a full sync, and a folder which is gone is collected with the
     * other deleted folders ("addDeletedUnit").
     */
    async onWatchEvent(eventType: TWatchEventType, fullPath: string) {
        try {
            if (!fullPath || this.shouldIgnoreWatchedPath(fullPath)) return;
            if (await this.isOwnChange(eventType, fullPath)) return; // The files of the server it wrote are not sent back.
            const filePath = path.relative(this.appRoot, fullPath);
            if (filePath.split(path.sep).some(isIgnoredName)) return; // ".DS_Store", swap files of editors, ... : never part of an item.

            const category = this.getCategoryOfPath(filePath);
            if (!category) return;
            const changedFolder = this.getChangedFolder(category, filePath);
            if (!changedFolder) return;
            const changedFolderAbs = path.join(this.appRoot, changedFolder);
            // "Orders" renamed to "orders" is gone, though macOS and Windows find it by its old name.
            const isRemoval = eventType === 'unlink' || eventType === 'unlinkDir';

            if (isRemoval ? this.fsExistsByName(changedFolderAbs) : this.fsExistsSync(changedFolderAbs)) {
                // A file or a folder taken out of a website : the website is sent without it, the server takes it away.
                if (!this.fsExistsSync(fullPath) && this.syncCategories?.looseFiles?.has(category)) {
                    this.emit({
                        type: 'send',
                        category,
                        unitPath: this.toRelPath(changedFolder),
                        files: 0,
                        trigger: eventType,
                        path: this.toRelPath(filePath),
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);
                    this.unitsToSend.set(this.toRelPath(changedFolder), category);
                    this.sendUnitsWithoutRemovedFilesDebounce(); // A removed folder brings one event for each of its files.
                } else if (!this.fsExistsSync(fullPath)) { // some file removed.
                    this.emit({
                        type: 'send',
                        category,
                        unitPath: this.toRelPath(changedFolder),
                        files: 0,
                        trigger: eventType,
                        path: this.toRelPath(filePath),
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);
                    this.syncAllDataWithServerDebounce(); // A removed folder brings one event for each of its files.
                } else {
                    const keysPrefix = path.join(path.sep + this.C.repo, changedFolder);
                    const folderChangedObj = await this.serializeFolderWithBinary(changedFolderAbs, keysPrefix);
                    const files = Object.keys(folderChangedObj).length;
                    if (!files) return; // A new folder without files yet : its files come with events of their own.

                    this.emit({
                        type: 'send',
                        category,
                        unitPath: this.toRelPath(changedFolder),
                        files,
                        trigger: eventType,
                        path: this.toRelPath(filePath),
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);

                    const unitPath = this.toRelPath(changedFolder);
                    const unitHashes: Map<string, string> = new Map();
                    if (getUnitOfPath(`${unitPath}/_`, this.syncCategories)?.unitPath === unitPath) unitHashes.set(unitPath, this.getUnitHashOfFiles(folderChangedObj));
                    this.sendChangedFoldersToServer(category, folderChangedObj, unitHashes);
                }
            } else {
                this.addDeletedUnit(eventType, filePath);
            }
        } catch (err) {
            console.error('watch handler error', err);
            this.emit({
                type: 'error',
                message: `Unable to handle a change of the disk : ${err?.message || err}`,
            });
        }
    }

    /**
     * Whether an event of the watcher is the echo of what this local client did itself : a file it wrote which still
     * holds what it wrote, a file or a folder it removed which is still gone, a folder it made. Anything else is a
     * change of the person, sent at once, even while the files of the server are being written. A file changed after
     * the local client wrote it is forgotten as its own : going back to what was written is a change too.
     */
    async isOwnChange(eventType: TWatchEventType, fullPath: string): Promise<boolean> {
        const key = path.normalize(fullPath);
        const own = this.ownChanges.get(key);
        if (!own) return false;
        if (Date.now() - own.at > this.ownChangeMemoryMs) {
            this.ownChanges.delete(key);
            return false;
        }
        let isOwn = false;
        if (eventType === 'add' || eventType === 'change') {
            if (own.kind === 'file') {
                try {
                    isOwn = hashOfBytes(await fs.promises.readFile(key)) === own.hash;
                } catch (e) { // Gone already : its removal has an event of its own.
                }
            }
        } else if (eventType === 'unlink') isOwn = own.kind === 'removed' && !this.fsExistsByName(key);
        else if (eventType === 'addDir') isOwn = own.kind === 'dir';
        else if (eventType === 'unlinkDir') isOwn = own.kind === 'removedDir' && !this.fsExistsByName(key);
        if (!isOwn) this.ownChanges.delete(key);
        return isOwn;
    }

    /** A file this local client writes, with the bytes it writes : its events are not sent back (see "isOwnChange"). */
    rememberOwnWrite(absPath: string, bytes: Buffer) {
        this.rememberOwnChange(absPath, {
            kind: 'file',
            hash: hashOfBytes(bytes),
            at: Date.now(),
        });
    }

    /** The folders the write of a file makes : the ones from its folder up which are not there yet. */
    rememberOwnDirsOf(absFilePath: string) {
        const stop = path.normalize(this.appRoot);
        let dir = path.dirname(path.normalize(absFilePath));
        while (dir.startsWith(stop) && dir !== stop && !this.fsExistsSync(dir)) {
            this.rememberOwnChange(dir, {
                kind: 'dir',
                at: Date.now(),
            });
            dir = path.dirname(dir);
        }
    }

    rememberOwnChange(absPath: string, change: IOwnChange) {
        const now = Date.now();
        // What is too old to come back as an event is forgotten, now and then.
        if (this.ownChanges.size > 1000) for (const [key, kept] of this.ownChanges) if (now - kept.at > this.ownChangeMemoryMs) this.ownChanges.delete(key);
        this.ownChanges.set(path.normalize(absPath), change);
    }

    getCurrentTime() {
        const now = new Date();
        const hours = String(now.getHours()).padStart(2, '0');
        const minutes = String(now.getMinutes()).padStart(2, '0');
        const seconds = String(now.getSeconds()).padStart(2, '0');
        return `${hours}:${minutes}:${seconds}`;
    }

    /**
     * The folder of an item is gone. Deleting a folder brings one event for each of its files, so the items are
     * collected & handled together once the events stop coming.
     */
    addDeletedUnit(eventType: string, filePath: string) {
        const relPath = this.toRelPath(filePath);
        // The folder of an item is reported by "unlinkDir", the files inside it by "unlink".
        const unit = getUnitOfPath(eventType === 'unlinkDir' ? `${relPath}/_` : relPath, this.syncCategories);
        if (unit) this.deletedUnits.set(unit.unitPath, unit);
        this.sendDeletedUnitsToServerDebounce();
    }

    /**
     * Deletes on the server the items whose folders were deleted locally. Deleting a folder is also what an accident
     * looks like, so the same checks as the full sync apply ("guardUnitDeletions") & whatever fails them is written back.
     */
    sendDeletedUnitsToServer() {
        // A folder which came back in the meantime (an undo, a folder renamed back) was not deleted.
        const units = [...this.deletedUnits.values()].filter(unit => !this.fsExistsSync(this.getAbsPath(unit.unitPath)));
        for (const unit of units) {
            this.syncState?.unsaved.delete(unit.unitPath);
            this.unusedSettings.delete(unit.unitPath);
        }
        this.writeRefusedItems();
        let isFullSyncNeeded = false;
        this.deletedUnits.clear();

        if (units.length && (!this.serverSupportsMerge || !this.syncState.base)) {
            this.warn('deletion-needs-newer-server', `Deleting items needs a newer server (or one full sync first), so the deleted folders are written back : ${units.map(unit => unit.unitPath).join(', ')}`, units.map(unit => unit.unitPath));
            isFullSyncNeeded = true;
        } else if (units.length) {
            const unitsOfBase = getUnitsOfBase(this.syncState.base, this.syncCategories);
            const { allowed, refused } = guardUnitDeletions(units, unitsOfBase, this.hasAnyLocalUnit(), this.maxUnitDeletions, this.syncCategories);
            if (!this.eventsMode) for (const unit of allowed) console.log(`✓ Delete : [${this.getCurrentTime()}] : ${unit.unitPath}`);
            this.deleteUnitsOnServer(allowed);
            if (refused.length) {
                this.printRestoredUnits(refused);
                isFullSyncNeeded = true;
            }
        }

        if (isFullSyncNeeded) this.syncAllDataWithServer();
    }

    sendDeletedUnitsToServerDebounce = this.debounce(this.sendDeletedUnitsToServer);

    /** The websites files were taken out of, sent once the removals stop coming : each as it is now on the disk. */
    async sendUnitsWithoutRemovedFiles() {
        const units = [...this.unitsToSend.entries()];
        this.unitsToSend.clear();
        for (const [unitPath, category] of units) {
            const folder = this.getAbsPath(unitPath);
            if (!this.fsExistsSync(folder)) continue; // The whole website went : "addDeletedUnit" has it.
            const files = await this.serializeFolderWithBinary(folder, this.getRepoKey(unitPath));
            if (!Object.keys(files).length) continue;
            this.sendChangedFoldersToServer(category, files, new Map([[unitPath, this.getUnitHashOfFiles(files)]]));
        }
    }

    sendUnitsWithoutRemovedFilesDebounce = this.debounce(this.sendUnitsWithoutRemovedFiles);

    /** The returned function waits "debounceMs" after its last call, then calls "fn" once, on the local client. */
    debounce(fn: any) {
        let timer = null;
        return function(this: LocalClient, ...args) {
            clearTimeout(timer);
            timer = setTimeout(() => {
                fn.apply(this, args);
            }, this.debounceMs);
        };
    }

    /** The folder of the category of a file of "src", as the disk has it ("custom_apis", "Custom APIs", "ssr"). Undefined outside of the categories. */
    getCategoryOfPath(filename: string): string | undefined {
        const changeBase = path.join(this.C.src);
        if (!filename.startsWith(changeBase)) return; // ignore files outside of src folder.

        const segments: string[] = filename.split(path.sep).filter(o => !!o);
        const category = segments[1];

        if (category && this.getCategoryOfFolder(category)) return category;
    }

    getChangedFolder(category: string, filename: string): string {
        const segments = filename.split(path.sep);
        const kind = this.getCategoryOfFolder(category);
        let changedFolderPath = '';
        if (kind === EGitSyncType.ADMIN_USER) changedFolderPath = segments.slice(0, 2).join(path.sep);
        else changedFolderPath = segments.slice(0, 3).join(path.sep);
        return changedFolderPath;
    }

    async serializeFolderWithBinary(dirPath: string, pathPrefix: string): Promise<IRepoFiles> {
        const result: IRepoFiles = {};
        const localClient = this;

        async function walk(currentPath: string) {
            const entries: Dirent[] = <any>await localClient.readDirCustom(currentPath, { withFileTypes: true });

            for (const entry of entries) {
                if (isIgnoredName(<string>entry.name)) continue; // ".DS_Store", swap files of editors, ... : the server has no use for them.
                const fullPath = path.join(currentPath, <string>entry.name);
                const fullPathNormal = path.normalize(fullPath);
                if (entry.isDirectory()) await walk(fullPathNormal);
                else { // Read as buffer and encode to base64
                    const content = fs.readFileSync(fullPathNormal);
                    const relativePath = path.relative(dirPath, fullPathNormal);
                    const objectKey = path.join(pathPrefix, relativePath);
                    const linuxPath = objectKey.split(path.sep).join(path.posix.sep).normalize('NFC');
                    result[linuxPath] = {
                        encoding: 'base64',
                        content: content.toString('base64'),
                    };
                }
            }
        }

        await walk(dirPath);
        return result;
    }

    sendToServer(data: any) {
        try {
            const text = JSON.stringify(data);
            this.ws.send(<any>(this.sealing ? this.sealing.seal(text) : text));
        } catch (e) {
            console.log(e);
        }
    }

    /**
     * The query string of the socket. Inside the encrypted channel the local client proves that it knows the sync
     * token ("syncProof", bound to the session) : the token itself never travels. In the clear (the tests of the
     * protocol) the sync token is the query, as a localClient.js of before sends it.
     */
    getWebSocketQuery(): string {
        const authTokenInfo = 'ws-local-client-sync';
        const proof = this.secureSession ? proofOf(this.config.syncToken, CLIENT_PROOF, this.secureSession.exported) : '';
        const token = proof ? `syncProof=${proof}` : `authorization=${encodeURIComponent(this.config.syncToken)}`;
        return `authTokenInfo=${authTokenInfo}&${token}&user-path=${encodeURIComponent(this.config.adminUserPath)}`;
    }

    /** The address of the socket : inside the encrypted channel its query string is sealed (see "getWebSocketQuery"). */
    getWebSocketAddress(): string {
        if (this.secureSession) return secureAddressOf(this.config.webSocketURL, this.secureSession, this.getWebSocketQuery());
        const url = this.config.webSocketURL;
        return `${url}${url.includes('?') ? '&' : '?'}${this.getWebSocketQuery()}`;
    }

    /**
     * Who this local client is, for the server : the panel of the account & the other local clients list it. The name
     * of the config (or of AM_LOCAL_CLIENT_NAME), the machine, the user of the system, the folder (its name, not its
     * path), the system, "sync" or "test".
     */
    describeSelf(): ILocalClientSaid {
        let user = '';
        try {
            user = os.userInfo().username;
        } catch (e) { // No user known to the system (a container) : nothing said.
        }
        return {
            ...(this.config.name ? { name: this.config.name } : {}),
            host: os.hostname(),
            ...(user ? { user } : {}),
            folder: path.basename(this.appRoot),
            platform: process.platform,
            mode: this.testMode ? (this.testMode.security ? 'security' : 'test') : 'sync',
            version: PROTOCOL_VERSION,
        };
    }

    /** The connection could not be made, or was lost : said, then made again a moment later. */
    retryConnection(reason: 'closed' | 'error', line?: string) {
        this.emit({
            type: 'disconnected',
            reason,
            retryInMs: this.reconnectDelayMs,
        }, line);
        this.pendingChanges.clear(); // Their answers can not come anymore, the full sync after reconnecting sorts them out.
        setTimeout(this.connectToServerViaWS.bind(this), this.reconnectDelayMs);
    }

    async connectToServerViaWS() {
        if (this.shuttingDown) return;
        this.emit({
            type: 'connecting',
            webSocketURL: this.config.webSocketURL,
        }, '⏳ Connecting to server...');

        // A session of the encrypted channel for this socket : the keys are agreed on, the server answers its ticket.
        this.sealing = null;
        this.secureSession = null;
        this.serverProved = false;
        if (this.secureChannel) {
            try {
                this.secureSession = await startSession(this.config.webSocketURL);
                this.channelProblem = '';
            } catch (e) {
                const problem = `The connection could not be started : ${e?.message || e}. Check that the server runs and that webSocketURL of local-client.config.js reaches it.`;
                const repeated = problem === this.channelProblem;
                this.channelProblem = problem;
                if (this.testMode) {
                    console.error(`${this.orangeStart}✖ ${problem}${this.colorEnd}`);
                    this.testMode.finished = true;
                    await this.shutdownAndExit(2);
                    return;
                }
                this.retryConnection('error', repeated ? undefined : `${this.orangeStart}⚠ ${problem} Trying again...${this.colorEnd}`);
                return;
            }
            this.sealing = new WsSealing(this.secureSession.key);
        }

        const ws = new WebSocket(this.getWebSocketAddress());
        this.ws = ws;
        if (this.sealing) ws.binaryType = 'arraybuffer';
        const sealing = this.sealing;
        const registeredEvents = [];

        const sendRegisterEvent = () => {
            this.sendToServer({
                objType: EWSObjectType.REGISTER,
                onEvents: [{
                    eventType: 'LOCAL_CLIENT_SYNC_EVENTS',
                    localClient: this.describeSelf(),
                }],
            });
        };

        function cleanWS(wsTemp: WebSocket) {
            wsTemp.onopen = null;
            wsTemp.onmessage = null;
            wsTemp.onerror = null;
            wsTemp.onclose = null;
            wsTemp.close();
        }

        this.ws.onmessage = async (event) => {
            let serverResp: any;
            try {
                serverResp = JSON.parse(sealing ? sealing.open(event.data) : event.data);
            } catch (e) { // Not a message of the server : nothing can be done with it.
                console.error('Unable to read a message of the server', e?.message || e);
                // Inside the channel a message which can not be opened is one of nobody : the ones after it can not
                // be opened either, a new connection starts.
                if (sealing) ws.close();
                return;
            }
            if (serverResp.type === EWSObjectType.CONNECTED && serverResp.response?.connected) {
                // Inside the channel the server proves that it knows the sync token : nothing is said to a server
                // which does not.
                if (this.secureSession) {
                    const expected = proofOf(this.config.syncToken, SERVER_PROOF, this.secureSession.exported);
                    if (!isSameProof(serverResp.response?.syncProof, expected)) {
                        cleanWS(ws);
                        const message = 'The server did not prove that it knows the sync token : nothing was sent to it. A server of an older version of API Maker does not (update it, or take the localClient.js it wrote), else something stands between this computer and the server.';
                        if (this.testMode) {
                            console.error(`${this.orangeStart}✖ ${message}${this.colorEnd}`);
                            this.testMode.finished = true;
                            await this.shutdownAndExit(2);
                            return;
                        }
                        this.emit({
                            type: 'error',
                            message,
                            fatal: true,
                        }, `❌ ${message}`);
                        await this.shutdownAndExit(1);
                        return;
                    }
                    this.serverProved = true;
                }
                // A run which syncs nothing needs no registration : the server answers the socket which asked.
                if (this.testMode && !this.testMode.sync) {
                    this.sendRunTestCases();
                    return;
                }
                sendRegisterEvent();
            }
            else if (serverResp.type === EWSObjectType.REGISTER) {
                if (serverResp?.response?.validOnEvents?.length) {
                    for (const validEvent of serverResp.response.validOnEvents) {
                        registeredEvents.push(validEvent);
                        if (validEvent.eventType === 'LOCAL_CLIENT_SYNC_EVENTS' && validEvent.wsClientId) this.clientId = validEvent.wsClientId;
                    }
                    if (this.testMode) {
                        if (this.testMode.sync) {
                            // Here, not when the process starts : the enums the categories are made of are declared at
                            // the end of this file, after the line which starts the local client.
                            this.syncCategories = this.getSyncCategories();
                            this.removeEmptyDirsSync(path.join(this.appRoot, this.C.src));
                            this.loadSyncState();
                            this.testMode.syncAsked = true;
                            this.syncAllDataWithServer();
                        } else this.sendRunTestCases();
                        return;
                    }
                    this.emit({
                        type: 'connected',
                        encrypted: this.serverProved,
                    }, `✅ Connected to server via WS${this.serverProved ? ' (encrypted, the server proved the sync token)' : ''}`);
                    if (!this.watcher) await this.startWatch();
                    this.syncAllDataWithServer();
                } else {
                    const errorMessage = serverResp.response?.invalidOnEvents?.[0]?.errors?.[0]?.message || 'Error while connecting to WS server.';
                    // The server refused this folder (too many local clients of the account) : the run goes on with
                    // what the server has.
                    if (this.testMode) {
                        this.testMode.sync = false;
                        this.warn('test-run-not-synced', `${errorMessage} This folder is not synced : ${this.testMode.words.run} with what the server has.`);
                        this.sendRunTestCases();
                        return;
                    }
                    this.emit({
                        type: 'error',
                        message: errorMessage,
                        fatal: true,
                    }, `❌ ${errorMessage}`);
                    await this.shutdownAndExit(1);
                }
            } else this.queueServerMessage(serverResp);
        };

        this.ws.onclose = (event) => {
            cleanWS(ws);
            if (this.testMode) {
                this.testRunConnectionLost();
                return;
            }
            // The session of the channel is over : the next connection starts a new one (it always does).
            this.retryConnection('closed', event?.code === SESSION_OVER ? 'Connection closed : the encrypted session is over, a new one starts.' : 'Connection closed.');
        };

        this.ws.onerror = () => {
            cleanWS(ws);
            if (this.testMode) {
                this.testRunConnectionLost();
                return;
            }
            this.retryConnection('error');
        };
    }

    /** The socket of a test run went away before the end : the run on the server stops by itself, this process reports it. */
    testRunConnectionLost() {
        if (this.testMode.finished || this.shuttingDown) return;
        this.testMode.finished = true;
        console.error(`${this.orangeStart}✖ The connection to the server closed before the run finished. Check the server, the sync token and the WebSocket URL of local-client.config.js.${this.colorEnd}`);
        this.shutdownAndExit(2).then();
    }

    /**
     * One message after the other, in the order the server sent them. Otherwise a full sync could run into the files an
     * update of the server is writing, or an older full sync could undo an update which came after it.
     */
    queueServerMessage(serverResp: IWSResponse) {
        this.serverMessages = this.serverMessages
            .then(() => this.processReceivedEvent(serverResp))
            .catch(e => console.error('Unable to process the message of the server', e));
    }

    syncAllDataWithServer() {
        this.sendToServer({
            objType: EWSObjectType.LC_DATA_REQ_RES,
            localClientWSReqRes: {
                eventType: ELocalClientSubEventType.LC_SEND_ALL_DATA,
            },
        });
    }

    syncAllDataWithServerDebounce = this.debounce(this.syncAllDataWithServer);

    async processReceivedEvent(serverResp: IWSResponse) {
        const eventType = serverResp.response?.eventType;
        if (this.EL && eventType !== ELocalClientSubEventType.LC_SEND_ALL_DATA) console.log(serverResp);
        if (serverResp.type === EWSObjectType.LC_DATA_REQ_RES) {
            if (this.testMode && (eventType === ELocalClientSubEventType.LC_TEST_RUN_PROGRESS || eventType === ELocalClientSubEventType.LC_TEST_RUN_FINISHED)) {
                await this.onTestRunMessage(serverResp);
                return;
            }
            if (eventType === ELocalClientSubEventType.LC_SECURITY_SCANNED) {
                if (this.testMode?.security && !this.testMode.finished) await this.onSecurityScanned(serverResp);
                return;
            }
            if (eventType === ELocalClientSubEventType.LC_SECURITY_STATE) {
                this.onSecurityState(serverResp.response.eventData);
                return;
            }
            // Before the errors below : they are the errors of the change it answers, & the rest of that change still went through.
            if (eventType === ELocalClientSubEventType.LC_LOCAL_CHANGES_APPLIED) {
                await this.onLocalChangesApplied(serverResp);
                return;
            }
            if (eventType === ELocalClientSubEventType.LC_LOCAL_CLIENTS) {
                this.onLocalClients(serverResp.response.eventData?.clients);
                return;
            }

            // The sync a run of the test cases asked for was refused (an account with no git repository) : the run
            // can not be the code of this folder, it does not start.
            if (serverResp.errors?.length && this.testMode?.sync && this.testMode.syncAsked && !this.testMode.synced) {
                await this.onTestRunSyncRefused(serverResp.errors);
                return;
            }
            if (serverResp.errors?.length) {
                console.error(serverResp.errors);
                for (const error of serverResp.errors) {
                    this.emit({
                        type: 'error',
                        message: error?.message || JSON.stringify(error),
                    });
                }
                return;
            }

            if (eventType === ELocalClientSubEventType.LC_SEND_ALL_DATA) {
                const startedAt = Date.now();
                // A full sync the server sends after a change (an item renamed or deleted, a git pull) says who made it.
                const origin: IChangeOrigin = serverResp.response.syncMeta?.origin;
                if (!this.eventsMode) console.log(`✅ Full Sync : [${this.getCurrentTime()}]${origin ? ` ← ${this.describeOrigin(origin)}` : ''}`);
                this.fullSyncCounter++;

                // Close existing watcher before removing the src tree so chokidar can be re-initialized cleanly
                try {
                    if (this.watcher) {
                        await this.watcher.close();
                        this.watcher = null;
                    }
                } catch (e) {
                    console.warn('Error closing watcher before full sync', e);
                }

                let summary: IFullSyncSummary;
                try {
                    const syncMeta: ILocalClientSyncMeta = serverResp.response.syncMeta;
                    this.serverSupportsMerge = !!syncMeta?.mergeVersion;
                    if (this.serverSupportsMerge) summary = await this.performMergeSync(serverResp.response.eventData, syncMeta);
                    else summary = await this.performFullSync(serverResp); // An older server : its data wins, as it always did.
                } catch (e) {
                    console.error('Full sync failed', e);
                    this.emit({
                        type: 'error',
                        message: `Full sync failed : ${e?.message || e}`,
                    });
                }
                if (summary) {
                    this.emit({
                        type: 'full-sync',
                        ...summary,
                        ...(origin ? { origin } : {}),
                        durationMs: Date.now() - startedAt,
                    });
                }
                // A run of the test cases watches nothing : it starts once the server has what was sent.
                if (this.testMode) {
                    if (this.testMode.sync && !this.testMode.finished && !this.testMode.synced) {
                        this.testMode.synced = true;
                        await this.onTestRunSynced(summary);
                    }
                    return;
                }

                // Restart watcher so it picks up the recreated files/directories
                try {
                    await this.startWatch();
                } catch (e) {
                    console.error('Failed to restart watcher after full sync', e);
                }
            } else if (eventType === ELocalClientSubEventType.LC_DATA_MODIFIED_IN_DATABASE) {
                const resp: ILCDataModifiedResponse = serverResp.response.eventData;
                await this.writeServerChangesToDisk(resp.data, resp.modelName, resp.method, resp.origin, !!resp.exact);
            }
        }
    }

    /**
     * Two way merge of the "src" folder with all the data of the server, see "local_client_utils/sync-merge.ts" for how
     * it is decided. Here the plan is carried out : the files which will be replaced are backed up, the changes of the
     * server are written, and then the items which changed locally are sent to the server, so they carry both sides.
     */
    async performMergeSync(repoFiles: IRepoFiles, syncMeta: ILocalClientSyncMeta): Promise<IFullSyncSummary> {
        const clockOffsetMs = syncMeta.serverTime ? syncMeta.serverTime - Date.now() : 0;
        const serverFiles = this.getSyncFilesOfServer(repoFiles);
        const localFiles = await this.readLocalSyncFiles();
        const isFirstSync = !this.syncState.base;

        // "npm run test -- --push" : the folder wins. A folder which never synced (the clone of a CI job) takes every
        // file the server has too as last synced as the server has it : what differs is a change of the folder, sent ;
        // what only the server has is written here, and nothing is deleted on the server.
        let base = this.syncState.base;
        if (!base && this.testMode?.args.push) {
            base = new Map();
            for (const [relPath, file] of serverFiles) if (localFiles.states.has(relPath)) base.set(relPath, file.state.hash);
        }
        const plan = planFullSync({
            local: localFiles.states,
            server: new Map([...serverFiles].map(([relPath, file]) => [relPath, file.state])),
            base,
            pushed: this.syncState.pushed,
            unsaved: this.syncState.unsaved,
            clockOffsetMs,
            categories: this.syncCategories,
            maxUnitDeletions: this.maxUnitDeletions,
        });

        let backupFolder: string;
        if (plan.backupLocal.length || plan.backupServer.length) {
            backupFolder = this.getNewBackupFolder();
            for (const relPath of plan.backupLocal) await this.backupFile(backupFolder, 'local', relPath, await fs.promises.readFile(this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath)));
            for (const relPath of plan.backupServer) await this.backupFile(backupFolder, 'server', relPath, Buffer.from(serverFiles.get(relPath).file.content, 'base64'));
        }

        for (const relPath of plan.deleteLocal) {
            const absPath = this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath);
            if (this.fsExistsSync(absPath)) await this.fsRemoveFile(absPath);
            if (this.EL) console.log(`✓ Remove : [${this.getCurrentTime()}] : ${relPath}`);
        }

        const filesToWrite: IRepoFiles = {};
        for (const relPath of plan.writeLocal) filesToWrite[this.getRepoKey(relPath)] = serverFiles.get(relPath).file;
        await this.writeMemfsJsonToDisk(filesToWrite, this.appRoot);
        this.removeEmptyDirsSync(path.join(this.appRoot, this.C.src));

        // Before anything is sent : the answers of the server update the state further (see "onLocalChangesApplied").
        this.syncState.base = plan.base;
        this.syncState.pushed = new Map();
        this.forgetSettledItems(plan);
        this.saveSyncState();

        await this.sendUnitsToServer(plan.pushUnits);
        this.deleteUnitsOnServer(plan.deleteUnits);
        this.printSyncPlan(plan, backupFolder, isFirstSync);

        return {
            isFirstSync,
            merge: true,
            written: plan.writeLocal.length,
            removed: plan.deleteLocal.length,
            sent: plan.pushUnits,
            deleted: plan.deleteUnits,
            restored: plan.restoredUnits,
            conflicts: plan.conflicts.map(conflict => ({
                unit: conflict.unit,
                winner: conflict.winner,
                isWinnerNewer: conflict.isWinnerNewer,
            })),
            backupPath: backupFolder ? this.toRelPath(path.relative(this.appRoot, backupFolder)) : undefined,
        };
    }

    /**
     * The server writes the items the browser, a git pull or another local client of the account saved ("origin" says
     * who). Its version wins, as it always did, but a local change it would overwrite, which the server never got
     * (typed in while the item was being saved elsewhere), is backed up first. With "exact" the folders of the items
     * come whole : a file of one of them the server has no more, which was not changed here since the last sync, is
     * taken away (a file deleted on another computer), one which was changed here stays and is sent with the folder.
     */
    async writeServerChangesToDisk(repoFiles: IRepoFiles, modelName?: string, method?: string, origin?: IChangeOrigin, exact = false) {
        const incoming: Map<string, string> = new Map();
        const local: Map<string, string> = new Map();
        for (const [relPath, file] of this.getSyncFilesOfServer(repoFiles)) {
            incoming.set(relPath, file.state.hash);
            try {
                local.set(relPath, hashContent(await fs.promises.readFile(this.getAbsPath(relPath))));
            } catch (e) { // Not there locally, nothing to lose.
            }
        }

        const receivedUnits = await this.getUnitsReceivedByServer(incoming.keys());
        const overwritten = getLocalChangesOverwrittenByServer(incoming, local, this.syncState.base, this.syncCategories, receivedUnits);
        let backupFolder: string;
        if (overwritten.length) {
            backupFolder = this.getNewBackupFolder();
            for (const relPath of overwritten) await this.backupFile(backupFolder, 'local', relPath, await fs.promises.readFile(this.getAbsPath(relPath)));
            this.warn('overwritten-by-server', `Changed on the server while it was also changed locally, the server version is taken : ${overwritten.join(', ')}. The local version is saved in "${path.relative(this.appRoot, backupFolder)}".`, overwritten);
        }

        const units = this.getUnitsOfPaths(incoming.keys());
        const removed = exact ? await this.removeFilesGoneFromUnits(units, incoming) : [];
        removed.push(...await this.removeFilesGoneFromReport(incoming));
        const written = await this.writeMemfsJsonToDisk(repoFiles, this.appRoot);
        if (removed.length) this.removeEmptyDirsSync(path.join(this.appRoot, this.C.src));

        // Both sides are the same now.
        if (this.syncState.base) {
            for (const [relPath, hash] of incoming) this.syncState.base.set(relPath, hash);
            for (const relPath of removed) this.syncState.base.delete(relPath);
            this.saveSyncStateSoon();
        }

        this.emit({
            type: 'receive',
            modelName,
            method,
            units,
            files: incoming.size,
            written,
            removedFiles: removed,
            ...(origin ? { origin } : {}),
            overwritten,
            backupPath: backupFolder ? this.toRelPath(path.relative(this.appRoot, backupFolder)) : undefined,
        }, this.eventsMode ? undefined : this.receivedLines(units, incoming.size, written, removed, origin));
    }

    /**
     * The files of the folders of these items which the server has no more : the ones which were not changed here
     * since they were last the same on both sides are removed ; the others stay (changed here, they are sent with
     * their folder).
     */
    async removeFilesGoneFromUnits(units: IUnitRef[], incoming: Map<string, string>): Promise<string[]> {
        const removed: string[] = [];
        if (!this.syncState?.base) return removed; // Nothing known of what the server had : nothing is taken away.
        // The folders of these items only : the rest of the folder is not read for a change of a few items.
        const localFiles = await this.readLocalSyncFiles(units.filter(unit => this.syncCategories.mergeable.has(unit.category)).map(unit => unit.unitPath));
        for (const unit of units) {
            if (!this.syncCategories.mergeable.has(unit.category)) continue;
            for (const [relPath, state] of localFiles.states) {
                if (!relPath.startsWith(`${unit.unitPath}/`) || incoming.has(relPath)) continue;
                const base = this.syncState.base.get(relPath);
                if (base === undefined || base !== state.hash) continue; // New here, or changed here : kept.
                await this.fsRemoveFile(this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath));
                removed.push(relPath);
            }
        }
        return removed;
    }

    /**
     * The security report is written by the server only, whole : a finding which is fixed is a file it does not send any
     * more. A file somebody put there, or changed since, stays.
     */
    async removeFilesGoneFromReport(incoming: Map<string, string>): Promise<string[]> {
        const folder = `${this.C.src}/${this.C.securityReport}`;
        if (![...incoming.keys()].some(relPath => relPath.startsWith(`${folder}/`))) return [];
        const removed: string[] = [];
        const localFiles = await this.readLocalSyncFiles([folder]);
        for (const [relPath, state] of localFiles.states) {
            if (incoming.has(relPath) || this.syncState?.base?.get(relPath) !== state.hash) continue;
            await this.fsRemoveFile(this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath));
            removed.push(relPath);
        }
        return removed;
    }

    /** What is printed of a change the server sent : one line for each item, who made the change, what went. */
    receivedLines(units: IUnitRef[], files: number, written: number, removed: string[], origin?: IChangeOrigin): string {
        const time = this.getCurrentTime();
        const from = ` ← ${this.describeOrigin(origin)}`;
        const lines: string[] = [];
        if (!units.length) lines.push(`✓ Receive : [${time}] : ${files} file(s), ${written} written${from}`);
        // A change which only took files away is said by its removals.
        if (written || !removed.length) for (const unit of units) lines.push(`✓ Receive : [${time}] : ${unit.unitPath}${written ? '' : ' (no change)'}${from}`);
        for (const relPath of removed) lines.push(`✓ Remove : [${time}] : ${relPath}${from}`);
        return lines.join('\n');
    }

    /** Who made a change, as the lines of the terminal say it. */
    describeOrigin(origin?: IChangeOrigin): string {
        switch (origin?.kind) {
        case 'panel':
            return origin.name ? `the admin panel (${origin.name})` : 'the admin panel';
        case 'local-client':
            return `the local client of ${this.describeClient(origin)}`;
        case 'git-pull':
            return 'a git pull';
        case 'git-revert':
            return 'a revert of the Git page';
        default:
            return 'the server';
        }
    }

    /** A local client, as the lines say it : "Jane (jane@laptop, shop-api)", "jane@laptop (shop-api)". */
    describeClient(client: ILocalClientSaid): string {
        const machine = client.user && client.host ? `${client.user}@${client.host}` : (client.host || client.user || 'another computer');
        const where = [client.name ? machine : '', client.folder].filter(Boolean).join(', ');
        return `${client.name || machine}${where ? ` (${where})` : ''}`;
    }

    /**
     * The server says who syncs the account : this local client and the others with the same sync token. The first
     * time the others are listed, then who comes and who goes.
     */
    onLocalClients(clients: ILocalClientInfo[]) {
        if (!Array.isArray(clients)) return;
        const before = this.localClients;
        this.localClients = clients;
        const others = clients.filter(client => client.id !== this.clientId);
        const known = new Set((before || []).map(client => client.id));
        const now = new Set(clients.map(client => client.id));
        const joined = before ? others.filter(client => !known.has(client.id)) : others;
        const left = (before || []).filter(client => client.id !== this.clientId && !now.has(client.id));
        const count = `${clients.length} local client${clients.length === 1 ? '' : 's'} ${clients.length === 1 ? 'syncs' : 'sync'} this account`;
        const time = this.getCurrentTime();
        const lines: string[] = [];
        if (!before && others.length) lines.push(`👥 Local clients : [${time}] : ${count} : ${others.map(client => this.describeClient(client)).join(', ')} and this one`);
        else if (before) {
            for (const client of joined) lines.push(`👥 Joined : [${time}] : ${this.describeClient(client)}${client.mode === 'test' || client.mode === 'security' ? ` (npm run ${client.mode})` : ''} · ${count}`);
            for (const client of left) lines.push(`👥 Left : [${time}] : ${this.describeClient(client)} · ${count}`);
        }
        this.emit({
            type: 'clients',
            you: this.clientId,
            clients,
            joined: before ? joined : [],
            left,
        }, this.eventsMode || this.testMode || !lines.length ? undefined : lines.join('\n'));
    }

    /** The items the files belong to, each once, in the order of the files. */
    getUnitsOfPaths(relPaths: Iterable<string>): IUnitRef[] {
        const units: Map<string, IUnitRef> = new Map();
        for (const relPath of relPaths) {
            const unit = getUnitOfPath(relPath, this.syncCategories);
            if (unit && !units.has(unit.unitPath)) units.set(unit.unitPath, unit);
        }
        return [...units.values()];
    }

    /**
     * Items of these files whose folder on the disk is exactly what the server confirmed receiving (see
     * "onLocalChangesApplied"). Their local change is not lost when the server overwrites them : the server has it.
     */
    async getUnitsReceivedByServer(relPaths: Iterable<string>): Promise<Set<string>> {
        const unitPaths: Set<string> = new Set();
        for (const relPath of relPaths) {
            const unitPath = getUnitOfPath(relPath, this.syncCategories)?.unitPath;
            if (unitPath && this.syncState.pushed.has(unitPath)) unitPaths.add(unitPath);
        }

        const received: Set<string> = new Set();
        for (const unitPath of unitPaths) {
            try {
                const files = await this.serializeFolderWithBinary(this.getAbsPath(unitPath), this.getRepoKey(unitPath));
                if (this.getUnitHashOfFiles(files) === this.syncState.pushed.get(unitPath)) received.add(unitPath);
            } catch (e) { // The folder is gone.
            }
        }
        return received;
    }

    /**
     * Files of the data of the server the local client keeps : "src" & "tsconfig.json", by their path from the root.
     * A file the local client never reads from the disk ("isIgnoredPath" : "public/.well-known/…" of an SSR website)
     * is left out too, or it would look deleted locally on every sync.
     */
    getSyncFilesOfServer(repoFiles: IRepoFiles): Map<string, IServerSyncFile> {
        const files: Map<string, IServerSyncFile> = new Map();
        for (const [repoKey, file] of Object.entries(repoFiles || {})) {
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (!relPath || isIgnoredPath(relPath)) continue;
            files.set(relPath, {
                file,
                state: {
                    hash: hashContent(Buffer.from(file.content, 'base64')),
                    updatedAt: file.updatedAt,
                },
            });
        }
        return files;
    }

    /**
     * Same files on the disk. "diskPaths" keeps the names as the disk spells them, the keys are normalized like the ones of
     * the server. "folders" : the files of these folders only ("src/custom_apis/Orders"), else every file of "src" and
     * tsconfig.json.
     */
    async readLocalSyncFiles(folders?: string[]): Promise<ILocalSyncFiles> {
        const localFiles: ILocalSyncFiles = {
            states: new Map(),
            diskPaths: new Map(),
        };
        const relPaths: string[] = [];

        const walk = async (absDir: string, relDir: string) => {
            let entries: Dirent[] = [];
            try {
                entries = await fs.promises.readdir(absDir, { withFileTypes: true });
            } catch (e) {
                return;
            }
            for (const entry of entries) {
                if (isIgnoredName(entry.name)) continue;
                const relPath = `${relDir}/${entry.name}`;
                if (entry.isDirectory()) await walk(path.join(absDir, entry.name), relPath);
                else if (entry.isFile()) relPaths.push(relPath);
            }
        };
        if (folders) {
            for (const folder of folders) await walk(this.getAbsPath(folder), folder);
        } else {
            await walk(path.join(this.appRoot, this.C.src), this.C.src);
            if (this.fsExistsSync(path.join(this.appRoot, this.C.tsConfigJson))) relPaths.push(this.C.tsConfigJson);
        }

        const BATCH_SIZE = 200;
        for (let i = 0; i < relPaths.length; i += BATCH_SIZE) {
            await Promise.all(relPaths.slice(i, i + BATCH_SIZE).map(async (relPath) => {
                const absPath = this.getAbsPath(relPath);
                try {
                    const [content, stats] = await Promise.all([fs.promises.readFile(absPath), fs.promises.stat(absPath)]);
                    const key = relPath.normalize('NFC');
                    localFiles.states.set(key, {
                        hash: hashContent(content),
                        mtimeMs: stats.mtimeMs,
                    });
                    localFiles.diskPaths.set(key, relPath);
                } catch (e) { // Removed while it was being read.
                }
            }));
        }
        return localFiles;
    }

    /**
     * "/repo/src/Custom APIs/Hello/Hello.ts" → "src/Custom APIs/Hello/Hello.ts". Null for the files the local client does
     * not keep, and for a path which would leave the folder (see "isSafeRelPath").
     */
    getRelPathOfRepoKey(repoKey: string): string {
        const prefix = `/${this.C.repo}/`;
        if (!repoKey.startsWith(prefix)) return null;
        const relPath = repoKey.slice(prefix.length).normalize('NFC');
        return this.isSafeRelPath(relPath) ? relPath : null;
    }

    /**
     * Whether a path the server names is one of a file the local client keeps, inside its folder : "tsconfig.json", or
     * a file of "src" none of whose parts is empty, "." or "..", a backslash or a control character (or a colon on
     * Windows : a drive, a stream), and which stays inside the folder once resolved. Whatever the server says, nothing
     * is written outside the folder.
     */
    isSafeRelPath(relPath: string): boolean {
        if (relPath !== this.C.tsConfigJson && !relPath.startsWith(`${this.C.src}/`)) return false;
        const parts = relPath.split('/');
        const forbidden = process.platform === 'win32' ? /[\\:\x00-\x1f]/ : /[\\\x00-\x1f]/;
        if (parts.some(part => !part || part === '.' || part === '..' || forbidden.test(part))) return false;
        const root = path.resolve(this.appRoot);
        return path.resolve(root, ...parts).startsWith(root + path.sep);
    }

    getRepoKey(relPath: string): string {
        return `/${this.C.repo}/${relPath}`;
    }

    getAbsPath(relPath: string): string {
        return path.join(this.appRoot, ...relPath.split('/'));
    }

    /** Path from the root of the local client, the way the merge & the server spell it : "/" & normalized unicode. */
    toRelPath(filePath: string): string {
        return filePath.split(path.sep).join('/').normalize('NFC');
    }

    getUnitHashOfFiles(repoFiles: IRepoFiles): string {
        const fileHashes: Map<string, string> = new Map();
        for (const [repoKey, file] of Object.entries(repoFiles)) {
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (relPath) fileHashes.set(relPath, hashContent(Buffer.from(file.content, 'base64')));
        }
        return hashUnit(fileHashes);
    }

    /**
     * Sends the folders of items of one category. The hash of every item sent is kept until the server answers, see
     * "onLocalChangesApplied". "shouldReplaceAllItemsOfCategory" is always false : deletions go by "deleteUnitsOnServer".
     */
    sendChangedFoldersToServer(category: string, folderChangedObj: IRepoFiles, unitHashes: Map<string, string>) {
        const requestId = crypto.randomUUID();
        if (unitHashes.size && this.serverSupportsMerge) { // An older server never answers.
            const fileHashes: Map<string, string> = new Map();
            for (const [repoKey, file] of Object.entries(folderChangedObj)) {
                const relPath = this.getRelPathOfRepoKey(repoKey);
                if (relPath) fileHashes.set(relPath, hashContent(Buffer.from(file.content, 'base64')));
            }
            this.pendingChanges.set(requestId, {
                isDeletion: false,
                unitHashes,
                fileHashes,
            });
            // Until the server says it saved them, the disk is the only place which has them.
            for (const unitPath of unitHashes.keys()) this.syncState?.unsaved.set(unitPath, '');
            this.saveSyncStateSoon();
        }

        this.sendToServer({
            objType: EWSObjectType.LC_DATA_REQ_RES,
            localClientWSReqRes: {
                eventType: ELocalClientSubEventType.LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM,
                folderChangedOnLocalSystem: folderChangedObj,
                category,
                shouldReplaceAllItemsOfCategory: false,
                requestId,
                foldersOnDisk: this.getFoldersOnDisk(category),
            },
        });
    }

    /**
     * The folders of the items of a category which are on the disk now : the server tells a renamed folder (its old one is
     * gone) from a copied one (both are there) by them.
     */
    getFoldersOnDisk(category: string): string[] {
        try {
            return fs.readdirSync(path.join(this.appRoot, this.C.src, category), { withFileTypes: true })
                .filter(entry => entry.isDirectory() && !isIgnoredName(entry.name))
                .map(entry => entry.name.normalize('NFC'));
        } catch (e) { // No such category any more.
            return [];
        }
    }

    /** Items the full sync found changed locally, one message per category, the way the server saves them. */
    async sendUnitsToServer(units: IUnitRef[]) {
        for (const [category, unitsOfCategory] of this.groupUnitsByCategory(units)) {
            const folderChangedObj: IRepoFiles = {};
            const unitHashes: Map<string, string> = new Map();
            for (const unit of unitsOfCategory) {
                const files = await this.serializeFolderWithBinary(this.getAbsPath(unit.unitPath), this.getRepoKey(unit.unitPath));
                Object.assign(folderChangedObj, files);
                unitHashes.set(unit.unitPath, this.getUnitHashOfFiles(files));
            }
            this.sendChangedFoldersToServer(category, folderChangedObj, unitHashes);
        }
    }

    deleteUnitsOnServer(units: IUnitRef[]) {
        for (const [category, unitsOfCategory] of this.groupUnitsByCategory(units)) {
            const requestId = crypto.randomUUID();
            this.pendingChanges.set(requestId, {
                isDeletion: true,
                unitHashes: new Map(unitsOfCategory.map(unit => [unit.unitPath, ''])),
                fileHashes: new Map(),
            });
            this.emit({
                type: 'delete',
                category,
                unitPaths: unitsOfCategory.map(unit => unit.unitPath),
            });
            this.sendToServer({
                objType: EWSObjectType.LC_DATA_REQ_RES,
                localClientWSReqRes: {
                    eventType: ELocalClientSubEventType.LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM,
                    category,
                    deletedFolders: unitsOfCategory.map(unit => this.getRepoKey(unit.unitPath)),
                    requestId,
                    foldersOnDisk: this.getFoldersOnDisk(category),
                },
            });
        }
    }

    groupUnitsByCategory(units: IUnitRef[]): Map<string, IUnitRef[]> {
        const unitsByCategory: Map<string, IUnitRef[]> = new Map();
        for (const unit of units) {
            if (!unitsByCategory.has(unit.category)) unitsByCategory.set(unit.category, []);
            unitsByCategory.get(unit.category).push(unit);
        }
        return unitsByCategory;
    }

    /**
     * The server answered a change this local client sent. An item it saved is remembered with what was sent : the next
     * full sync takes the version of the server for it without treating it as a conflict (the server may have tidied it,
     * trimmed the code, written the yaml its own way). A save which failed is only printed, the next full sync sends it
     * again. An item it deleted leaves the base, and so does an item it refused to delete : with the base kept, every
     * full sync would ask for the deletion again, whereas the server sends all its data after a refusal so the item
     * comes back to the disk (the way "restoredUnits" of the plan does it).
     */
    async onLocalChangesApplied(serverResp: IWSResponse) {
        const errors = (serverResp.errors || []).map(error => error?.message || JSON.stringify(error));
        if (!this.eventsMode) for (const error of errors) console.log(`${this.orangeStart}✗ Not applied on server : ${error}${this.colorEnd}`);

        const applied: ILocalClientChangesApplied = serverResp.response?.eventData || <any>{};
        const pendingChange = this.pendingChanges.get(applied.requestId);
        if (!pendingChange) {
            // An answer to a change which was not followed up (an older server) : only its errors matter.
            if (errors.length) {
                this.emit({
                    type: 'applied',
                    requestId: applied.requestId || '',
                    category: applied.category || '',
                    isDeletion: false,
                    applied: [],
                    failed: applied.failedFolders || [],
                    isFailed: !!applied.isFailed,
                    errors,
                });
            }
            return;
        }
        this.pendingChanges.delete(applied.requestId);
        const failedFolders = new Set(applied.failedFolders || []);
        const errorsOfFolder = new Map((applied.failures || []).map(failure => [failure.folder, failure.errors || []]));
        const appliedUnitPaths: string[] = [];
        const failedUnitPaths: string[] = [];
        let isNewItemSaved = false;
        for (const [unitPath, unitHash] of pendingChange.unitHashes) {
            const isFailed = applied.isFailed || failedFolders.has(unitPath);
            (isFailed ? failedUnitPaths : appliedUnitPaths).push(unitPath);
            if (this.testMode) this.testMode.notApplied = [...this.testMode.notApplied.filter(kept => kept !== unitPath), ...(isFailed ? [unitPath] : [])];
            if (pendingChange.isDeletion) {
                this.syncState.unsaved.delete(unitPath);
                if (!this.syncState.base) continue;
                for (const relPath of [...this.syncState.base.keys()]) {
                    if (relPath.startsWith(`${unitPath}/`)) this.syncState.base.delete(relPath);
                }
            } else if (isFailed) {
                this.syncState.pushed.delete(unitPath);
                this.syncState.unsaved.set(unitPath, (errorsOfFolder.get(unitPath) || errors).join(' ; ') || 'The server did not save it.');
            } else {
                isNewItemSaved ||= !this.isKnownItem(unitPath);
                this.syncState.pushed.set(unitPath, unitHash);
                this.syncState.unsaved.delete(unitPath);
            }
        }
        if (!pendingChange.isDeletion) {
            try {
                await this.takeWhatTheServerWrote(applied, pendingChange, appliedUnitPaths);
            } catch (e) { // The folder is as it was : the next sync brings the version of the server.
                console.error('Unable to write what the server made of a change', e);
            }
        }
        for (const unitPath of pendingChange.unitHashes.keys()) this.unusedSettings.delete(unitPath);
        for (const { folder, message } of applied.warnings || []) {
            this.unusedSettings.set(folder, [...(this.unusedSettings.get(folder) || []), message]);
            this.warn('not-used', `${folder} : ${message}`, [folder]);
        }
        this.writeRefusedItems();
        this.saveSyncStateSoon();
        const time = this.getCurrentTime();
        const lines = [
            ...appliedUnitPaths.map(unitPath => `✓ ${pendingChange.isDeletion ? 'Deleted' : 'Saved'} on server : [${time}] : ${unitPath}`),
            ...failedUnitPaths.map(unitPath => `${this.orangeStart}✗ Not ${pendingChange.isDeletion ? 'deleted' : 'saved'} on server : [${time}] : ${unitPath}${this.colorEnd}`),
        ];
        this.emit({
            type: 'applied',
            requestId: applied.requestId,
            category: applied.category || '',
            isDeletion: pendingChange.isDeletion,
            applied: appliedUnitPaths,
            failed: failedUnitPaths,
            isFailed: !!applied.isFailed,
            errors,
        }, this.eventsMode || this.testMode || !lines.length ? undefined : lines.join('\n'));
        if (isNewItemSaved) await this.sendRefusedItemsAgain();
        // A run of the test cases waits for the items its sync sent.
        if (this.testMode?.waitingForSync && !this.pendingChanges.size) this.startTestRunAfterSync();
    }

    /**
     * What the server made of the items it saved, in the files of the person : the "guid" of a new one, a new one for a copy
     * ("written"), and the folder it is kept in when that is another one ("moved"). A file is written only while it still
     * holds what was sent : what was typed in meanwhile stays, and is sent with its own save.
     */
    async takeWhatTheServerWrote(applied: ILocalClientChangesApplied, sent: IPendingChange, savedUnitPaths: string[]) {
        const saved = new Set(savedUnitPaths);
        const written: Map<string, IRepoFile> = new Map();
        for (const [repoKey, file] of Object.entries(applied.written || {})) {
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (relPath && !isIgnoredPath(relPath)) written.set(relPath, file);
        }
        const isAsSent = async (relPath: string): Promise<boolean> => {
            try {
                return hashContent(await fs.promises.readFile(this.getAbsPath(relPath))) === sent.fileHashes.get(relPath);
            } catch (e) { // Gone meanwhile.
                return false;
            }
        };

        for (const [from, to] of Object.entries(applied.moved || {})) {
            if (!saved.has(from) || !this.isSafeRelPath(`${to}/_`)) continue;
            const files: Map<string, IRepoFile> = new Map([...written].filter(([relPath]) => relPath.startsWith(`${to}/`)));
            for (const relPath of files.keys()) written.delete(relPath);
            const local = await this.readLocalSyncFiles([from]);
            const ofFolder = [...sent.fileHashes].filter(([relPath]) => relPath.startsWith(`${from}/`));
            const isWhole = local.states.size === ofFolder.length && ofFolder.every(([relPath, hash]) => local.states.get(relPath)?.hash === hash);
            // Another item has the folder already, or something changed meanwhile : the next sync sorts it out.
            const isTaken = this.getFoldersOnDisk(from.split('/')[1]).includes(to.split('/').pop());
            if (!files.size || !isWhole || isTaken) continue;
            for (const relPath of local.states.keys()) await this.fsRemoveFile(this.getAbsPath(local.diskPaths.get(relPath) || relPath));
            this.removeEmptyDirsSync(this.getAbsPath(from));
            await this.writeMemfsJsonToDisk(Object.fromEntries([...files].map(([relPath, file]) => [this.getRepoKey(relPath), file])), this.appRoot);
            this.syncState.pushed.delete(from);
            if (this.syncState.base) {
                for (const relPath of [...this.syncState.base.keys()]) if (relPath.startsWith(`${from}/`)) this.syncState.base.delete(relPath);
                for (const [relPath, file] of files) this.syncState.base.set(relPath, hashContent(Buffer.from(file.content, 'base64')));
            }
            if (!this.eventsMode && !this.testMode) console.log(`✓ Moved : [${this.getCurrentTime()}] : ${from} → ${to} (its name on the server)`);
        }

        const changedUnits: Set<string> = new Set();
        for (const [relPath, file] of written) {
            const unitPath = getUnitOfPath(relPath, this.syncCategories)?.unitPath;
            if (!unitPath || !saved.has(unitPath) || !await isAsSent(relPath)) continue;
            await this.writeMemfsJsonToDisk({ [this.getRepoKey(relPath)]: file }, this.appRoot);
            sent.fileHashes.set(relPath, hashContent(Buffer.from(file.content, 'base64')));
            changedUnits.add(unitPath);
        }
        for (const unitPath of changedUnits) {
            this.syncState.pushed.set(unitPath, hashUnit(new Map([...sent.fileHashes].filter(([relPath]) => relPath.startsWith(`${unitPath}/`)))));
        }
    }

    // <editor-fold desc="Items the server did not save">

    /** After a full sync : the items it sends again stay noted until the server says it saved them, the others are settled. */
    forgetSettledItems(plan: ISyncPlan) {
        const sent = new Set(plan.pushUnits.map(unit => unit.unitPath));
        for (const unitPath of [...this.syncState.unsaved.keys()]) if (!sent.has(unitPath)) this.syncState.unsaved.delete(unitPath);
        this.unusedSettings.clear();
        this.writeRefusedItems();
    }

    getErrorsPath(): string {
        return path.join(this.appRoot, this.C.localClientDir, this.C.errorsFile);
    }

    /**
     * ".local-client/errors.md" : the items the server refused, with what it said, and what it did not use of the ones it
     * saved. A coding agent never sees the terminal "npm run start" runs in. The file is there only while it says something.
     */
    writeRefusedItems() {
        if (!this.syncState) return;
        const refused = [...this.syncState.unsaved].filter(([, message]) => !!message);
        const errorsPath = this.getErrorsPath();
        const line = (unitPath: string, message: string) => `- \`${unitPath}\` : ${message.replace(/\s*\n\s*/g, ' ')}`;
        try {
            if (!refused.length && !this.unusedSettings.size) {
                fs.rmSync(errorsPath, { force: true });
                return;
            }
            const lines: string[] = [];
            if (refused.length) {
                lines.push(
                    '# Not saved on the server',
                    '',
                    'The server refused these items of this folder : they are on this computer only. Fix what it says and save the file again.',
                    '',
                    ...refused.map(([unitPath, message]) => line(unitPath, message)),
                    '',
                );
            }
            if (this.unusedSettings.size) {
                lines.push(
                    '# Saved, but not used',
                    '',
                    'The server saved these items without the settings named here : another file gives them. The next full sync writes the file again as the server has it.',
                    '',
                    ...[...this.unusedSettings].flatMap(([unitPath, messages]) => messages.map(message => line(unitPath, message))),
                    '',
                );
            }
            const text = lines.join('\n');
            if (this.fsExistsSync(errorsPath) && fs.readFileSync(errorsPath, 'utf8') === text) return;
            fs.mkdirSync(path.dirname(errorsPath), { recursive: true });
            fs.writeFileSync(errorsPath, text);
        } catch (e) { // The terminal has it too.
        }
    }

    /** The items a local client of this folder could not save, before a run which takes what the server has. */
    printRefusedItems() {
        let text = '';
        try {
            text = fs.readFileSync(this.getErrorsPath(), 'utf8');
        } catch (e) { // Nothing refused.
        }
        const items = text.split('\n').filter(line => line.startsWith('- '));
        if (!items.length) return;
        console.log(`${this.orangeStart}⚠ The last sync left something to fix (${this.C.localClientDir}/${this.C.errorsFile}) :${this.colorEnd}`);
        for (const item of items) console.log(`${this.orangeStart}  ${item}${this.colorEnd}`);
    }

    /** An item the server had before this local client sent what is being answered now. */
    isKnownItem(unitPath: string): boolean {
        if (this.syncState.pushed.has(unitPath)) return true;
        for (const relPath of this.syncState.base?.keys() || []) if (relPath.startsWith(`${unitPath}/`)) return true;
        return false;
    }

    /**
     * An item can be refused because another one was not there yet (a test case before its class) : when the server has
     * a new item, the refused ones are sent again.
     */
    async sendRefusedItemsAgain() {
        const units = [...this.syncState.unsaved]
            .filter(([unitPath, message]) => !!message && this.fsExistsSync(this.getAbsPath(unitPath)))
            .map(([unitPath]) => getUnitOfPath(`${unitPath}/_`, this.syncCategories))
            .filter(unit => !!unit);
        if (units.length) await this.sendUnitsToServer(units);
    }

    // </editor-fold>

    /** True when at least one item of a merged category is still on the disk. */
    hasAnyLocalUnit(): boolean {
        for (const category of this.syncCategories.mergeable) {
            const categoryPath = path.join(this.appRoot, this.C.src, category);
            try {
                if (fs.readdirSync(categoryPath).some(name => !isIgnoredName(name))) return true;
            } catch (e) { // No such category locally.
            }
        }
        return false;
    }

    // <editor-fold desc="Sync state">

    /**
     * ".local-client/sync-state.json" : the hash of every file when it was last the same on both sides (the base of the
     * merge) & the items the server confirmed receiving after that. It belongs to one server & one user, a state of
     * another one is not used : the next full sync is then a first sync.
     */
    /** ".local-client/running.json" : the process of "npm run start" in this folder, which "npm run test" finds. */
    getRunningPath(): string {
        return path.join(this.appRoot, this.C.localClientDir, 'running.json');
    }

    /** "npm run start" runs here : "npm run test" leaves the sync to it. */
    markRunning() {
        try {
            fs.mkdirSync(path.join(this.appRoot, this.C.localClientDir), { recursive: true });
            fs.writeFileSync(this.getRunningPath(), JSON.stringify({ pid: process.pid, startedAt: Date.now(), renewed: true }));
        } catch (e) { // Not a reason to stop : "npm run test" then syncs the folder too.
        }
        // A mark which is not renewed is one of a process which was killed : the system gives its number to another one.
        clearInterval(this.runningTimer);
        this.runningTimer = setInterval(() => {
            const now = new Date();
            fs.utimes(this.getRunningPath(), now, now, () => undefined);
        }, this.runningMarkMs);
        this.runningTimer.unref?.();
    }

    unmarkRunning() {
        clearInterval(this.runningTimer);
        try {
            const running = JSON.parse(fs.readFileSync(this.getRunningPath(), 'utf8'));
            if (running?.pid === process.pid) fs.rmSync(this.getRunningPath(), { force: true });
        } catch (e) { // Nothing marked, or not by this process.
        }
    }

    /** Another process of "npm run start" runs in this folder (its mark names a process which is there). */
    isAnotherClientRunning(): boolean {
        return !!this.getAnotherClient();
    }

    /** The process of "npm run start" which runs in this folder already. Null when there is none but this one. */
    getAnotherClient(): IRunningMark | null {
        let running: IRunningMark;
        let renewedAt: number;
        try {
            running = JSON.parse(fs.readFileSync(this.getRunningPath(), 'utf8'));
            renewedAt = fs.statSync(this.getRunningPath()).mtimeMs;
        } catch (e) {
            return null;
        }
        const pid = running?.pid;
        if (!Number.isInteger(pid) || pid <= 0 || pid === process.pid) return null;
        // Left by a process which was killed : before the computer was started again, or not renewed any more.
        if (running.startedAt < Date.now() - os.uptime() * 1000 - 60_000) return null;
        if (running.renewed && Date.now() - renewedAt > this.runningMarkMs * 6) return null;
        try {
            process.kill(pid, 0);
            return running;
        } catch (e) {
            return e?.code === 'EPERM' ? running : null; // There, owned by somebody else.
        }
    }

    loadSyncState() {
        this.syncState = {
            serverKey: this.getServerKey(),
            base: null,
            pushed: new Map(),
            unsaved: new Map(),
        };

        try {
            const stateFile: ISyncStateFile = JSON.parse(fs.readFileSync(this.getSyncStatePath(), { encoding: 'utf8' }));
            if (stateFile?.version === 1 && stateFile.serverKey === this.syncState.serverKey && stateFile.base && typeof stateFile.base === 'object') {
                this.syncState.base = new Map(Object.entries(stateFile.base));
                this.syncState.pushed = new Map(Object.entries(stateFile.pushed || {}));
                this.syncState.unsaved = new Map(Object.entries(stateFile.unsaved || {}));
            }
        } catch (e) { // No state yet.
        }
    }

    /** Written to a temporary file which then replaces the state, so a state is never half written. */
    saveSyncState() {
        clearTimeout(this.saveSyncStateTimer);
        this.saveSyncStateTimer = null;
        if (!this.syncState?.base) return; // Nothing is known until the first full sync.

        const stateFile: ISyncStateFile = {
            version: 1,
            serverKey: this.syncState.serverKey,
            base: Object.fromEntries(this.syncState.base),
            pushed: Object.fromEntries(this.syncState.pushed),
            unsaved: Object.fromEntries(this.syncState.unsaved),
        };
        const statePath = this.getSyncStatePath();
        try {
            fs.mkdirSync(path.dirname(statePath), { recursive: true });
            fs.writeFileSync(`${statePath}.tmp`, JSON.stringify(stateFile));
            fs.renameSync(`${statePath}.tmp`, statePath);
        } catch (e) {
            console.error(`Unable to save the sync state in "${statePath}"`, e);
        }
    }

    saveSyncStateSoon() {
        if (this.saveSyncStateTimer) return;
        this.saveSyncStateTimer = setTimeout(() => this.saveSyncState(), this.saveStateDelayMs);
    }

    getSyncStatePath(): string {
        return path.join(this.appRoot, this.C.localClientDir, this.C.syncStateFile);
    }

    getServerKey(): string {
        return `${this.config.webSocketURL}|${this.config.adminUserPath}`;
    }

    // </editor-fold>

    // <editor-fold desc="Backups">

    /** ".local-client/backups/<date time>" : "local" holds the local versions which were replaced, "server" the server ones. */
    getNewBackupFolder(): string {
        const backupsPath = path.join(this.appRoot, this.C.localClientDir, this.C.backups);
        const name = new Date().toISOString().replace(/\.\d+Z$/, '').replace(/:/g, '-');
        let backupFolder = path.join(backupsPath, name);
        for (let i = 2; this.fsExistsSync(backupFolder); i++) backupFolder = path.join(backupsPath, `${name}_${i}`);
        return backupFolder;
    }

    async backupFile(backupFolder: string, side: 'local' | 'server', relPath: string, content: Buffer) {
        const backupPath = path.join(backupFolder, side, ...relPath.split('/'));
        await fs.promises.mkdir(path.dirname(backupPath), { recursive: true });
        await fs.promises.writeFile(backupPath, content);
    }

    removeOldBackups() {
        const backupsPath = path.join(this.appRoot, this.C.localClientDir, this.C.backups);
        const removeBefore = Date.now() - this.backupRetentionDays * 24 * 60 * 60 * 1000;
        try {
            for (const name of fs.readdirSync(backupsPath)) {
                const backupFolder = path.join(backupsPath, name);
                if (fs.statSync(backupFolder).mtimeMs >= removeBefore) continue;
                fs.rmSync(backupFolder, {
                    recursive: true,
                    force: true,
                });
            }
        } catch (e) { // No backups yet.
        }
    }

    // </editor-fold>

    /**
     * An item both sides changed is printed like any other change when the newer change won : it is sent (already listed
     * with "pushUnits") or received, and the version it replaced is in the backup. Only a winner which is not known to
     * be newer is a warning.
     */
    printSyncPlan(plan: ISyncPlan, backupFolder: string, isFirstSync: boolean) {
        const time = this.getCurrentTime();
        if (!this.eventsMode) {
            if (plan.writeLocal.length || plan.deleteLocal.length) console.log(`✓ Receive : [${time}] : ${plan.writeLocal.length} file(s) written, ${plan.deleteLocal.length} file(s) removed`);
            for (const conflict of plan.conflicts) {
                if (conflict.winner === 'server' && conflict.isWinnerNewer) console.log(`✓ Receive : [${time}] : ${conflict.unit.unitPath} (changed on the server)`);
            }
            for (const unit of plan.pushUnits) console.log(`✓ Send : [${time}] : ${unit.unitPath} (changed locally)`);
            for (const unit of plan.deleteUnits) console.log(`✓ Delete : [${time}] : ${unit.unitPath} (deleted locally)`);
        }
        const undatedUnitPaths = plan.conflicts.filter(conflict => !conflict.isWinnerNewer).map(conflict => conflict.unit.unitPath);
        if (undatedUnitPaths.length) this.warn('undated-conflict', `Changed locally & on the server, it is not known which change is newer so the server version is taken : ${undatedUnitPaths.join(', ')}.`, undatedUnitPaths);
        if (plan.restoredUnits.length) this.printRestoredUnits(plan.restoredUnits);
        if (!backupFolder) return;
        const backupPath = path.relative(this.appRoot, backupFolder);
        if (isFirstSync) this.warn('first-sync-backup', `First sync of this folder : the server version is taken, the local files which differed are saved in "${backupPath}".`);
        else if (!this.eventsMode) console.log(`💾 Backup : [${time}] : previous versions are kept in "${backupPath}"`);
    }

    printRestoredUnits(units: IUnitRef[]) {
        const unitPaths = units.map(unit => unit.unitPath);
        this.warn('restored', `Deleted locally but written back from the server : ${unitPaths.join(', ')}. Deleting the admin user, every item of a category, or more than ${this.maxUnitDeletions} items at once is not done from here, delete them in the browser.`, unitPaths);
    }

    /**
     * appRoot = /home/me/shop
     * projectDirectory = /home/me/shop-lc
     *
     * /repo/src/API users/Default/Default.yaml
     * /home/me/shop/src/API users/Default/Default.yaml
     */
    async performFullSync(serverResp: IWSResponse): Promise<IFullSyncSummary> {
        // fs.rmSync(path.join(this.appRoot, this.C.src), {
        //     recursive: true,
        //     force: true,
        // });
        // this.fsMkDirSync(path.join(this.appRoot, this.C.src), { recursive: true });

        const allExistingFiles = await this.buildUnixPathMap(path.join(this.appRoot, this.C.src));
        const filesRepository: { [filePathAndName: string]: { encoding: 'base64', content: string } } = serverResp.response.eventData;
        const repoPrefix = `/${this.C.repo}`;
        const appRootUnix = this.appRoot.split(path.sep).join('/');

        let removed = 0;
        for (const [key, value] of allExistingFiles) {
            const compareKey = key.replace(appRootUnix, repoPrefix);

            if (!filesRepository[compareKey]) {
                const filePathRepoRemoved = compareKey.replace(`/${this.C.repo}`, '');
                const resolvedPath = path.join(this.appRoot, filePathRepoRemoved.replace(/^\//, ''));
                await this.fsRemoveFile(resolvedPath);
                removed++;
                if (this.EL) console.log(`✓ Remove : [${this.getCurrentTime()}] : ${resolvedPath.replace(this.appRoot, '')}`);
            }
        }

        const written = await this.writeMemfsJsonToDisk(filesRepository, this.appRoot);
        this.removeEmptyDirsSync(path.join(this.appRoot, this.C.src));
        return {
            isFirstSync: this.fullSyncCounter === 1,
            merge: false,
            written,
            removed,
            sent: [],
            deleted: [],
            restored: [],
            conflicts: [],
        };
    }

    /** Writes the files of "src" & "tsconfig.json" which differ from the disk. Returns how many were written. */
    async writeMemfsJsonToDisk(jsonData: any, targetRoot: string): Promise<number> {
        const BATCH_SIZE = 1000;
        let batch: Promise<void>[] = [];
        let written = 0;

        const flushBatch = async () => {
            if (batch.length > 0) {
                await Promise.all(batch);
                batch = [];
            }
        };

        const refused: string[] = [];
        for (const [filePath, contentObjTemp] of Object.entries(jsonData)) {
            // "src" & tsconfig.json, inside the folder : a path which would leave it is never written.
            const relPath = this.getRelPathOfRepoKey(filePath);
            if (!relPath) {
                if (filePath.startsWith(`/${this.C.repo}/${this.C.src}/`) || filePath.endsWith(this.C.tsConfigJson)) refused.push(filePath);
                continue;
            }

            const contentObj: { encoding: 'base64', content: string } = <any>contentObjTemp;
            const filePathRepoRemoved = `/${relPath}`;
            if (this.skipFileWritingForLocal[filePathRepoRemoved]) continue;

            const resolvedPath = this.getAbsPath(relPath);
            const dir = path.dirname(resolvedPath);

            const task = async () => {
                // The events of what is written here are the local client's own : they are not sent back (see "isOwnChange").
                this.rememberOwnDirsOf(resolvedPath);
                await this.fsMkDir(dir, { recursive: true });

                const isFileContentSame = await this.fsIsFileContentSame(targetRoot, resolvedPath, contentObj.content);
                if (!isFileContentSame) {
                    const normalizedBase64 = this.normalizeEOLBase64(contentObj.content);
                    this.rememberOwnWrite(resolvedPath, Buffer.from(normalizedBase64, 'base64'));
                    await this.fsWriteFile(resolvedPath, <any>normalizedBase64, { encoding: 'base64' });
                    written++;
                    if (this.EL) console.log(`✓ Receive : [${this.getCurrentTime()}] : ${resolvedPath.replace(targetRoot, '')}`);
                }
            };

            batch.push(task());
            if (batch.length >= BATCH_SIZE) await flushBatch();
        }

        await flushBatch(); // Flush any remaining tasks
        if (refused.length) this.warn('unsafe-path', `The server sent files whose paths leave this folder, they were not written : ${refused.slice(0, 5).join(', ')}${refused.length > 5 ? ` and ${refused.length - 5} more` : ''}.`, refused);
        return written;
    }

    removeEmptyDirsSync(dirPathParam: string): boolean {
        const dirPathNormal = this.normalizePath(dirPathParam);
        if (!this.fsExistsSync(dirPathNormal)) return false;

        const entries = fs.readdirSync(dirPathNormal);
        let isEmpty = true;
        const metadataFiles: string[] = [];

        for (const entry of entries) {
            const fullPath = path.join(dirPathNormal, entry);
            const stat = fs.statSync(fullPath);

            if (stat.isDirectory()) {
                const removed = this.removeEmptyDirsSync(fullPath);
                if (!removed) isEmpty = false;
            } else if (this.osMetadataFiles.has(entry)) metadataFiles.push(fullPath);
            else isEmpty = false;
        }

        if (isEmpty) {
            for (const metadataFile of metadataFiles) fs.unlinkSync(metadataFile); // A folder with only these in it is empty.
            // Its event is the local client's own : an empty folder taken away deletes no item (see "isOwnChange").
            this.rememberOwnChange(dirPathNormal, {
                kind: 'removedDir',
                at: Date.now(),
            });
            fs.rmdirSync(dirPathNormal);
            return true;
        }

        return false;
    }

    async readDirCustom(dirPath: string, options: any) {
        if (!this.fsExistsSync((dirPath))) return [];
        if (!fs.statSync(dirPath).isDirectory()) return [];
        return await this.fsReadDir(dirPath, options);
    }

    normalizePath(mixedPath: string) {
        return path.normalize(mixedPath);
    }

    // Both methods operate on base64 strings to avoid Buffer type dependency.
    // atob/btoa are safe for EOL normalization because \r (0x0D) and \n (0x0A)
    // are never part of multi-byte UTF-8 sequences.
    normalizeEOLBase64(base64Content: string): string {
        const binary = atob(base64Content);
        // Skip binary files (null byte detection)
        for (let i = 0; i < Math.min(binary.length, 8000); i++) {
            if (binary.charCodeAt(i) === 0) return base64Content;
        }
        const eol = path.sep === '\\' ? '\r\n' : '\n';
        return btoa(binary.replace(/\r\n/g, '\n').replace(/\r/g, '\n').replace(/\n/g, eol));
    }

    normalizeEOLToLFBase64(base64Content: string): string {
        const binary = atob(base64Content);
        for (let i = 0; i < Math.min(binary.length, 8000); i++) {
            if (binary.charCodeAt(i) === 0) return base64Content;
        }
        return btoa(binary.replace(/\r\n/g, '\n').replace(/\r/g, '\n'));
    }

    fsExistsSync(pathParam: string) {
        const normalPath = path.normalize(pathParam);
        return fs.existsSync(normalPath);
    }

    async fsReadDir(pathParam: string, options) {
        const normalPath = path.normalize(pathParam);
        return await fs.promises.readdir(normalPath, options);
    }

    async fsMkDir(pathParam: string, options) {
        const normalPath = path.normalize(pathParam);
        return await fs.promises.mkdir(normalPath, options);
    }

    fsMkDirSync(pathParam: string, options) {
        const normalPath = path.normalize(pathParam);
        return fs.mkdirSync(normalPath, options);
    }

    async fsReadFile(pathParam: string, options?: any): Promise<string> {
        const normalPath = path.normalize(pathParam);
        return <any>await fs.promises.readFile(normalPath, options);
    }

    async fsWriteFile(pathParam: string, data: any, options): Promise<string> {
        const normalPath = path.normalize(pathParam);
        return <any>await fs.promises.writeFile(normalPath, data, options);
    }

    /**
     * Whether a file or a folder of this folder is on the disk by exactly this name : the disks of macOS and Windows find
     * "orders" when it is called "Orders".
     */
    fsExistsByName(absPath: string): boolean {
        if (!this.fsExistsSync(absPath)) return false;
        const root = path.normalize(this.appRoot);
        for (let at = path.normalize(absPath); at.startsWith(root + path.sep); at = path.dirname(at)) {
            const name = path.basename(at).normalize('NFC');
            try {
                if (!fs.readdirSync(path.dirname(at)).some(entry => entry.normalize('NFC') === name)) return false;
            } catch (e) { // Gone meanwhile.
                return false;
            }
        }
        return true;
    }

    async fsRemoveFile(filePath: string): Promise<string> {
        const normalPath = path.normalize(filePath);
        this.rememberOwnChange(normalPath, {
            kind: 'removed',
            at: Date.now(),
        });
        return <any>await fs.promises.unlink(normalPath);
    }

    /**
     * It will take care of file exists or not
     */
    async fsIsFileContentSame(targetRoot: string, resolvedPath: string, newBase64Content: string): Promise<boolean> {
        if (this.fsExistsSync(resolvedPath)) {
            try {
                const existing = await this.fsReadFile(resolvedPath);
                let existingBase64: string;
                if (typeof Buffer !== 'undefined' && Buffer.isBuffer(existing)) existingBase64 = existing.toString('base64');
                else existingBase64 = Buffer.from(existing as any, 'utf8').toString('base64');

                if (this.normalizeEOLToLFBase64(existingBase64) === this.normalizeEOLToLFBase64(newBase64Content)) {
                    if (this.EL) console.log(`→ Skip (unchanged) : [${this.getCurrentTime()}] : ${resolvedPath.replace(targetRoot, '')}`);
                    return true; // no-op when contents identical
                } else return false;
            } catch (e) { // if any error reading/comparing, fall through and overwrite
                return false;
            }
        } else return false;
    }

    async fsLink(pathSourceParam: string, pathTargetParam: string) {
        const pathSourceParamNormal = path.normalize(pathSourceParam);
        const pathTargetParamNormal = path.normalize(pathTargetParam);
        try {
            return await fs.promises.link(pathSourceParamNormal, pathTargetParamNormal);
        } catch (e) {
            console.warn(e);
        }
    }

    /**
     * Recursively read a directory and return an object whose keys are absolute
     * file paths in UNIX format (forward slashes) and values are `true`.
     * Works consistently on Windows by normalizing separators to '/'.
     */
    async buildUnixPathMap(dirPath: string): Promise<Map<string, true>> {
        const results: Map<string, true> = new Map();
        const baseAbs = path.resolve(dirPath);

        const walk = async (current: string) => {
            let entries: any[] = [];
            try {
                entries = await fs.promises.readdir(current, { withFileTypes: true });
            } catch (e) {
                return;
            }

            for (const ent of entries) {
                const full = path.join(current, ent.name);
                if (ent.isDirectory()) {
                    await walk(full);
                } else { // Normalize to UNIX-style path regardless of platform
                    const unixPath = full.split(path.sep).join('/');
                    results.set(unixPath, true);
                }
            }
        };

        await walk(baseAbs);
        return results;
    }

    /** Ctrl+C during a run : the server stops after the file it is in, this process leaves at once. */
    cancelTestRun() {
        this.testMode.finished = true;
        console.log(`${this.orangeStart}Cancelling the run...${this.colorEnd}`);
        try {
            this.sendToServer({
                objType: EWSObjectType.LC_DATA_REQ_RES,
                localClientWSReqRes: {
                    eventType: ELocalClientSubEventType.LC_CANCEL_TEST_RUN,
                    runId: this.testMode.runId,
                },
            });
        } catch (e) {
        }
        setTimeout(() => this.shutdownAndExit(130).then(), 300);
    }

    async shutdownAndExit(code = 0, reason = '') {
        if (this.shuttingDown) return;
        this.shuttingDown = true;
        this.emit({
            type: 'exit',
            code,
            reason,
        });
        try {
            this.saveSyncState(); // A save which is still waiting for its timer.
            this.unmarkRunning();
            if (this.testMode?.syncTimer) clearTimeout(this.testMode.syncTimer);
            if (this.watcher) await this.watcher.close();
        } catch (err) {
            console.error('Error during shutdown', err);
        } finally {
            // force exit after short delay in case something hangs
            setTimeout(() => process.exit(code), this.exitDelayMs);
        }
    }

    addProcessHooks() {
        const on = (event: string, handler: (...args: any[]) => void) => {
            process.on(<any>event, handler);
            this.processHandlers.push({
                event,
                handler,
            });
        };

        // wire common signals and events
        on('SIGINT', () => {
            if (this.testMode && !this.testMode.finished) {
                this.cancelTestRun();
                return;
            }
            console.log('SIGINT received — shutting down');
            this.shutdownAndExit(0, 'SIGINT');
        });

        on('SIGTERM', () => {
            console.log('SIGTERM received — shutting down');
            this.shutdownAndExit(0, 'SIGTERM');
        });

        on('beforeExit', (code) => {
            // triggered when Node has no more work; still async work allowed
            console.log('beforeExit', code);
            // optionally await or run sync cleanup here
        });

        on('exit', (code) => {
            // final synchronous cleanup only (no async)
            if (this.saveSyncStateTimer) this.saveSyncState();
            if (!this.testMode) console.log('exit', code); // the report of a run ends with its own last line.
        });

        // catch unhandled errors to attempt graceful shutdown
        on('uncaughtException', (err) => {
            console.error('uncaughtException', err);
            this.emit({
                type: 'error',
                message: `Unexpected error : ${err?.message || err}`,
                fatal: true,
            });
            this.shutdownAndExit(1, 'uncaughtException');
        });

        on('unhandledRejection', (reason) => {
            console.error('unhandledRejection', reason);
            this.emit({
                type: 'error',
                message: `Unexpected error : ${(<any>reason)?.message || reason}`,
                fatal: true,
            });
            this.shutdownAndExit(1, 'unhandledRejection');
        });
    }

    /** Undoes "addProcessHooks" (the tests create one local client after the other). */
    removeProcessHooks() {
        for (const { event, handler } of this.processHandlers) process.off(<any>event, handler);
        this.processHandlers = [];
    }
}

/** Does what the arguments of the process ask for. A word nobody knows starts nothing : the help text, and exit code 2. */
export function runCommand(argv: string[]) {
    const command = parseCommand(argv);
    switch (command.job) {
    case 'test':
        new LocalClient().startTestMode(command.args).then();
        return;
    case 'security':
        new LocalClient().startSecurityMode(command.args).then();
        return;
    case 'help':
        console.log(cliUsage());
        process.exit(0);
        return;
    case 'version':
        console.log(CLIENT_VERSION);
        process.exit(0);
        return;
    case 'unknown':
        for (const error of command.errors) console.error(error);
        console.log(cliUsage());
        process.exit(2);
        return;
    default:
        new LocalClient().start(command.force).then();
    }
}

// Started when this file is the script of the process ("node localClient.js [test]"), not when it is imported (the tests).
if (require.main === module) runCommand(process.argv.slice(2));

/** ".local-client/running.json" : the process of "npm run start" which runs in the folder. */
interface IRunningMark {
    pid: number;
    startedAt?: number;
    renewed?: boolean; // the file is touched while the process runs. Not one of a local client of before.
}

/** "npm run test" or "npm run security" in this process. */
interface ITestMode {
    args: ITestRunCliArgs;
    /** "npm run security" : the scan which is asked for instead of a run of the test cases. */
    security?: ISecurityCliArgs;
    runId: string;
    reporter: TestRunReporter | null;
    /** What the messages of both call it. */
    words: { command: string; run: string; didNotRun: string };
    /** The end came (or the process gives up) : nothing more is printed for the run. */
    finished: boolean;
    /** The folder is synced with the server before the run (see "startTestMode"). */
    sync: boolean;
    /** The full sync sent items : the run waits until the server answered for each of them. */
    waitingForSync: boolean;
    /** The items of the folder the server could not save. */
    notApplied: string[];
    syncTimer: any;
    /** The full sync was asked for, and done. */
    syncAsked: boolean;
    synced: boolean;
    /** The run was asked for. */
    runSent: boolean;
}


export interface IConfig {
    webSocketURL: string;
    syncToken: string;
    adminUserPath: string;
    /** Optional : the name the other developers & the admin panel know this local client by (else its user and machine). */
    name?: string;
}

/** What a local client says of itself when it registers ("localClient" of its event). */
export interface ILocalClientSaid {
    name?: string;
    host?: string;
    user?: string;
    /** The name of its folder, not its path. */
    folder?: string;
    platform?: string;
    /** "sync" for npm run start, "test" for npm run test, "security" for npm run security. */
    mode?: string;
    version?: string;
}

/** A local client of the account, as the server lists them : what it said, and what the server knows. */
export interface ILocalClientInfo extends ILocalClientSaid {
    /** Its "wsClientId". */
    id: string;
    /** It came inside the encrypted channel and proved the sync token without sending it. */
    encrypted?: boolean;
    /** When it registered, as the server counts. */
    since?: number;
}

/** Who made a change the server sends : a person of the admin panel, another local client, a git pull, the server. */
export interface IChangeOrigin extends ILocalClientSaid {
    kind: 'panel' | 'local-client' | 'git-pull' | 'git-revert' | 'server' | string;
    /** The local client, for "local-client". */
    id?: string;
}

export type TWatchEventType = 'add' | 'change' | 'unlink' | 'addDir' | 'unlinkDir';

/** What a full sync did, for the "full-sync" event. */
export interface IFullSyncSummary {
    isFirstSync: boolean;
    /** False for an older server whose data overwrote the folder. */
    merge: boolean;
    written: number;
    removed: number;
    sent: IUnitRef[];
    deleted: IUnitRef[];
    restored: IUnitRef[];
    conflicts: ISyncConflict[];
    backupPath?: string;
}

/**
 * The events of the local client, one JSON line each in the events mode (see "EVENTS_ENV"). "API Maker Launchpad"
 * draws them : the categories are the folders of "src" ("Custom APIs", "Utility classes", ...), the unit paths the
 * folders of the items ("src/Custom APIs/Hello").
 */
export type ILocalClientEvent =
    | { type: 'start'; mode: 'sync' | 'test'; appRoot: string; webSocketURL: string; adminUserPath: string; nodeVersion: string }
    | { type: 'connecting'; webSocketURL: string }
    | { type: 'connected'; encrypted?: boolean }
    | { type: 'disconnected'; reason: 'closed' | 'error'; retryInMs: number }
    | { type: 'watching' }
    | ({ type: 'full-sync'; durationMs: number; origin?: IChangeOrigin } & IFullSyncSummary)
    | { type: 'send'; category: string; unitPath: string; files: number; trigger: TWatchEventType; path: string }
    | { type: 'delete'; category: string; unitPaths: string[] }
    | { type: 'receive'; modelName?: string; method?: string; units: IUnitRef[]; files: number; written?: number; removedFiles?: string[]; origin?: IChangeOrigin; overwritten: string[]; backupPath?: string }
    | { type: 'clients'; you: string; clients: ILocalClientInfo[]; joined: ILocalClientInfo[]; left: ILocalClientInfo[] }
    | { type: 'applied'; requestId: string; category: string; isDeletion: boolean; applied: string[]; failed: string[]; isFailed: boolean; errors: string[] }
    | { type: 'security'; outcome: string; message: string; score?: number; grade?: string; open?: number; counts?: { [severity: string]: number } }
    | { type: 'warning'; code: string; message: string; unitPaths?: string[] }
    | { type: 'error'; message: string; fatal?: boolean }
    | { type: 'exit'; code: number; reason: string };

export enum EWSObjectType {
    REGISTER = 'REGISTER',
    UNREGISTER = 'UNREGISTER',
    CONNECTED = 'CONNECTED',
    UNKNOWN = 'UNKNOWN',
    TOKEN_VALIDATION = 'TOKEN_VALIDATION',
    NOTIFICATION = 'NOTIFICATION',

    // Below is only used for local client sync
    LC_DATA_REQ_RES = 'LC_DATA_REQ_RES',
}

export enum ELocalClientSubEventType {
    LC_SEND_ALL_DATA = 'LC_SEND_ALL_DATA',
    LC_DATA_MODIFIED_IN_DATABASE = 'LC_DATA_MODIFIED_IN_DATABASE', // send to local client
    LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM = 'LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM', // received on server
    LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM = 'LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM', // received on server
    LC_LOCAL_CHANGES_APPLIED = 'LC_LOCAL_CHANGES_APPLIED', // send to local client : what became of a change it sent
    LC_RUN_TEST_CASES = 'LC_RUN_TEST_CASES', // received on server : run the test cases (npm run test)
    LC_CANCEL_TEST_RUN = 'LC_CANCEL_TEST_RUN', // received on server : stop the run
    LC_TEST_RUN_PROGRESS = 'LC_TEST_RUN_PROGRESS', // send to local client : one step of the run
    LC_TEST_RUN_FINISHED = 'LC_TEST_RUN_FINISHED', // send to local client : the run is over, with its result
    LC_LOCAL_CLIENTS = 'LC_LOCAL_CLIENTS', // send to local client : the local clients which sync the account
    LC_RUN_SECURITY_SCAN = 'LC_RUN_SECURITY_SCAN', // received on server : scan the account (npm run security)
    LC_SECURITY_SCANNED = 'LC_SECURITY_SCANNED', // send to local client : what that scan found
    LC_SECURITY_STATE = 'LC_SECURITY_STATE', // send to local client : a scan ran, whoever asked for it
}

export enum EMongooseHookMethods {
    POST = 'POST',
    PUT = 'PUT',
    PUT_REPLACE = 'PUT_REPLACE',
    DELETE = 'DELETE',
    DELETE_ALL = 'DELETE_ALL',
}

export interface IWSResponse {
    type: EWSObjectType;
    response?: IWSLocalClientDataResponse;
    errors?: any[];
}

export interface IWSLocalClientDataResponse {
    eventType: ELocalClientSubEventType;
    eventData: ILCDataModifiedResponse | ITestRunProgress | ITestRunResult | any;
    syncMeta?: ILocalClientSyncMeta;
}

export interface ILCDataModifiedResponse {
    modelName: EAMModelNames;
    method: EMongooseHookMethods;
    data: IRepoFiles;
    /** Who made the change. */
    origin?: IChangeOrigin;
    /** The folders of the items come whole : a file one of them has no more is taken away. */
    exact?: boolean;
}

/** Sent with all the data by the servers which can merge. */
export interface ILocalClientSyncMeta {
    serverTime: number; // Date.now() of the server when the data was sent.
    mergeVersion: number;
    origin?: IChangeOrigin; // who made the change the server sends everything after (a rename, a deletion, a git pull).
}

/** Answer of the server to a change this local client sent. */
export interface ILocalClientChangesApplied {
    requestId: string;
    category: string;
    failedFolders: string[]; // "src/Custom APIs/Hello"
    isFailed: boolean; // the whole change failed
    failures?: { folder: string; errors: string[] }[]; // what is wrong with each of them
    warnings?: { folder: string; message: string }[]; // what a saved item says and nobody reads : a setting in the wrong file
    written?: IRepoFiles; // the files the server wrote anew for the items it saved : a "guid", a new one for a copy
    moved?: { [from: string]: string }; // the folder an item is kept in, when it is another one than it was sent from
}

/** Files of the repository by their path in it : "/repo/src/Custom APIs/Hello/Hello.ts". */
export interface IRepoFiles {
    [repoKey: string]: IRepoFile;
}

export interface IRepoFile {
    encoding: 'base64';
    content: string;
    updatedAt?: number; // "updatedAt" of the row the file is written from, sent by the servers which can merge.
}

interface IServerSyncFile {
    file: IRepoFile;
    state: ISyncFileState;
}

interface ILocalSyncFiles {
    states: Map<string, ISyncFileState>;
    diskPaths: Map<string, string>; // path as the disk spells it, by normalized path
}

export interface ISyncState {
    serverKey: string;
    base: Map<string, string> | null; // null : never synced with this server & user
    pushed: Map<string, string>;
    /** Items which were sent and not saved yet, by their folders : what the server said, "" while it said nothing. */
    unsaved: Map<string, string>;
}

export interface ISyncStateFile {
    version: number;
    serverKey: string;
    base: { [relPath: string]: string };
    pushed: { [unitPath: string]: string };
    unsaved?: { [unitPath: string]: string };
}

interface IPendingChange {
    isDeletion: boolean;
    unitHashes: Map<string, string>; // unit path → hash of what was sent
    fileHashes: Map<string, string>; // file path → hash of what was sent
}

/** A write or a removal of the local client itself, see "ownChanges". */
interface IOwnChange {
    kind: 'file' | 'removed' | 'dir' | 'removedDir';
    /** For a file written : the hash of its bytes (see "hashOfBytes"). */
    hash?: string;
    at: number;
}

/** The hash of bytes as they are on the disk : what the local client wrote is told from what was typed in after it. */
function hashOfBytes(bytes: Buffer): string {
    return crypto.createHash('sha1').update(bytes).digest('hex');
}

// It only includes required
export enum EAMModelNames {
    AmEvents = 'am_events',
    WebSocketEvents = 'am_web_socket_events',
    CustomApis = 'am_custom_apis',
    TokenGenerators = 'am_token_generators',
    InstanceApiSettings = 'am_instance_api_settings',
    InstanceApiHooks = 'am_instance_api_hooks',
    InstanceHooks = 'am_instance_hooks',
    DatabaseHooks = 'am_database_hooks',
    CollectionHooks = 'am_collection_hooks',
    Schedulers = 'am_schedulers',
    Schemas = 'am_schemas',
    SystemApiSettings = 'am_system_api_settings',
    SystemApiHooks = 'am_system_api_hooks',
    UtilityClasses = 'am_utility_classes',
    DatabasesMigrations = 'am_database_migrations',
    ProcessInitializers = 'am_process_initializers',
    AmTestCases = 'am_test_cases',
    Groups = 'am_groups',
    ApiUsers = 'am_api_users',
    Instances = 'am_instances',
    LogProfiles = 'am_log_profiles',
}

// It includes required
export enum EGitSyncType {
    ADMIN_USER = 'Admin user',
    CUSTOM_APIS = 'Custom APIs',
    AUTH_PROVIDERS = 'Auth Providers',
    DB_MIGRATIONS = 'Database migrations',
    PROCESS_INITIALIZERS = 'Process initializers',
    EVENTS = 'Events',
    INSTANCE_API_HOOKS = 'Instance API hooks',
    INSTANCE_HOOKS = 'Instance hooks',
    DATABASE_HOOKS = 'Database hooks',
    COLLECTION_HOOKS = 'Collection hooks',
    INSTANCE_API_SETTINGS = 'Instance API settings',
    SCHEDULERS = 'Schedulers',
    SCHEMAS = 'Schemas',
    SYSTEM_API_HOOKS = 'System API hooks',
    SYSTEM_API_SETTINGS = 'System API settings',
    TEST_CASES = 'Test cases',
    UTILITY_CLASSES = 'Utility classes',
    EVENTS_WS = 'WebSocket events',
    SSR_WEBSITES = 'SSR Websites', // src/ssr/<website>/... : the files of a website, its website.yaml
    GROUPS = 'Groups',
    API_TESTING_STATES = 'API testing states',
    API_USERS = 'API users',
    INSTANCES = 'Instances',
    LOG_PROFILES = 'Log profiles',
}
