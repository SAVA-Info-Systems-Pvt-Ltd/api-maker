'use strict';
const __lcModules = [
function (module, exports) {
"use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get CONFIG_ENV () {
        return CONFIG_ENV;
    },
    get EAMModelNames () {
        return EAMModelNames;
    },
    get EGitSyncType () {
        return EGitSyncType;
    },
    get ELocalClientSubEventType () {
        return ELocalClientSubEventType;
    },
    get EMongooseHookMethods () {
        return EMongooseHookMethods;
    },
    get EVENTS_ENV () {
        return EVENTS_ENV;
    },
    get EVENT_LINE_PREFIX () {
        return EVENT_LINE_PREFIX;
    },
    get EWSObjectType () {
        return EWSObjectType;
    },
    get LocalClient () {
        return LocalClient;
    },
    get NAME_ENV () {
        return NAME_ENV;
    },
    get PROTOCOL_VERSION () {
        return PROTOCOL_VERSION;
    },
    get runCommand () {
        return runCommand;
    }
});
const _crypto = require("crypto");
const _fs = require("fs");
const _os = require("os");
const _path = require("path");
const _chokidar = __lcRequire(1);
const _syncmerge = __lcRequire(4);
const _testrun = __lcRequire(5);
const _cli = __lcRequire(6);
const _securityrun = __lcRequire(7);
const _channel = __lcRequire(8);
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const EVENTS_ENV = 'AM_LOCAL_CLIENT_EVENTS';
const EVENT_LINE_PREFIX = '@amlc ';
const CONFIG_ENV = {
    webSocketURL: 'AM_WEB_SOCKET_URL',
    syncToken: 'AM_SYNC_TOKEN',
    adminUserPath: 'AM_ADMIN_USER_PATH'
};
const NAME_ENV = 'AM_LOCAL_CLIENT_NAME';
const PROTOCOL_VERSION = '2';
class LocalClient {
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
                fatal: true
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
            nodeVersion: process.version
        });
        this.syncCategories = this.getSyncCategories();
        this.removeEmptyDirsSync(_path.join(this.appRoot, this.C.src));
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
     */ async startTestMode(argv) {
        const args = (0, _testrun.parseTestArgs)(argv);
        if (args.help) {
            console.log((0, _testrun.usage)());
            process.exit(0);
            return;
        }
        if (args.errors.length) {
            for (const error of args.errors)console.error(`${this.orangeStart}${error}${this.colorEnd}`);
            console.log((0, _testrun.usage)());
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
            runId: _crypto.randomUUID(),
            reporter: new _testrun.TestRunReporter((line)=>console.log(line), !!process.stdout.isTTY && !process.env.NO_COLOR, args.verbose),
            words: {
                command: 'npm run test',
                run: 'the test cases run',
                didNotRun: 'the test cases did not run'
            },
            finished: false,
            sync: args.sync && !running,
            waitingForSync: false,
            notApplied: [],
            syncTimer: null,
            syncAsked: false,
            synced: false,
            runSent: false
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
     */ async startSecurityMode(argv) {
        const args = (0, _securityrun.parseSecurityArgs)(argv);
        if (args.help) {
            console.log((0, _securityrun.securityUsage)());
            process.exit(0);
            return;
        }
        if (args.errors.length) {
            for (const error of args.errors)console.error(`${this.orangeStart}${error}${this.colorEnd}`);
            console.log((0, _securityrun.securityUsage)());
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
            args: {
                ...(0, _testrun.parseTestArgs)([]),
                push: args.push
            },
            security: args,
            runId: _crypto.randomUUID(),
            reporter: null,
            words: {
                command: 'npm run security',
                run: 'the scan runs',
                didNotRun: 'nothing was scanned'
            },
            finished: false,
            sync: args.sync && !running,
            waitingForSync: false,
            notApplied: [],
            syncTimer: null,
            syncAsked: false,
            synced: false,
            runSent: false
        };
        console.log(`${this.cyanStart}Security scan${this.colorEnd} ${this.dimText(`· ${this.config.webSocketURL} · ${this.config.adminUserPath}`)}`);
        if (this.testMode.sync) console.log(this.dimText('The changes of this folder are sent to the server first, then the account is scanned (--no-sync : scan what the server has).'));
        else if (running) console.log(this.dimText('"npm run start" runs in this folder : it keeps the files in sync, the account is scanned as the server has it.'));
        this.printRefusedItems();
        await this.connectToServerViaWS();
    }
    /** Asks for the scan of "npm run security", once. */ sendRunSecurityScan() {
        console.log(this.dimText('Scanning…'));
        this.testMode.syncTimer = setTimeout(()=>{
            console.error(`${this.orangeStart}✖ The server did not answer the scan in time. A server of an older version of API Maker does not know "npm run security" : update it, or scan from the page of the report.${this.colorEnd}`);
            this.testMode.finished = true;
            this.shutdownAndExit(2).then();
        }, this.securityScanWaitMs);
        this.sendToServer({
            objType: "LC_DATA_REQ_RES",
            localClientWSReqRes: {
                eventType: "LC_RUN_SECURITY_SCAN",
                scanId: this.testMode.runId
            }
        });
    }
    /** What the scan of "npm run security" found : printed, written with "--json", and the process ends. */ async onSecurityScanned(serverResp) {
        const scanned = serverResp.response.eventData || {};
        if (scanned.scanId && scanned.scanId !== this.testMode.runId) return; // one started elsewhere.
        this.testMode.finished = true;
        const args = this.testMode.security;
        console.log('');
        for (const line of (0, _securityrun.scanLines)(scanned, !!process.stdout.isTTY && !process.env.NO_COLOR, `${this.C.src}/${this.C.securityReport}`))console.log(line);
        let exitCode = (0, _securityrun.exitCodeOfScan)(scanned, args.failOn);
        this.writeSecurityState(scanned);
        if (args.json) {
            try {
                const jsonPath = _path.resolve(this.appRoot, args.json);
                _fs.mkdirSync(_path.dirname(jsonPath), {
                    recursive: true
                });
                _fs.writeFileSync(jsonPath, JSON.stringify(scanned, null, 4));
                console.log(this.dimText(`Result written to ${_path.relative(this.appRoot, jsonPath) || jsonPath}`));
            } catch (e) {
                console.error(`${this.orangeStart}Unable to write ${args.json} : ${e?.message || e}${this.colorEnd}`);
                if (exitCode === 0) exitCode = 2;
            }
        }
        await this.shutdownAndExit(exitCode);
    }
    /** The server scanned the account on its own (after a save, or when the time came) : said, so nobody has to guess. */ onSecurityState(scanned) {
        if (!scanned?.outcome) return;
        this.writeSecurityState(scanned);
        const line = (0, _securityrun.scanLine)(scanned);
        this.emit({
            type: 'security',
            outcome: scanned.outcome,
            message: `Security : ${line}`,
            score: scanned.score,
            grade: scanned.grade,
            open: scanned.open,
            counts: scanned.counts
        }, this.testMode ? undefined : `🔒 Security : [${this.getCurrentTime()}] : ${line}`);
    }
    /** ".local-client/security-state.json" : when the report last looked, and what it found. Git ignores the folder. */ writeSecurityState(scanned) {
        try {
            const { findings, scanId, ...state } = scanned;
            const statePath = _path.join(this.appRoot, this.C.localClientDir, this.C.securityStateFile);
            _fs.mkdirSync(_path.dirname(statePath), {
                recursive: true
            });
            _fs.writeFileSync(statePath, JSON.stringify(state, null, 4));
        } catch (e) {}
    }
    /** The full sync of a run is done : the run starts once the server saved everything this folder sent. */ async onTestRunSynced(summary) {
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
        this.testMode.syncTimer = setTimeout(()=>{
            this.warn('test-run-sync-timeout', `The server did not say it saved every item of this folder in time : ${this.testMode.words.run} with what it has.`);
            this.startTestRunAfterSync();
        }, this.testRunSyncWaitMs);
    }
    /** The server did not send its files for the sync of a run : the run does not start, the process says why. */ async onTestRunSyncRefused(errors) {
        this.testMode.finished = true;
        const said = errors.map((error)=>error?.message || JSON.stringify(error)).join(' ; ');
        const { command, didNotRun } = this.testMode.words;
        console.error(`${this.orangeStart}✖ The server did not sync this folder (${said}) : ${didNotRun}. The folder syncs with an account whose git repository is set (the Git page of the panel) ; "${command} -- --no-sync" takes what the server has.${this.colorEnd}`);
        await this.shutdownAndExit(2);
    }
    /** The changes of the folder are on the server (or could not be saved there) : the run starts. */ startTestRunAfterSync() {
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
    dimText(text) {
        return `\x1b[2m${text}\x1b[22m`;
    }
    /** The socket is connected (and synced) : the run starts, once. */ sendRunTestCases() {
        if (this.testMode.runSent) return;
        this.testMode.runSent = true;
        if (this.testMode.security) {
            this.sendRunSecurityScan();
            return;
        }
        const args = this.testMode.args;
        const testRunOptions = {
            runId: this.testMode.runId,
            filter: args.filter,
            coverage: args.coverage,
            bail: args.bail,
            timeoutMS: args.timeoutMS
        };
        this.sendToServer({
            objType: "LC_DATA_REQ_RES",
            localClientWSReqRes: {
                eventType: "LC_RUN_TEST_CASES",
                testRunOptions
            }
        });
    }
    /** One message of the run : a step, or the end. The process exits at the end. */ async onTestRunMessage(serverResp) {
        const eventType = serverResp.response?.eventType;
        if (eventType === "LC_TEST_RUN_PROGRESS") {
            const progress = serverResp.response.eventData;
            if (progress?.runId && progress.runId !== this.testMode.runId) return; // a run started elsewhere.
            this.testMode.reporter.onProgress(progress);
            return;
        }
        if (eventType !== "LC_TEST_RUN_FINISHED") return;
        this.testMode.finished = true;
        if (serverResp.errors?.length) {
            for (const error of serverResp.errors)console.error(`${this.orangeStart}✖ ${error?.message || JSON.stringify(error)}${this.colorEnd}`);
            await this.shutdownAndExit(2);
            return;
        }
        const result = serverResp.response.eventData;
        let exitCode = this.testMode.reporter.onFinished(result);
        try {
            this.writeTestRunFiles(result);
        } catch (e) {
            console.error(`${this.orangeStart}Unable to write the files of the run : ${e?.message || e}${this.colorEnd}`);
            if (exitCode === 0) exitCode = 2;
        }
        if (exitCode !== (0, _testrun.exitCodeOf)(result) && exitCode === 0) exitCode = (0, _testrun.exitCodeOf)(result);
        await this.shutdownAndExit(exitCode);
    }
    /** "coverage/lcov.info" and "coverage/coverage-summary.json" for the IDE, the whole result when "--json" asked for it. */ writeTestRunFiles(result) {
        const args = this.testMode.args;
        if (args.json) {
            const jsonPath = _path.resolve(this.appRoot, args.json);
            _fs.mkdirSync(_path.dirname(jsonPath), {
                recursive: true
            });
            _fs.writeFileSync(jsonPath, JSON.stringify(result, null, 4));
            console.log(this.dimText(`Result written to ${_path.relative(this.appRoot, jsonPath) || jsonPath}`));
        }
        if (!result.coverage) return;
        const coverageDir = _path.resolve(this.appRoot, args.coverageDir || 'coverage');
        _fs.mkdirSync(coverageDir, {
            recursive: true
        });
        const lcovPath = _path.join(coverageDir, 'lcov.info');
        // Absolute paths, with the separators of this system : the ones the IDEs read without a doubt (istanbul writes the same).
        const resolvePath = (repoPath)=>_path.join(this.appRoot, ...repoPath.split('/'));
        _fs.writeFileSync(lcovPath, (0, _testrun.lcovReport)(result.coverage, resolvePath));
        _fs.writeFileSync(_path.join(coverageDir, 'coverage-summary.json'), JSON.stringify((0, _testrun.coverageSummaryJson)(result.coverage, resolvePath), null, 4));
        const relative = _path.relative(this.appRoot, lcovPath) || lcovPath;
        console.log('');
        console.log(`${this.cyanStart}Coverage written to ${relative}${this.colorEnd}`);
        console.log(this.dimText('  VS Code  : "Coverage Gutters" extension → Coverage Gutters: Watch, the covered lines are marked in the editor.'));
        console.log(this.dimText('  WebStorm : Run → Show Coverage Data… → "+" → pick coverage/lcov.info.'));
    }
    /**
     * Categories the merge knows about, by their folders in "src" : the folder of today ("custom_apis") & the one of a
     * repository written before ("Custom APIs"), see "getCategoryFolder". The admin user can not be deleted.
     */ getSyncCategories() {
        const foldersOf = (categories)=>new Set(categories.flatMap((category)=>[
                    category,
                    this.getCategoryFolder(category)
                ]));
        const all = Object.values(EGitSyncType);
        return {
            all: foldersOf(all),
            mergeable: foldersOf(all),
            deletable: foldersOf(all.filter((category)=>category !== "Admin user")),
            singleFolder: foldersOf([
                "Admin user"
            ]),
            looseFiles: foldersOf([
                "SSR Websites"
            ])
        };
    }
    /**
     * The folder of a category in "src" as the server writes it : the category in small letters, "_" where it has a
     * space ("Custom APIs" is "src/custom_apis", "SyncType::folder" of the server). A repository written before has
     * the category itself as its folder ("src/Custom APIs"), the server reads both.
     */ getCategoryFolder(category) {
        if (category === "WebSocket events") return 'web_socket_events';
        if (category === "SSR Websites") return 'ssr';
        return category.toLowerCase().replace(/ /g, '_');
    }
    /** The category of a folder of "src", by its folder of today or the one of before. Undefined for any other folder. */ getCategoryOfFolder(folder) {
        return Object.values(EGitSyncType).find((category)=>category === folder || this.getCategoryFolder(category) === folder);
    }
    /** False when this Node.js is too old : the process is leaving, nothing else must run. */ checkForNodeVersion() {
        const requiredMajorVersion = 22;
        const currentVersion = process.version; // e.g., 'v20.5.1'
        const majorVersion = parseInt(currentVersion.split('.')[0].replace('v', ''), 10); // Extract major version number
        if (majorVersion < requiredMajorVersion) {
            const message = `Node.js ${requiredMajorVersion}+ is required. Current version: ${currentVersion}`;
            console.error(`${this.orangeStart}${message}${this.colorEnd}`);
            this.emit({
                type: 'error',
                message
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
            message
        });
    }
    printConfigError(e) {
        const message = `Unable to read ${this.getConfigPath()} : ${e?.message || e}`;
        console.error(`${this.orangeStart}${message}${this.colorEnd}`);
        this.emit({
            type: 'error',
            message
        });
    }
    // <editor-fold desc="Configuration">
    /** "local-client.config.js" next to this file : the folder of the local client, wherever the process was started from. */ getConfigPath() {
        return _path.join(this.appRoot, `${this.C.localClientPath}.js`);
    }
    /** Settings are there : the config file, or every setting in the environment (a CI job, see "CONFIG_ENV"). */ hasConfig() {
        return this.fsExistsSync(this.getConfigPath()) || Object.values(CONFIG_ENV).every((name)=>!!process.env[name]?.trim());
    }
    /**
     * The config file exports a function which returns the settings. A variable of the environment (see "CONFIG_ENV")
     * wins over the file, and without the file the variables are the settings : a CI job gives them as its secrets.
     * Whatever is missing is reported by its name, so a copy of the sample config which was not filled in does not
     * fail somewhere deep inside the connection.
     */ loadConfig() {
        const configPath = this.getConfigPath();
        let config = {};
        if (this.fsExistsSync(configPath)) {
            const exported = require(/* webpackIgnore: true */ configPath);
            config = typeof exported === 'function' ? exported() : exported;
            if (!config || typeof config !== 'object') throw new Error('the file must export a function which returns the settings, see local-client-sample.config.js');
        }
        config = {
            ...config
        };
        for (const [key, name] of Object.entries(CONFIG_ENV)){
            if (process.env[name]?.trim()) config[key] = process.env[name];
        }
        for (const key of [
            'webSocketURL',
            'syncToken',
            'adminUserPath'
        ]){
            if (typeof config[key] !== 'string' || !config[key].trim()) throw new Error(`please provide '${key}' (or the variable ${CONFIG_ENV[key]})`);
        }
        // Optional : the name the other developers & the admin panel know this local client by.
        const name = process.env[NAME_ENV]?.trim() || (typeof config.name === 'string' ? config.name.trim() : '');
        return {
            webSocketURL: config.webSocketURL.trim(),
            syncToken: config.syncToken.trim(),
            adminUserPath: config.adminUserPath.trim(),
            ...name ? {
                name
            } : {}
        };
    }
    // </editor-fold>
    // <editor-fold desc="Events">
    /**
     * Something happened which is worth showing. In the events mode (see "EVENTS_ENV") the event is printed as one JSON
     * line, which the desktop app draws; otherwise "plainLine" is printed for the terminal, when there is one.
     */ emit(event, plainLine) {
        if (this.eventsMode) {
            console.log(`${EVENT_LINE_PREFIX}${JSON.stringify({
                at: Date.now(),
                ...event
            })}`);
        } else if (plainLine !== undefined) console.log(plainLine);
    }
    /** A warning : orange in the terminal, an event for the desktop app. */ warn(code, message, unitPaths) {
        this.emit({
            type: 'warning',
            code,
            message,
            unitPaths
        }, `${this.orangeStart}⚠ ${message}${this.colorEnd}`);
    }
    // </editor-fold>
    // async parseYaml(text: string): Promise<any> {
    //     // @ts-ignore
    //     const jsyaml = await import('js-yaml');
    //     return jsyaml.load(text);
    // }
    async startWatch() {
        const watchPath = _path.join(this.appRoot, this.C.src);
        const watcher = _chokidar.watch(watchPath, {
            persistent: true,
            ignoreInitial: true,
            depth: Infinity,
            awaitWriteFinish: {
                stabilityThreshold: this.writeSettleMs,
                pollInterval: this.writeSettlePollMs
            }
        });
        // wire chokidar events
        watcher// @ts-ignore
        .on('add', (p)=>this.onWatchEvent('add', p)).on('change', (p)=>this.onWatchEvent('change', p)).on('unlink', (p)=>this.onWatchEvent('unlink', p)).on('addDir', (p)=>this.onWatchEvent('addDir', p)).on('unlinkDir', (p)=>this.onWatchEvent('unlinkDir', p)).on('error', (error)=>console.error('Watcher error:', error));
        // optional: expose watcher so you can close it later
        this.watcher = watcher;
        if (this.fullSyncCounter === 1) {
            this.emit({
                type: 'watching'
            }, '✅ Local client started...');
        }
    }
    /** True for the paths the watcher never reports : outside of "src", hidden, backup files of editors. */ shouldIgnoreWatchedPath(fullPath) {
        // normalize to posix-like relative path from basePath if needed
        const rel = _path.relative(this.appRoot, fullPath);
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
     */ async onWatchEvent(eventType, fullPath) {
        try {
            if (!fullPath || this.shouldIgnoreWatchedPath(fullPath)) return;
            if (await this.isOwnChange(eventType, fullPath)) return; // The files of the server it wrote are not sent back.
            const filePath = _path.relative(this.appRoot, fullPath);
            if (filePath.split(_path.sep).some(_syncmerge.isIgnoredName)) return; // ".DS_Store", swap files of editors, ... : never part of an item.
            const category = this.getCategoryOfPath(filePath);
            if (!category) return;
            const changedFolder = this.getChangedFolder(category, filePath);
            if (!changedFolder) return;
            const changedFolderAbs = _path.join(this.appRoot, changedFolder);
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
                        path: this.toRelPath(filePath)
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);
                    this.unitsToSend.set(this.toRelPath(changedFolder), category);
                    this.sendUnitsWithoutRemovedFilesDebounce(); // A removed folder brings one event for each of its files.
                } else if (!this.fsExistsSync(fullPath)) {
                    this.emit({
                        type: 'send',
                        category,
                        unitPath: this.toRelPath(changedFolder),
                        files: 0,
                        trigger: eventType,
                        path: this.toRelPath(filePath)
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);
                    this.syncAllDataWithServerDebounce(); // A removed folder brings one event for each of its files.
                } else {
                    const keysPrefix = _path.join(_path.sep + this.C.repo, changedFolder);
                    const folderChangedObj = await this.serializeFolderWithBinary(changedFolderAbs, keysPrefix);
                    const files = Object.keys(folderChangedObj).length;
                    if (!files) return; // A new folder without files yet : its files come with events of their own.
                    this.emit({
                        type: 'send',
                        category,
                        unitPath: this.toRelPath(changedFolder),
                        files,
                        trigger: eventType,
                        path: this.toRelPath(filePath)
                    }, `✓ Send : [${this.getCurrentTime()}] : [${eventType}] : ${filePath}`);
                    const unitPath = this.toRelPath(changedFolder);
                    const unitHashes = new Map();
                    if ((0, _syncmerge.getUnitOfPath)(`${unitPath}/_`, this.syncCategories)?.unitPath === unitPath) unitHashes.set(unitPath, this.getUnitHashOfFiles(folderChangedObj));
                    this.sendChangedFoldersToServer(category, folderChangedObj, unitHashes);
                }
            } else {
                this.addDeletedUnit(eventType, filePath);
            }
        } catch (err) {
            console.error('watch handler error', err);
            this.emit({
                type: 'error',
                message: `Unable to handle a change of the disk : ${err?.message || err}`
            });
        }
    }
    /**
     * Whether an event of the watcher is the echo of what this local client did itself : a file it wrote which still
     * holds what it wrote, a file or a folder it removed which is still gone, a folder it made. Anything else is a
     * change of the person, sent at once, even while the files of the server are being written. A file changed after
     * the local client wrote it is forgotten as its own : going back to what was written is a change too.
     */ async isOwnChange(eventType, fullPath) {
        const key = _path.normalize(fullPath);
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
                    isOwn = hashOfBytes(await _fs.promises.readFile(key)) === own.hash;
                } catch (e) {}
            }
        } else if (eventType === 'unlink') isOwn = own.kind === 'removed' && !this.fsExistsByName(key);
        else if (eventType === 'addDir') isOwn = own.kind === 'dir';
        else if (eventType === 'unlinkDir') isOwn = own.kind === 'removedDir' && !this.fsExistsByName(key);
        if (!isOwn) this.ownChanges.delete(key);
        return isOwn;
    }
    /** A file this local client writes, with the bytes it writes : its events are not sent back (see "isOwnChange"). */ rememberOwnWrite(absPath, bytes) {
        this.rememberOwnChange(absPath, {
            kind: 'file',
            hash: hashOfBytes(bytes),
            at: Date.now()
        });
    }
    /** The folders the write of a file makes : the ones from its folder up which are not there yet. */ rememberOwnDirsOf(absFilePath) {
        const stop = _path.normalize(this.appRoot);
        let dir = _path.dirname(_path.normalize(absFilePath));
        while(dir.startsWith(stop) && dir !== stop && !this.fsExistsSync(dir)){
            this.rememberOwnChange(dir, {
                kind: 'dir',
                at: Date.now()
            });
            dir = _path.dirname(dir);
        }
    }
    rememberOwnChange(absPath, change) {
        const now = Date.now();
        // What is too old to come back as an event is forgotten, now and then.
        if (this.ownChanges.size > 1000) {
            for (const [key, kept] of this.ownChanges)if (now - kept.at > this.ownChangeMemoryMs) this.ownChanges.delete(key);
        }
        this.ownChanges.set(_path.normalize(absPath), change);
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
     */ addDeletedUnit(eventType, filePath) {
        const relPath = this.toRelPath(filePath);
        // The folder of an item is reported by "unlinkDir", the files inside it by "unlink".
        const unit = (0, _syncmerge.getUnitOfPath)(eventType === 'unlinkDir' ? `${relPath}/_` : relPath, this.syncCategories);
        if (unit) this.deletedUnits.set(unit.unitPath, unit);
        this.sendDeletedUnitsToServerDebounce();
    }
    /**
     * Deletes on the server the items whose folders were deleted locally. Deleting a folder is also what an accident
     * looks like, so the same checks as the full sync apply ("guardUnitDeletions") & whatever fails them is written back.
     */ sendDeletedUnitsToServer() {
        // A folder which came back in the meantime (an undo, a folder renamed back) was not deleted.
        const units = [
            ...this.deletedUnits.values()
        ].filter((unit)=>!this.fsExistsSync(this.getAbsPath(unit.unitPath)));
        for (const unit of units){
            this.syncState?.unsaved.delete(unit.unitPath);
            this.unusedSettings.delete(unit.unitPath);
        }
        this.writeRefusedItems();
        let isFullSyncNeeded = false;
        this.deletedUnits.clear();
        if (units.length && (!this.serverSupportsMerge || !this.syncState.base)) {
            this.warn('deletion-needs-newer-server', `Deleting items needs a newer server (or one full sync first), so the deleted folders are written back : ${units.map((unit)=>unit.unitPath).join(', ')}`, units.map((unit)=>unit.unitPath));
            isFullSyncNeeded = true;
        } else if (units.length) {
            const unitsOfBase = (0, _syncmerge.getUnitsOfBase)(this.syncState.base, this.syncCategories);
            const { allowed, refused } = (0, _syncmerge.guardUnitDeletions)(units, unitsOfBase, this.hasAnyLocalUnit(), this.maxUnitDeletions, this.syncCategories);
            if (!this.eventsMode) for (const unit of allowed)console.log(`✓ Delete : [${this.getCurrentTime()}] : ${unit.unitPath}`);
            this.deleteUnitsOnServer(allowed);
            if (refused.length) {
                this.printRestoredUnits(refused);
                isFullSyncNeeded = true;
            }
        }
        if (isFullSyncNeeded) this.syncAllDataWithServer();
    }
    /** The websites files were taken out of, sent once the removals stop coming : each as it is now on the disk. */ async sendUnitsWithoutRemovedFiles() {
        const units = [
            ...this.unitsToSend.entries()
        ];
        this.unitsToSend.clear();
        for (const [unitPath, category] of units){
            const folder = this.getAbsPath(unitPath);
            if (!this.fsExistsSync(folder)) continue; // The whole website went : "addDeletedUnit" has it.
            const files = await this.serializeFolderWithBinary(folder, this.getRepoKey(unitPath));
            if (!Object.keys(files).length) continue;
            this.sendChangedFoldersToServer(category, files, new Map([
                [
                    unitPath,
                    this.getUnitHashOfFiles(files)
                ]
            ]));
        }
    }
    /** The returned function waits "debounceMs" after its last call, then calls "fn" once, on the local client. */ debounce(fn) {
        let timer = null;
        return function(...args) {
            clearTimeout(timer);
            timer = setTimeout(()=>{
                fn.apply(this, args);
            }, this.debounceMs);
        };
    }
    /** The folder of the category of a file of "src", as the disk has it ("custom_apis", "Custom APIs", "ssr"). Undefined outside of the categories. */ getCategoryOfPath(filename) {
        const changeBase = _path.join(this.C.src);
        if (!filename.startsWith(changeBase)) return; // ignore files outside of src folder.
        const segments = filename.split(_path.sep).filter((o)=>!!o);
        const category = segments[1];
        if (category && this.getCategoryOfFolder(category)) return category;
    }
    getChangedFolder(category, filename) {
        const segments = filename.split(_path.sep);
        const kind = this.getCategoryOfFolder(category);
        let changedFolderPath = '';
        if (kind === "Admin user") changedFolderPath = segments.slice(0, 2).join(_path.sep);
        else changedFolderPath = segments.slice(0, 3).join(_path.sep);
        return changedFolderPath;
    }
    async serializeFolderWithBinary(dirPath, pathPrefix) {
        const result = {};
        const localClient = this;
        async function walk(currentPath) {
            const entries = await localClient.readDirCustom(currentPath, {
                withFileTypes: true
            });
            for (const entry of entries){
                if ((0, _syncmerge.isIgnoredName)(entry.name)) continue; // ".DS_Store", swap files of editors, ... : the server has no use for them.
                const fullPath = _path.join(currentPath, entry.name);
                const fullPathNormal = _path.normalize(fullPath);
                if (entry.isDirectory()) await walk(fullPathNormal);
                else {
                    const content = _fs.readFileSync(fullPathNormal);
                    const relativePath = _path.relative(dirPath, fullPathNormal);
                    const objectKey = _path.join(pathPrefix, relativePath);
                    const linuxPath = objectKey.split(_path.sep).join(_path.posix.sep).normalize('NFC');
                    result[linuxPath] = {
                        encoding: 'base64',
                        content: content.toString('base64')
                    };
                }
            }
        }
        await walk(dirPath);
        return result;
    }
    sendToServer(data) {
        try {
            const text = JSON.stringify(data);
            this.ws.send(this.sealing ? this.sealing.seal(text) : text);
        } catch (e) {
            console.log(e);
        }
    }
    /**
     * The query string of the socket. Inside the encrypted channel the local client proves that it knows the sync
     * token ("syncProof", bound to the session) : the token itself never travels. In the clear (the tests of the
     * protocol) the sync token is the query, as a localClient.js of before sends it.
     */ getWebSocketQuery() {
        const authTokenInfo = 'ws-local-client-sync';
        const proof = this.secureSession ? (0, _channel.proofOf)(this.config.syncToken, _channel.CLIENT_PROOF, this.secureSession.exported) : '';
        const token = proof ? `syncProof=${proof}` : `authorization=${encodeURIComponent(this.config.syncToken)}`;
        return `authTokenInfo=${authTokenInfo}&${token}&user-path=${encodeURIComponent(this.config.adminUserPath)}`;
    }
    /** The address of the socket : inside the encrypted channel its query string is sealed (see "getWebSocketQuery"). */ getWebSocketAddress() {
        if (this.secureSession) return (0, _channel.secureAddressOf)(this.config.webSocketURL, this.secureSession, this.getWebSocketQuery());
        const url = this.config.webSocketURL;
        return `${url}${url.includes('?') ? '&' : '?'}${this.getWebSocketQuery()}`;
    }
    /**
     * Who this local client is, for the server : the panel of the account & the other local clients list it. The name
     * of the config (or of AM_LOCAL_CLIENT_NAME), the machine, the user of the system, the folder (its name, not its
     * path), the system, "sync" or "test".
     */ describeSelf() {
        let user = '';
        try {
            user = _os.userInfo().username;
        } catch (e) {}
        return {
            ...this.config.name ? {
                name: this.config.name
            } : {},
            host: _os.hostname(),
            ...user ? {
                user
            } : {},
            folder: _path.basename(this.appRoot),
            platform: process.platform,
            mode: this.testMode ? this.testMode.security ? 'security' : 'test' : 'sync',
            version: PROTOCOL_VERSION
        };
    }
    /** The connection could not be made, or was lost : said, then made again a moment later. */ retryConnection(reason, line) {
        this.emit({
            type: 'disconnected',
            reason,
            retryInMs: this.reconnectDelayMs
        }, line);
        this.pendingChanges.clear(); // Their answers can not come anymore, the full sync after reconnecting sorts them out.
        setTimeout(this.connectToServerViaWS.bind(this), this.reconnectDelayMs);
    }
    async connectToServerViaWS() {
        if (this.shuttingDown) return;
        this.emit({
            type: 'connecting',
            webSocketURL: this.config.webSocketURL
        }, '⏳ Connecting to server...');
        // A session of the encrypted channel for this socket : the keys are agreed on, the server answers its ticket.
        this.sealing = null;
        this.secureSession = null;
        this.serverProved = false;
        if (this.secureChannel) {
            try {
                this.secureSession = await (0, _channel.startSession)(this.config.webSocketURL);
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
            this.sealing = new _channel.WsSealing(this.secureSession.key);
        }
        const ws = new WebSocket(this.getWebSocketAddress());
        this.ws = ws;
        if (this.sealing) ws.binaryType = 'arraybuffer';
        const sealing = this.sealing;
        const registeredEvents = [];
        const sendRegisterEvent = ()=>{
            this.sendToServer({
                objType: "REGISTER",
                onEvents: [
                    {
                        eventType: 'LOCAL_CLIENT_SYNC_EVENTS',
                        localClient: this.describeSelf()
                    }
                ]
            });
        };
        function cleanWS(wsTemp) {
            wsTemp.onopen = null;
            wsTemp.onmessage = null;
            wsTemp.onerror = null;
            wsTemp.onclose = null;
            wsTemp.close();
        }
        this.ws.onmessage = async (event)=>{
            let serverResp;
            try {
                serverResp = JSON.parse(sealing ? sealing.open(event.data) : event.data);
            } catch (e) {
                console.error('Unable to read a message of the server', e?.message || e);
                // Inside the channel a message which can not be opened is one of nobody : the ones after it can not
                // be opened either, a new connection starts.
                if (sealing) ws.close();
                return;
            }
            if (serverResp.type === "CONNECTED" && serverResp.response?.connected) {
                // Inside the channel the server proves that it knows the sync token : nothing is said to a server
                // which does not.
                if (this.secureSession) {
                    const expected = (0, _channel.proofOf)(this.config.syncToken, _channel.SERVER_PROOF, this.secureSession.exported);
                    if (!(0, _channel.isSameProof)(serverResp.response?.syncProof, expected)) {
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
                            fatal: true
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
            } else if (serverResp.type === "REGISTER") {
                if (serverResp?.response?.validOnEvents?.length) {
                    for (const validEvent of serverResp.response.validOnEvents){
                        registeredEvents.push(validEvent);
                        if (validEvent.eventType === 'LOCAL_CLIENT_SYNC_EVENTS' && validEvent.wsClientId) this.clientId = validEvent.wsClientId;
                    }
                    if (this.testMode) {
                        if (this.testMode.sync) {
                            // Here, not when the process starts : the enums the categories are made of are declared at
                            // the end of this file, after the line which starts the local client.
                            this.syncCategories = this.getSyncCategories();
                            this.removeEmptyDirsSync(_path.join(this.appRoot, this.C.src));
                            this.loadSyncState();
                            this.testMode.syncAsked = true;
                            this.syncAllDataWithServer();
                        } else this.sendRunTestCases();
                        return;
                    }
                    this.emit({
                        type: 'connected',
                        encrypted: this.serverProved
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
                        fatal: true
                    }, `❌ ${errorMessage}`);
                    await this.shutdownAndExit(1);
                }
            } else this.queueServerMessage(serverResp);
        };
        this.ws.onclose = (event)=>{
            cleanWS(ws);
            if (this.testMode) {
                this.testRunConnectionLost();
                return;
            }
            // The session of the channel is over : the next connection starts a new one (it always does).
            this.retryConnection('closed', event?.code === _channel.SESSION_OVER ? 'Connection closed : the encrypted session is over, a new one starts.' : 'Connection closed.');
        };
        this.ws.onerror = ()=>{
            cleanWS(ws);
            if (this.testMode) {
                this.testRunConnectionLost();
                return;
            }
            this.retryConnection('error');
        };
    }
    /** The socket of a test run went away before the end : the run on the server stops by itself, this process reports it. */ testRunConnectionLost() {
        if (this.testMode.finished || this.shuttingDown) return;
        this.testMode.finished = true;
        console.error(`${this.orangeStart}✖ The connection to the server closed before the run finished. Check the server, the sync token and the WebSocket URL of local-client.config.js.${this.colorEnd}`);
        this.shutdownAndExit(2).then();
    }
    /**
     * One message after the other, in the order the server sent them. Otherwise a full sync could run into the files an
     * update of the server is writing, or an older full sync could undo an update which came after it.
     */ queueServerMessage(serverResp) {
        this.serverMessages = this.serverMessages.then(()=>this.processReceivedEvent(serverResp)).catch((e)=>console.error('Unable to process the message of the server', e));
    }
    syncAllDataWithServer() {
        this.sendToServer({
            objType: "LC_DATA_REQ_RES",
            localClientWSReqRes: {
                eventType: "LC_SEND_ALL_DATA"
            }
        });
    }
    async processReceivedEvent(serverResp) {
        const eventType = serverResp.response?.eventType;
        if (this.EL && eventType !== "LC_SEND_ALL_DATA") console.log(serverResp);
        if (serverResp.type === "LC_DATA_REQ_RES") {
            if (this.testMode && (eventType === "LC_TEST_RUN_PROGRESS" || eventType === "LC_TEST_RUN_FINISHED")) {
                await this.onTestRunMessage(serverResp);
                return;
            }
            if (eventType === "LC_SECURITY_SCANNED") {
                if (this.testMode?.security && !this.testMode.finished) await this.onSecurityScanned(serverResp);
                return;
            }
            if (eventType === "LC_SECURITY_STATE") {
                this.onSecurityState(serverResp.response.eventData);
                return;
            }
            // Before the errors below : they are the errors of the change it answers, & the rest of that change still went through.
            if (eventType === "LC_LOCAL_CHANGES_APPLIED") {
                await this.onLocalChangesApplied(serverResp);
                return;
            }
            if (eventType === "LC_LOCAL_CLIENTS") {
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
                for (const error of serverResp.errors){
                    this.emit({
                        type: 'error',
                        message: error?.message || JSON.stringify(error)
                    });
                }
                return;
            }
            if (eventType === "LC_SEND_ALL_DATA") {
                const startedAt = Date.now();
                // A full sync the server sends after a change (an item renamed or deleted, a git pull) says who made it.
                const origin = serverResp.response.syncMeta?.origin;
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
                let summary;
                try {
                    const syncMeta = serverResp.response.syncMeta;
                    this.serverSupportsMerge = !!syncMeta?.mergeVersion;
                    if (this.serverSupportsMerge) summary = await this.performMergeSync(serverResp.response.eventData, syncMeta);
                    else summary = await this.performFullSync(serverResp); // An older server : its data wins, as it always did.
                } catch (e) {
                    console.error('Full sync failed', e);
                    this.emit({
                        type: 'error',
                        message: `Full sync failed : ${e?.message || e}`
                    });
                }
                if (summary) {
                    this.emit({
                        type: 'full-sync',
                        ...summary,
                        ...origin ? {
                            origin
                        } : {},
                        durationMs: Date.now() - startedAt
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
            } else if (eventType === "LC_DATA_MODIFIED_IN_DATABASE") {
                const resp = serverResp.response.eventData;
                await this.writeServerChangesToDisk(resp.data, resp.modelName, resp.method, resp.origin, !!resp.exact);
            }
        }
    }
    /**
     * Two way merge of the "src" folder with all the data of the server, see "local_client_utils/sync-merge.ts" for how
     * it is decided. Here the plan is carried out : the files which will be replaced are backed up, the changes of the
     * server are written, and then the items which changed locally are sent to the server, so they carry both sides.
     */ async performMergeSync(repoFiles, syncMeta) {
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
            for (const [relPath, file] of serverFiles)if (localFiles.states.has(relPath)) base.set(relPath, file.state.hash);
        }
        const plan = (0, _syncmerge.planFullSync)({
            local: localFiles.states,
            server: new Map([
                ...serverFiles
            ].map(([relPath, file])=>[
                    relPath,
                    file.state
                ])),
            base,
            pushed: this.syncState.pushed,
            unsaved: this.syncState.unsaved,
            clockOffsetMs,
            categories: this.syncCategories,
            maxUnitDeletions: this.maxUnitDeletions
        });
        let backupFolder;
        if (plan.backupLocal.length || plan.backupServer.length) {
            backupFolder = this.getNewBackupFolder();
            for (const relPath of plan.backupLocal)await this.backupFile(backupFolder, 'local', relPath, await _fs.promises.readFile(this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath)));
            for (const relPath of plan.backupServer)await this.backupFile(backupFolder, 'server', relPath, Buffer.from(serverFiles.get(relPath).file.content, 'base64'));
        }
        for (const relPath of plan.deleteLocal){
            const absPath = this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath);
            if (this.fsExistsSync(absPath)) await this.fsRemoveFile(absPath);
            if (this.EL) console.log(`✓ Remove : [${this.getCurrentTime()}] : ${relPath}`);
        }
        const filesToWrite = {};
        for (const relPath of plan.writeLocal)filesToWrite[this.getRepoKey(relPath)] = serverFiles.get(relPath).file;
        await this.writeMemfsJsonToDisk(filesToWrite, this.appRoot);
        this.removeEmptyDirsSync(_path.join(this.appRoot, this.C.src));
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
            conflicts: plan.conflicts.map((conflict)=>({
                    unit: conflict.unit,
                    winner: conflict.winner,
                    isWinnerNewer: conflict.isWinnerNewer
                })),
            backupPath: backupFolder ? this.toRelPath(_path.relative(this.appRoot, backupFolder)) : undefined
        };
    }
    /**
     * The server writes the items the browser, a git pull or another local client of the account saved ("origin" says
     * who). Its version wins, as it always did, but a local change it would overwrite, which the server never got
     * (typed in while the item was being saved elsewhere), is backed up first. With "exact" the folders of the items
     * come whole : a file of one of them the server has no more, which was not changed here since the last sync, is
     * taken away (a file deleted on another computer), one which was changed here stays and is sent with the folder.
     */ async writeServerChangesToDisk(repoFiles, modelName, method, origin, exact = false) {
        const incoming = new Map();
        const local = new Map();
        for (const [relPath, file] of this.getSyncFilesOfServer(repoFiles)){
            incoming.set(relPath, file.state.hash);
            try {
                local.set(relPath, (0, _syncmerge.hashContent)(await _fs.promises.readFile(this.getAbsPath(relPath))));
            } catch (e) {}
        }
        const receivedUnits = await this.getUnitsReceivedByServer(incoming.keys());
        const overwritten = (0, _syncmerge.getLocalChangesOverwrittenByServer)(incoming, local, this.syncState.base, this.syncCategories, receivedUnits);
        let backupFolder;
        if (overwritten.length) {
            backupFolder = this.getNewBackupFolder();
            for (const relPath of overwritten)await this.backupFile(backupFolder, 'local', relPath, await _fs.promises.readFile(this.getAbsPath(relPath)));
            this.warn('overwritten-by-server', `Changed on the server while it was also changed locally, the server version is taken : ${overwritten.join(', ')}. The local version is saved in "${_path.relative(this.appRoot, backupFolder)}".`, overwritten);
        }
        const units = this.getUnitsOfPaths(incoming.keys());
        const removed = exact ? await this.removeFilesGoneFromUnits(units, incoming) : [];
        removed.push(...await this.removeFilesGoneFromReport(incoming));
        const written = await this.writeMemfsJsonToDisk(repoFiles, this.appRoot);
        if (removed.length) this.removeEmptyDirsSync(_path.join(this.appRoot, this.C.src));
        // Both sides are the same now.
        if (this.syncState.base) {
            for (const [relPath, hash] of incoming)this.syncState.base.set(relPath, hash);
            for (const relPath of removed)this.syncState.base.delete(relPath);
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
            ...origin ? {
                origin
            } : {},
            overwritten,
            backupPath: backupFolder ? this.toRelPath(_path.relative(this.appRoot, backupFolder)) : undefined
        }, this.eventsMode ? undefined : this.receivedLines(units, incoming.size, written, removed, origin));
    }
    /**
     * The files of the folders of these items which the server has no more : the ones which were not changed here
     * since they were last the same on both sides are removed ; the others stay (changed here, they are sent with
     * their folder).
     */ async removeFilesGoneFromUnits(units, incoming) {
        const removed = [];
        if (!this.syncState?.base) return removed; // Nothing known of what the server had : nothing is taken away.
        // The folders of these items only : the rest of the folder is not read for a change of a few items.
        const localFiles = await this.readLocalSyncFiles(units.filter((unit)=>this.syncCategories.mergeable.has(unit.category)).map((unit)=>unit.unitPath));
        for (const unit of units){
            if (!this.syncCategories.mergeable.has(unit.category)) continue;
            for (const [relPath, state] of localFiles.states){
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
     */ async removeFilesGoneFromReport(incoming) {
        const folder = `${this.C.src}/${this.C.securityReport}`;
        if (![
            ...incoming.keys()
        ].some((relPath)=>relPath.startsWith(`${folder}/`))) return [];
        const removed = [];
        const localFiles = await this.readLocalSyncFiles([
            folder
        ]);
        for (const [relPath, state] of localFiles.states){
            if (incoming.has(relPath) || this.syncState?.base?.get(relPath) !== state.hash) continue;
            await this.fsRemoveFile(this.getAbsPath(localFiles.diskPaths.get(relPath) || relPath));
            removed.push(relPath);
        }
        return removed;
    }
    /** What is printed of a change the server sent : one line for each item, who made the change, what went. */ receivedLines(units, files, written, removed, origin) {
        const time = this.getCurrentTime();
        const from = ` ← ${this.describeOrigin(origin)}`;
        const lines = [];
        if (!units.length) lines.push(`✓ Receive : [${time}] : ${files} file(s), ${written} written${from}`);
        // A change which only took files away is said by its removals.
        if (written || !removed.length) for (const unit of units)lines.push(`✓ Receive : [${time}] : ${unit.unitPath}${written ? '' : ' (no change)'}${from}`);
        for (const relPath of removed)lines.push(`✓ Remove : [${time}] : ${relPath}${from}`);
        return lines.join('\n');
    }
    /** Who made a change, as the lines of the terminal say it. */ describeOrigin(origin) {
        switch(origin?.kind){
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
    /** A local client, as the lines say it : "Jane (jane@laptop, shop-api)", "jane@laptop (shop-api)". */ describeClient(client) {
        const machine = client.user && client.host ? `${client.user}@${client.host}` : client.host || client.user || 'another computer';
        const where = [
            client.name ? machine : '',
            client.folder
        ].filter(Boolean).join(', ');
        return `${client.name || machine}${where ? ` (${where})` : ''}`;
    }
    /**
     * The server says who syncs the account : this local client and the others with the same sync token. The first
     * time the others are listed, then who comes and who goes.
     */ onLocalClients(clients) {
        if (!Array.isArray(clients)) return;
        const before = this.localClients;
        this.localClients = clients;
        const others = clients.filter((client)=>client.id !== this.clientId);
        const known = new Set((before || []).map((client)=>client.id));
        const now = new Set(clients.map((client)=>client.id));
        const joined = before ? others.filter((client)=>!known.has(client.id)) : others;
        const left = (before || []).filter((client)=>client.id !== this.clientId && !now.has(client.id));
        const count = `${clients.length} local client${clients.length === 1 ? '' : 's'} ${clients.length === 1 ? 'syncs' : 'sync'} this account`;
        const time = this.getCurrentTime();
        const lines = [];
        if (!before && others.length) lines.push(`👥 Local clients : [${time}] : ${count} : ${others.map((client)=>this.describeClient(client)).join(', ')} and this one`);
        else if (before) {
            for (const client of joined)lines.push(`👥 Joined : [${time}] : ${this.describeClient(client)}${client.mode === 'test' || client.mode === 'security' ? ` (npm run ${client.mode})` : ''} · ${count}`);
            for (const client of left)lines.push(`👥 Left : [${time}] : ${this.describeClient(client)} · ${count}`);
        }
        this.emit({
            type: 'clients',
            you: this.clientId,
            clients,
            joined: before ? joined : [],
            left
        }, this.eventsMode || this.testMode || !lines.length ? undefined : lines.join('\n'));
    }
    /** The items the files belong to, each once, in the order of the files. */ getUnitsOfPaths(relPaths) {
        const units = new Map();
        for (const relPath of relPaths){
            const unit = (0, _syncmerge.getUnitOfPath)(relPath, this.syncCategories);
            if (unit && !units.has(unit.unitPath)) units.set(unit.unitPath, unit);
        }
        return [
            ...units.values()
        ];
    }
    /**
     * Items of these files whose folder on the disk is exactly what the server confirmed receiving (see
     * "onLocalChangesApplied"). Their local change is not lost when the server overwrites them : the server has it.
     */ async getUnitsReceivedByServer(relPaths) {
        const unitPaths = new Set();
        for (const relPath of relPaths){
            const unitPath = (0, _syncmerge.getUnitOfPath)(relPath, this.syncCategories)?.unitPath;
            if (unitPath && this.syncState.pushed.has(unitPath)) unitPaths.add(unitPath);
        }
        const received = new Set();
        for (const unitPath of unitPaths){
            try {
                const files = await this.serializeFolderWithBinary(this.getAbsPath(unitPath), this.getRepoKey(unitPath));
                if (this.getUnitHashOfFiles(files) === this.syncState.pushed.get(unitPath)) received.add(unitPath);
            } catch (e) {}
        }
        return received;
    }
    /**
     * Files of the data of the server the local client keeps : "src" & "tsconfig.json", by their path from the root.
     * A file the local client never reads from the disk ("isIgnoredPath" : "public/.well-known/…" of an SSR website)
     * is left out too, or it would look deleted locally on every sync.
     */ getSyncFilesOfServer(repoFiles) {
        const files = new Map();
        for (const [repoKey, file] of Object.entries(repoFiles || {})){
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (!relPath || (0, _syncmerge.isIgnoredPath)(relPath)) continue;
            files.set(relPath, {
                file,
                state: {
                    hash: (0, _syncmerge.hashContent)(Buffer.from(file.content, 'base64')),
                    updatedAt: file.updatedAt
                }
            });
        }
        return files;
    }
    /**
     * Same files on the disk. "diskPaths" keeps the names as the disk spells them, the keys are normalized like the ones of
     * the server. "folders" : the files of these folders only ("src/custom_apis/Orders"), else every file of "src" and
     * tsconfig.json.
     */ async readLocalSyncFiles(folders) {
        const localFiles = {
            states: new Map(),
            diskPaths: new Map()
        };
        const relPaths = [];
        const walk = async (absDir, relDir)=>{
            let entries = [];
            try {
                entries = await _fs.promises.readdir(absDir, {
                    withFileTypes: true
                });
            } catch (e) {
                return;
            }
            for (const entry of entries){
                if ((0, _syncmerge.isIgnoredName)(entry.name)) continue;
                const relPath = `${relDir}/${entry.name}`;
                if (entry.isDirectory()) await walk(_path.join(absDir, entry.name), relPath);
                else if (entry.isFile()) relPaths.push(relPath);
            }
        };
        if (folders) {
            for (const folder of folders)await walk(this.getAbsPath(folder), folder);
        } else {
            await walk(_path.join(this.appRoot, this.C.src), this.C.src);
            if (this.fsExistsSync(_path.join(this.appRoot, this.C.tsConfigJson))) relPaths.push(this.C.tsConfigJson);
        }
        const BATCH_SIZE = 200;
        for(let i = 0; i < relPaths.length; i += BATCH_SIZE){
            await Promise.all(relPaths.slice(i, i + BATCH_SIZE).map(async (relPath)=>{
                const absPath = this.getAbsPath(relPath);
                try {
                    const [content, stats] = await Promise.all([
                        _fs.promises.readFile(absPath),
                        _fs.promises.stat(absPath)
                    ]);
                    const key = relPath.normalize('NFC');
                    localFiles.states.set(key, {
                        hash: (0, _syncmerge.hashContent)(content),
                        mtimeMs: stats.mtimeMs
                    });
                    localFiles.diskPaths.set(key, relPath);
                } catch (e) {}
            }));
        }
        return localFiles;
    }
    /**
     * "/repo/src/Custom APIs/Hello/Hello.ts" → "src/Custom APIs/Hello/Hello.ts". Null for the files the local client does
     * not keep, and for a path which would leave the folder (see "isSafeRelPath").
     */ getRelPathOfRepoKey(repoKey) {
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
     */ isSafeRelPath(relPath) {
        if (relPath !== this.C.tsConfigJson && !relPath.startsWith(`${this.C.src}/`)) return false;
        const parts = relPath.split('/');
        const forbidden = process.platform === 'win32' ? /[\\:\x00-\x1f]/ : /[\\\x00-\x1f]/;
        if (parts.some((part)=>!part || part === '.' || part === '..' || forbidden.test(part))) return false;
        const root = _path.resolve(this.appRoot);
        return _path.resolve(root, ...parts).startsWith(root + _path.sep);
    }
    getRepoKey(relPath) {
        return `/${this.C.repo}/${relPath}`;
    }
    getAbsPath(relPath) {
        return _path.join(this.appRoot, ...relPath.split('/'));
    }
    /** Path from the root of the local client, the way the merge & the server spell it : "/" & normalized unicode. */ toRelPath(filePath) {
        return filePath.split(_path.sep).join('/').normalize('NFC');
    }
    getUnitHashOfFiles(repoFiles) {
        const fileHashes = new Map();
        for (const [repoKey, file] of Object.entries(repoFiles)){
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (relPath) fileHashes.set(relPath, (0, _syncmerge.hashContent)(Buffer.from(file.content, 'base64')));
        }
        return (0, _syncmerge.hashUnit)(fileHashes);
    }
    /**
     * Sends the folders of items of one category. The hash of every item sent is kept until the server answers, see
     * "onLocalChangesApplied". "shouldReplaceAllItemsOfCategory" is always false : deletions go by "deleteUnitsOnServer".
     */ sendChangedFoldersToServer(category, folderChangedObj, unitHashes) {
        const requestId = _crypto.randomUUID();
        if (unitHashes.size && this.serverSupportsMerge) {
            const fileHashes = new Map();
            for (const [repoKey, file] of Object.entries(folderChangedObj)){
                const relPath = this.getRelPathOfRepoKey(repoKey);
                if (relPath) fileHashes.set(relPath, (0, _syncmerge.hashContent)(Buffer.from(file.content, 'base64')));
            }
            this.pendingChanges.set(requestId, {
                isDeletion: false,
                unitHashes,
                fileHashes
            });
            // Until the server says it saved them, the disk is the only place which has them.
            for (const unitPath of unitHashes.keys())this.syncState?.unsaved.set(unitPath, '');
            this.saveSyncStateSoon();
        }
        this.sendToServer({
            objType: "LC_DATA_REQ_RES",
            localClientWSReqRes: {
                eventType: "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM",
                folderChangedOnLocalSystem: folderChangedObj,
                category,
                shouldReplaceAllItemsOfCategory: false,
                requestId,
                foldersOnDisk: this.getFoldersOnDisk(category)
            }
        });
    }
    /**
     * The folders of the items of a category which are on the disk now : the server tells a renamed folder (its old one is
     * gone) from a copied one (both are there) by them.
     */ getFoldersOnDisk(category) {
        try {
            return _fs.readdirSync(_path.join(this.appRoot, this.C.src, category), {
                withFileTypes: true
            }).filter((entry)=>entry.isDirectory() && !(0, _syncmerge.isIgnoredName)(entry.name)).map((entry)=>entry.name.normalize('NFC'));
        } catch (e) {
            return [];
        }
    }
    /** Items the full sync found changed locally, one message per category, the way the server saves them. */ async sendUnitsToServer(units) {
        for (const [category, unitsOfCategory] of this.groupUnitsByCategory(units)){
            const folderChangedObj = {};
            const unitHashes = new Map();
            for (const unit of unitsOfCategory){
                const files = await this.serializeFolderWithBinary(this.getAbsPath(unit.unitPath), this.getRepoKey(unit.unitPath));
                Object.assign(folderChangedObj, files);
                unitHashes.set(unit.unitPath, this.getUnitHashOfFiles(files));
            }
            this.sendChangedFoldersToServer(category, folderChangedObj, unitHashes);
        }
    }
    deleteUnitsOnServer(units) {
        for (const [category, unitsOfCategory] of this.groupUnitsByCategory(units)){
            const requestId = _crypto.randomUUID();
            this.pendingChanges.set(requestId, {
                isDeletion: true,
                unitHashes: new Map(unitsOfCategory.map((unit)=>[
                        unit.unitPath,
                        ''
                    ])),
                fileHashes: new Map()
            });
            this.emit({
                type: 'delete',
                category,
                unitPaths: unitsOfCategory.map((unit)=>unit.unitPath)
            });
            this.sendToServer({
                objType: "LC_DATA_REQ_RES",
                localClientWSReqRes: {
                    eventType: "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM",
                    category,
                    deletedFolders: unitsOfCategory.map((unit)=>this.getRepoKey(unit.unitPath)),
                    requestId,
                    foldersOnDisk: this.getFoldersOnDisk(category)
                }
            });
        }
    }
    groupUnitsByCategory(units) {
        const unitsByCategory = new Map();
        for (const unit of units){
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
     */ async onLocalChangesApplied(serverResp) {
        const errors = (serverResp.errors || []).map((error)=>error?.message || JSON.stringify(error));
        if (!this.eventsMode) for (const error of errors)console.log(`${this.orangeStart}✗ Not applied on server : ${error}${this.colorEnd}`);
        const applied = serverResp.response?.eventData || {};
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
                    errors
                });
            }
            return;
        }
        this.pendingChanges.delete(applied.requestId);
        const failedFolders = new Set(applied.failedFolders || []);
        const errorsOfFolder = new Map((applied.failures || []).map((failure)=>[
                failure.folder,
                failure.errors || []
            ]));
        const appliedUnitPaths = [];
        const failedUnitPaths = [];
        let isNewItemSaved = false;
        for (const [unitPath, unitHash] of pendingChange.unitHashes){
            const isFailed = applied.isFailed || failedFolders.has(unitPath);
            (isFailed ? failedUnitPaths : appliedUnitPaths).push(unitPath);
            if (this.testMode) this.testMode.notApplied = [
                ...this.testMode.notApplied.filter((kept)=>kept !== unitPath),
                ...isFailed ? [
                    unitPath
                ] : []
            ];
            if (pendingChange.isDeletion) {
                this.syncState.unsaved.delete(unitPath);
                if (!this.syncState.base) continue;
                for (const relPath of [
                    ...this.syncState.base.keys()
                ]){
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
            } catch (e) {
                console.error('Unable to write what the server made of a change', e);
            }
        }
        for (const unitPath of pendingChange.unitHashes.keys())this.unusedSettings.delete(unitPath);
        for (const { folder, message } of applied.warnings || []){
            this.unusedSettings.set(folder, [
                ...this.unusedSettings.get(folder) || [],
                message
            ]);
            this.warn('not-used', `${folder} : ${message}`, [
                folder
            ]);
        }
        this.writeRefusedItems();
        this.saveSyncStateSoon();
        const time = this.getCurrentTime();
        const lines = [
            ...appliedUnitPaths.map((unitPath)=>`✓ ${pendingChange.isDeletion ? 'Deleted' : 'Saved'} on server : [${time}] : ${unitPath}`),
            ...failedUnitPaths.map((unitPath)=>`${this.orangeStart}✗ Not ${pendingChange.isDeletion ? 'deleted' : 'saved'} on server : [${time}] : ${unitPath}${this.colorEnd}`)
        ];
        this.emit({
            type: 'applied',
            requestId: applied.requestId,
            category: applied.category || '',
            isDeletion: pendingChange.isDeletion,
            applied: appliedUnitPaths,
            failed: failedUnitPaths,
            isFailed: !!applied.isFailed,
            errors
        }, this.eventsMode || this.testMode || !lines.length ? undefined : lines.join('\n'));
        if (isNewItemSaved) await this.sendRefusedItemsAgain();
        // A run of the test cases waits for the items its sync sent.
        if (this.testMode?.waitingForSync && !this.pendingChanges.size) this.startTestRunAfterSync();
    }
    /**
     * What the server made of the items it saved, in the files of the person : the "guid" of a new one, a new one for a copy
     * ("written"), and the folder it is kept in when that is another one ("moved"). A file is written only while it still
     * holds what was sent : what was typed in meanwhile stays, and is sent with its own save.
     */ async takeWhatTheServerWrote(applied, sent, savedUnitPaths) {
        const saved = new Set(savedUnitPaths);
        const written = new Map();
        for (const [repoKey, file] of Object.entries(applied.written || {})){
            const relPath = this.getRelPathOfRepoKey(repoKey);
            if (relPath && !(0, _syncmerge.isIgnoredPath)(relPath)) written.set(relPath, file);
        }
        const isAsSent = async (relPath)=>{
            try {
                return (0, _syncmerge.hashContent)(await _fs.promises.readFile(this.getAbsPath(relPath))) === sent.fileHashes.get(relPath);
            } catch (e) {
                return false;
            }
        };
        for (const [from, to] of Object.entries(applied.moved || {})){
            if (!saved.has(from) || !this.isSafeRelPath(`${to}/_`)) continue;
            const files = new Map([
                ...written
            ].filter(([relPath])=>relPath.startsWith(`${to}/`)));
            for (const relPath of files.keys())written.delete(relPath);
            const local = await this.readLocalSyncFiles([
                from
            ]);
            const ofFolder = [
                ...sent.fileHashes
            ].filter(([relPath])=>relPath.startsWith(`${from}/`));
            const isWhole = local.states.size === ofFolder.length && ofFolder.every(([relPath, hash])=>local.states.get(relPath)?.hash === hash);
            // Another item has the folder already, or something changed meanwhile : the next sync sorts it out.
            const isTaken = this.getFoldersOnDisk(from.split('/')[1]).includes(to.split('/').pop());
            if (!files.size || !isWhole || isTaken) continue;
            for (const relPath of local.states.keys())await this.fsRemoveFile(this.getAbsPath(local.diskPaths.get(relPath) || relPath));
            this.removeEmptyDirsSync(this.getAbsPath(from));
            await this.writeMemfsJsonToDisk(Object.fromEntries([
                ...files
            ].map(([relPath, file])=>[
                    this.getRepoKey(relPath),
                    file
                ])), this.appRoot);
            this.syncState.pushed.delete(from);
            if (this.syncState.base) {
                for (const relPath of [
                    ...this.syncState.base.keys()
                ])if (relPath.startsWith(`${from}/`)) this.syncState.base.delete(relPath);
                for (const [relPath, file] of files)this.syncState.base.set(relPath, (0, _syncmerge.hashContent)(Buffer.from(file.content, 'base64')));
            }
            if (!this.eventsMode && !this.testMode) console.log(`✓ Moved : [${this.getCurrentTime()}] : ${from} → ${to} (its name on the server)`);
        }
        const changedUnits = new Set();
        for (const [relPath, file] of written){
            const unitPath = (0, _syncmerge.getUnitOfPath)(relPath, this.syncCategories)?.unitPath;
            if (!unitPath || !saved.has(unitPath) || !await isAsSent(relPath)) continue;
            await this.writeMemfsJsonToDisk({
                [this.getRepoKey(relPath)]: file
            }, this.appRoot);
            sent.fileHashes.set(relPath, (0, _syncmerge.hashContent)(Buffer.from(file.content, 'base64')));
            changedUnits.add(unitPath);
        }
        for (const unitPath of changedUnits){
            this.syncState.pushed.set(unitPath, (0, _syncmerge.hashUnit)(new Map([
                ...sent.fileHashes
            ].filter(([relPath])=>relPath.startsWith(`${unitPath}/`)))));
        }
    }
    // <editor-fold desc="Items the server did not save">
    /** After a full sync : the items it sends again stay noted until the server says it saved them, the others are settled. */ forgetSettledItems(plan) {
        const sent = new Set(plan.pushUnits.map((unit)=>unit.unitPath));
        for (const unitPath of [
            ...this.syncState.unsaved.keys()
        ])if (!sent.has(unitPath)) this.syncState.unsaved.delete(unitPath);
        this.unusedSettings.clear();
        this.writeRefusedItems();
    }
    getErrorsPath() {
        return _path.join(this.appRoot, this.C.localClientDir, this.C.errorsFile);
    }
    /**
     * ".local-client/errors.md" : the items the server refused, with what it said, and what it did not use of the ones it
     * saved. A coding agent never sees the terminal "npm run start" runs in. The file is there only while it says something.
     */ writeRefusedItems() {
        if (!this.syncState) return;
        const refused = [
            ...this.syncState.unsaved
        ].filter(([, message])=>!!message);
        const errorsPath = this.getErrorsPath();
        const line = (unitPath, message)=>`- \`${unitPath}\` : ${message.replace(/\s*\n\s*/g, ' ')}`;
        try {
            if (!refused.length && !this.unusedSettings.size) {
                _fs.rmSync(errorsPath, {
                    force: true
                });
                return;
            }
            const lines = [];
            if (refused.length) {
                lines.push('# Not saved on the server', '', 'The server refused these items of this folder : they are on this computer only. Fix what it says and save the file again.', '', ...refused.map(([unitPath, message])=>line(unitPath, message)), '');
            }
            if (this.unusedSettings.size) {
                lines.push('# Saved, but not used', '', 'The server saved these items without the settings named here : another file gives them. The next full sync writes the file again as the server has it.', '', ...[
                    ...this.unusedSettings
                ].flatMap(([unitPath, messages])=>messages.map((message)=>line(unitPath, message))), '');
            }
            const text = lines.join('\n');
            if (this.fsExistsSync(errorsPath) && _fs.readFileSync(errorsPath, 'utf8') === text) return;
            _fs.mkdirSync(_path.dirname(errorsPath), {
                recursive: true
            });
            _fs.writeFileSync(errorsPath, text);
        } catch (e) {}
    }
    /** The items a local client of this folder could not save, before a run which takes what the server has. */ printRefusedItems() {
        let text = '';
        try {
            text = _fs.readFileSync(this.getErrorsPath(), 'utf8');
        } catch (e) {}
        const items = text.split('\n').filter((line)=>line.startsWith('- '));
        if (!items.length) return;
        console.log(`${this.orangeStart}⚠ The last sync left something to fix (${this.C.localClientDir}/${this.C.errorsFile}) :${this.colorEnd}`);
        for (const item of items)console.log(`${this.orangeStart}  ${item}${this.colorEnd}`);
    }
    /** An item the server had before this local client sent what is being answered now. */ isKnownItem(unitPath) {
        if (this.syncState.pushed.has(unitPath)) return true;
        for (const relPath of this.syncState.base?.keys() || [])if (relPath.startsWith(`${unitPath}/`)) return true;
        return false;
    }
    /**
     * An item can be refused because another one was not there yet (a test case before its class) : when the server has
     * a new item, the refused ones are sent again.
     */ async sendRefusedItemsAgain() {
        const units = [
            ...this.syncState.unsaved
        ].filter(([unitPath, message])=>!!message && this.fsExistsSync(this.getAbsPath(unitPath))).map(([unitPath])=>(0, _syncmerge.getUnitOfPath)(`${unitPath}/_`, this.syncCategories)).filter((unit)=>!!unit);
        if (units.length) await this.sendUnitsToServer(units);
    }
    // </editor-fold>
    /** True when at least one item of a merged category is still on the disk. */ hasAnyLocalUnit() {
        for (const category of this.syncCategories.mergeable){
            const categoryPath = _path.join(this.appRoot, this.C.src, category);
            try {
                if (_fs.readdirSync(categoryPath).some((name)=>!(0, _syncmerge.isIgnoredName)(name))) return true;
            } catch (e) {}
        }
        return false;
    }
    // <editor-fold desc="Sync state">
    /**
     * ".local-client/sync-state.json" : the hash of every file when it was last the same on both sides (the base of the
     * merge) & the items the server confirmed receiving after that. It belongs to one server & one user, a state of
     * another one is not used : the next full sync is then a first sync.
     */ /** ".local-client/running.json" : the process of "npm run start" in this folder, which "npm run test" finds. */ getRunningPath() {
        return _path.join(this.appRoot, this.C.localClientDir, 'running.json');
    }
    /** "npm run start" runs here : "npm run test" leaves the sync to it. */ markRunning() {
        try {
            _fs.mkdirSync(_path.join(this.appRoot, this.C.localClientDir), {
                recursive: true
            });
            _fs.writeFileSync(this.getRunningPath(), JSON.stringify({
                pid: process.pid,
                startedAt: Date.now(),
                renewed: true
            }));
        } catch (e) {}
        // A mark which is not renewed is one of a process which was killed : the system gives its number to another one.
        clearInterval(this.runningTimer);
        this.runningTimer = setInterval(()=>{
            const now = new Date();
            _fs.utimes(this.getRunningPath(), now, now, ()=>undefined);
        }, this.runningMarkMs);
        this.runningTimer.unref?.();
    }
    unmarkRunning() {
        clearInterval(this.runningTimer);
        try {
            const running = JSON.parse(_fs.readFileSync(this.getRunningPath(), 'utf8'));
            if (running?.pid === process.pid) _fs.rmSync(this.getRunningPath(), {
                force: true
            });
        } catch (e) {}
    }
    /** Another process of "npm run start" runs in this folder (its mark names a process which is there). */ isAnotherClientRunning() {
        return !!this.getAnotherClient();
    }
    /** The process of "npm run start" which runs in this folder already. Null when there is none but this one. */ getAnotherClient() {
        let running;
        let renewedAt;
        try {
            running = JSON.parse(_fs.readFileSync(this.getRunningPath(), 'utf8'));
            renewedAt = _fs.statSync(this.getRunningPath()).mtimeMs;
        } catch (e) {
            return null;
        }
        const pid = running?.pid;
        if (!Number.isInteger(pid) || pid <= 0 || pid === process.pid) return null;
        // Left by a process which was killed : before the computer was started again, or not renewed any more.
        if (running.startedAt < Date.now() - _os.uptime() * 1000 - 60_000) return null;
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
            unsaved: new Map()
        };
        try {
            const stateFile = JSON.parse(_fs.readFileSync(this.getSyncStatePath(), {
                encoding: 'utf8'
            }));
            if (stateFile?.version === 1 && stateFile.serverKey === this.syncState.serverKey && stateFile.base && typeof stateFile.base === 'object') {
                this.syncState.base = new Map(Object.entries(stateFile.base));
                this.syncState.pushed = new Map(Object.entries(stateFile.pushed || {}));
                this.syncState.unsaved = new Map(Object.entries(stateFile.unsaved || {}));
            }
        } catch (e) {}
    }
    /** Written to a temporary file which then replaces the state, so a state is never half written. */ saveSyncState() {
        clearTimeout(this.saveSyncStateTimer);
        this.saveSyncStateTimer = null;
        if (!this.syncState?.base) return; // Nothing is known until the first full sync.
        const stateFile = {
            version: 1,
            serverKey: this.syncState.serverKey,
            base: Object.fromEntries(this.syncState.base),
            pushed: Object.fromEntries(this.syncState.pushed),
            unsaved: Object.fromEntries(this.syncState.unsaved)
        };
        const statePath = this.getSyncStatePath();
        try {
            _fs.mkdirSync(_path.dirname(statePath), {
                recursive: true
            });
            _fs.writeFileSync(`${statePath}.tmp`, JSON.stringify(stateFile));
            _fs.renameSync(`${statePath}.tmp`, statePath);
        } catch (e) {
            console.error(`Unable to save the sync state in "${statePath}"`, e);
        }
    }
    saveSyncStateSoon() {
        if (this.saveSyncStateTimer) return;
        this.saveSyncStateTimer = setTimeout(()=>this.saveSyncState(), this.saveStateDelayMs);
    }
    getSyncStatePath() {
        return _path.join(this.appRoot, this.C.localClientDir, this.C.syncStateFile);
    }
    getServerKey() {
        return `${this.config.webSocketURL}|${this.config.adminUserPath}`;
    }
    // </editor-fold>
    // <editor-fold desc="Backups">
    /** ".local-client/backups/<date time>" : "local" holds the local versions which were replaced, "server" the server ones. */ getNewBackupFolder() {
        const backupsPath = _path.join(this.appRoot, this.C.localClientDir, this.C.backups);
        const name = new Date().toISOString().replace(/\.\d+Z$/, '').replace(/:/g, '-');
        let backupFolder = _path.join(backupsPath, name);
        for(let i = 2; this.fsExistsSync(backupFolder); i++)backupFolder = _path.join(backupsPath, `${name}_${i}`);
        return backupFolder;
    }
    async backupFile(backupFolder, side, relPath, content) {
        const backupPath = _path.join(backupFolder, side, ...relPath.split('/'));
        await _fs.promises.mkdir(_path.dirname(backupPath), {
            recursive: true
        });
        await _fs.promises.writeFile(backupPath, content);
    }
    removeOldBackups() {
        const backupsPath = _path.join(this.appRoot, this.C.localClientDir, this.C.backups);
        const removeBefore = Date.now() - this.backupRetentionDays * 24 * 60 * 60 * 1000;
        try {
            for (const name of _fs.readdirSync(backupsPath)){
                const backupFolder = _path.join(backupsPath, name);
                if (_fs.statSync(backupFolder).mtimeMs >= removeBefore) continue;
                _fs.rmSync(backupFolder, {
                    recursive: true,
                    force: true
                });
            }
        } catch (e) {}
    }
    // </editor-fold>
    /**
     * An item both sides changed is printed like any other change when the newer change won : it is sent (already listed
     * with "pushUnits") or received, and the version it replaced is in the backup. Only a winner which is not known to
     * be newer is a warning.
     */ printSyncPlan(plan, backupFolder, isFirstSync) {
        const time = this.getCurrentTime();
        if (!this.eventsMode) {
            if (plan.writeLocal.length || plan.deleteLocal.length) console.log(`✓ Receive : [${time}] : ${plan.writeLocal.length} file(s) written, ${plan.deleteLocal.length} file(s) removed`);
            for (const conflict of plan.conflicts){
                if (conflict.winner === 'server' && conflict.isWinnerNewer) console.log(`✓ Receive : [${time}] : ${conflict.unit.unitPath} (changed on the server)`);
            }
            for (const unit of plan.pushUnits)console.log(`✓ Send : [${time}] : ${unit.unitPath} (changed locally)`);
            for (const unit of plan.deleteUnits)console.log(`✓ Delete : [${time}] : ${unit.unitPath} (deleted locally)`);
        }
        const undatedUnitPaths = plan.conflicts.filter((conflict)=>!conflict.isWinnerNewer).map((conflict)=>conflict.unit.unitPath);
        if (undatedUnitPaths.length) this.warn('undated-conflict', `Changed locally & on the server, it is not known which change is newer so the server version is taken : ${undatedUnitPaths.join(', ')}.`, undatedUnitPaths);
        if (plan.restoredUnits.length) this.printRestoredUnits(plan.restoredUnits);
        if (!backupFolder) return;
        const backupPath = _path.relative(this.appRoot, backupFolder);
        if (isFirstSync) this.warn('first-sync-backup', `First sync of this folder : the server version is taken, the local files which differed are saved in "${backupPath}".`);
        else if (!this.eventsMode) console.log(`💾 Backup : [${time}] : previous versions are kept in "${backupPath}"`);
    }
    printRestoredUnits(units) {
        const unitPaths = units.map((unit)=>unit.unitPath);
        this.warn('restored', `Deleted locally but written back from the server : ${unitPaths.join(', ')}. Deleting the admin user, every item of a category, or more than ${this.maxUnitDeletions} items at once is not done from here, delete them in the browser.`, unitPaths);
    }
    /**
     * appRoot = /home/me/shop
     * projectDirectory = /home/me/shop-lc
     *
     * /repo/src/API users/Default/Default.yaml
     * /home/me/shop/src/API users/Default/Default.yaml
     */ async performFullSync(serverResp) {
        // fs.rmSync(path.join(this.appRoot, this.C.src), {
        //     recursive: true,
        //     force: true,
        // });
        // this.fsMkDirSync(path.join(this.appRoot, this.C.src), { recursive: true });
        const allExistingFiles = await this.buildUnixPathMap(_path.join(this.appRoot, this.C.src));
        const filesRepository = serverResp.response.eventData;
        const repoPrefix = `/${this.C.repo}`;
        const appRootUnix = this.appRoot.split(_path.sep).join('/');
        let removed = 0;
        for (const [key, value] of allExistingFiles){
            const compareKey = key.replace(appRootUnix, repoPrefix);
            if (!filesRepository[compareKey]) {
                const filePathRepoRemoved = compareKey.replace(`/${this.C.repo}`, '');
                const resolvedPath = _path.join(this.appRoot, filePathRepoRemoved.replace(/^\//, ''));
                await this.fsRemoveFile(resolvedPath);
                removed++;
                if (this.EL) console.log(`✓ Remove : [${this.getCurrentTime()}] : ${resolvedPath.replace(this.appRoot, '')}`);
            }
        }
        const written = await this.writeMemfsJsonToDisk(filesRepository, this.appRoot);
        this.removeEmptyDirsSync(_path.join(this.appRoot, this.C.src));
        return {
            isFirstSync: this.fullSyncCounter === 1,
            merge: false,
            written,
            removed,
            sent: [],
            deleted: [],
            restored: [],
            conflicts: []
        };
    }
    /** Writes the files of "src" & "tsconfig.json" which differ from the disk. Returns how many were written. */ async writeMemfsJsonToDisk(jsonData, targetRoot) {
        const BATCH_SIZE = 1000;
        let batch = [];
        let written = 0;
        const flushBatch = async ()=>{
            if (batch.length > 0) {
                await Promise.all(batch);
                batch = [];
            }
        };
        const refused = [];
        for (const [filePath, contentObjTemp] of Object.entries(jsonData)){
            // "src" & tsconfig.json, inside the folder : a path which would leave it is never written.
            const relPath = this.getRelPathOfRepoKey(filePath);
            if (!relPath) {
                if (filePath.startsWith(`/${this.C.repo}/${this.C.src}/`) || filePath.endsWith(this.C.tsConfigJson)) refused.push(filePath);
                continue;
            }
            const contentObj = contentObjTemp;
            const filePathRepoRemoved = `/${relPath}`;
            if (this.skipFileWritingForLocal[filePathRepoRemoved]) continue;
            const resolvedPath = this.getAbsPath(relPath);
            const dir = _path.dirname(resolvedPath);
            const task = async ()=>{
                // The events of what is written here are the local client's own : they are not sent back (see "isOwnChange").
                this.rememberOwnDirsOf(resolvedPath);
                await this.fsMkDir(dir, {
                    recursive: true
                });
                const isFileContentSame = await this.fsIsFileContentSame(targetRoot, resolvedPath, contentObj.content);
                if (!isFileContentSame) {
                    const normalizedBase64 = this.normalizeEOLBase64(contentObj.content);
                    this.rememberOwnWrite(resolvedPath, Buffer.from(normalizedBase64, 'base64'));
                    await this.fsWriteFile(resolvedPath, normalizedBase64, {
                        encoding: 'base64'
                    });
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
    removeEmptyDirsSync(dirPathParam) {
        const dirPathNormal = this.normalizePath(dirPathParam);
        if (!this.fsExistsSync(dirPathNormal)) return false;
        const entries = _fs.readdirSync(dirPathNormal);
        let isEmpty = true;
        const metadataFiles = [];
        for (const entry of entries){
            const fullPath = _path.join(dirPathNormal, entry);
            const stat = _fs.statSync(fullPath);
            if (stat.isDirectory()) {
                const removed = this.removeEmptyDirsSync(fullPath);
                if (!removed) isEmpty = false;
            } else if (this.osMetadataFiles.has(entry)) metadataFiles.push(fullPath);
            else isEmpty = false;
        }
        if (isEmpty) {
            for (const metadataFile of metadataFiles)_fs.unlinkSync(metadataFile); // A folder with only these in it is empty.
            // Its event is the local client's own : an empty folder taken away deletes no item (see "isOwnChange").
            this.rememberOwnChange(dirPathNormal, {
                kind: 'removedDir',
                at: Date.now()
            });
            _fs.rmdirSync(dirPathNormal);
            return true;
        }
        return false;
    }
    async readDirCustom(dirPath, options) {
        if (!this.fsExistsSync(dirPath)) return [];
        if (!_fs.statSync(dirPath).isDirectory()) return [];
        return await this.fsReadDir(dirPath, options);
    }
    normalizePath(mixedPath) {
        return _path.normalize(mixedPath);
    }
    // Both methods operate on base64 strings to avoid Buffer type dependency.
    // atob/btoa are safe for EOL normalization because \r (0x0D) and \n (0x0A)
    // are never part of multi-byte UTF-8 sequences.
    normalizeEOLBase64(base64Content) {
        const binary = atob(base64Content);
        // Skip binary files (null byte detection)
        for(let i = 0; i < Math.min(binary.length, 8000); i++){
            if (binary.charCodeAt(i) === 0) return base64Content;
        }
        const eol = _path.sep === '\\' ? '\r\n' : '\n';
        return btoa(binary.replace(/\r\n/g, '\n').replace(/\r/g, '\n').replace(/\n/g, eol));
    }
    normalizeEOLToLFBase64(base64Content) {
        const binary = atob(base64Content);
        for(let i = 0; i < Math.min(binary.length, 8000); i++){
            if (binary.charCodeAt(i) === 0) return base64Content;
        }
        return btoa(binary.replace(/\r\n/g, '\n').replace(/\r/g, '\n'));
    }
    fsExistsSync(pathParam) {
        const normalPath = _path.normalize(pathParam);
        return _fs.existsSync(normalPath);
    }
    async fsReadDir(pathParam, options) {
        const normalPath = _path.normalize(pathParam);
        return await _fs.promises.readdir(normalPath, options);
    }
    async fsMkDir(pathParam, options) {
        const normalPath = _path.normalize(pathParam);
        return await _fs.promises.mkdir(normalPath, options);
    }
    fsMkDirSync(pathParam, options) {
        const normalPath = _path.normalize(pathParam);
        return _fs.mkdirSync(normalPath, options);
    }
    async fsReadFile(pathParam, options) {
        const normalPath = _path.normalize(pathParam);
        return await _fs.promises.readFile(normalPath, options);
    }
    async fsWriteFile(pathParam, data, options) {
        const normalPath = _path.normalize(pathParam);
        return await _fs.promises.writeFile(normalPath, data, options);
    }
    /**
     * Whether a file or a folder of this folder is on the disk by exactly this name : the disks of macOS and Windows find
     * "orders" when it is called "Orders".
     */ fsExistsByName(absPath) {
        if (!this.fsExistsSync(absPath)) return false;
        const root = _path.normalize(this.appRoot);
        for(let at = _path.normalize(absPath); at.startsWith(root + _path.sep); at = _path.dirname(at)){
            const name = _path.basename(at).normalize('NFC');
            try {
                if (!_fs.readdirSync(_path.dirname(at)).some((entry)=>entry.normalize('NFC') === name)) return false;
            } catch (e) {
                return false;
            }
        }
        return true;
    }
    async fsRemoveFile(filePath) {
        const normalPath = _path.normalize(filePath);
        this.rememberOwnChange(normalPath, {
            kind: 'removed',
            at: Date.now()
        });
        return await _fs.promises.unlink(normalPath);
    }
    /**
     * It will take care of file exists or not
     */ async fsIsFileContentSame(targetRoot, resolvedPath, newBase64Content) {
        if (this.fsExistsSync(resolvedPath)) {
            try {
                const existing = await this.fsReadFile(resolvedPath);
                let existingBase64;
                if (typeof Buffer !== 'undefined' && Buffer.isBuffer(existing)) existingBase64 = existing.toString('base64');
                else existingBase64 = Buffer.from(existing, 'utf8').toString('base64');
                if (this.normalizeEOLToLFBase64(existingBase64) === this.normalizeEOLToLFBase64(newBase64Content)) {
                    if (this.EL) console.log(`→ Skip (unchanged) : [${this.getCurrentTime()}] : ${resolvedPath.replace(targetRoot, '')}`);
                    return true; // no-op when contents identical
                } else return false;
            } catch (e) {
                return false;
            }
        } else return false;
    }
    async fsLink(pathSourceParam, pathTargetParam) {
        const pathSourceParamNormal = _path.normalize(pathSourceParam);
        const pathTargetParamNormal = _path.normalize(pathTargetParam);
        try {
            return await _fs.promises.link(pathSourceParamNormal, pathTargetParamNormal);
        } catch (e) {
            console.warn(e);
        }
    }
    /**
     * Recursively read a directory and return an object whose keys are absolute
     * file paths in UNIX format (forward slashes) and values are `true`.
     * Works consistently on Windows by normalizing separators to '/'.
     */ async buildUnixPathMap(dirPath) {
        const results = new Map();
        const baseAbs = _path.resolve(dirPath);
        const walk = async (current)=>{
            let entries = [];
            try {
                entries = await _fs.promises.readdir(current, {
                    withFileTypes: true
                });
            } catch (e) {
                return;
            }
            for (const ent of entries){
                const full = _path.join(current, ent.name);
                if (ent.isDirectory()) {
                    await walk(full);
                } else {
                    const unixPath = full.split(_path.sep).join('/');
                    results.set(unixPath, true);
                }
            }
        };
        await walk(baseAbs);
        return results;
    }
    /** Ctrl+C during a run : the server stops after the file it is in, this process leaves at once. */ cancelTestRun() {
        this.testMode.finished = true;
        console.log(`${this.orangeStart}Cancelling the run...${this.colorEnd}`);
        try {
            this.sendToServer({
                objType: "LC_DATA_REQ_RES",
                localClientWSReqRes: {
                    eventType: "LC_CANCEL_TEST_RUN",
                    runId: this.testMode.runId
                }
            });
        } catch (e) {}
        setTimeout(()=>this.shutdownAndExit(130).then(), 300);
    }
    async shutdownAndExit(code = 0, reason = '') {
        if (this.shuttingDown) return;
        this.shuttingDown = true;
        this.emit({
            type: 'exit',
            code,
            reason
        });
        try {
            this.saveSyncState(); // A save which is still waiting for its timer.
            this.unmarkRunning();
            if (this.testMode?.syncTimer) clearTimeout(this.testMode.syncTimer);
            if (this.watcher) await this.watcher.close();
        } catch (err) {
            console.error('Error during shutdown', err);
        } finally{
            // force exit after short delay in case something hangs
            setTimeout(()=>process.exit(code), this.exitDelayMs);
        }
    }
    addProcessHooks() {
        const on = (event, handler)=>{
            process.on(event, handler);
            this.processHandlers.push({
                event,
                handler
            });
        };
        // wire common signals and events
        on('SIGINT', ()=>{
            if (this.testMode && !this.testMode.finished) {
                this.cancelTestRun();
                return;
            }
            console.log('SIGINT received — shutting down');
            this.shutdownAndExit(0, 'SIGINT');
        });
        on('SIGTERM', ()=>{
            console.log('SIGTERM received — shutting down');
            this.shutdownAndExit(0, 'SIGTERM');
        });
        on('beforeExit', (code)=>{
            // triggered when Node has no more work; still async work allowed
            console.log('beforeExit', code);
        // optionally await or run sync cleanup here
        });
        on('exit', (code)=>{
            // final synchronous cleanup only (no async)
            if (this.saveSyncStateTimer) this.saveSyncState();
            if (!this.testMode) console.log('exit', code); // the report of a run ends with its own last line.
        });
        // catch unhandled errors to attempt graceful shutdown
        on('uncaughtException', (err)=>{
            console.error('uncaughtException', err);
            this.emit({
                type: 'error',
                message: `Unexpected error : ${err?.message || err}`,
                fatal: true
            });
            this.shutdownAndExit(1, 'uncaughtException');
        });
        on('unhandledRejection', (reason)=>{
            console.error('unhandledRejection', reason);
            this.emit({
                type: 'error',
                message: `Unexpected error : ${reason?.message || reason}`,
                fatal: true
            });
            this.shutdownAndExit(1, 'unhandledRejection');
        });
    }
    /** Undoes "addProcessHooks" (the tests create one local client after the other). */ removeProcessHooks() {
        for (const { event, handler } of this.processHandlers)process.off(event, handler);
        this.processHandlers = [];
    }
    constructor(){
        _define_property(this, "EL", false); // enable logs // $$$$_change
        _define_property(this, "appRoot", _path.resolve(__dirname));
        _define_property(this, "projectDirectory", '');
        _define_property(this, "config", void 0);
        _define_property(this, "C", {
            localClientPath: './local-client.config',
            src: 'src',
            repo: 'repo',
            types: 'types',
            versions: 'versions',
            apis: 'apis',
            listeners: 'listeners',
            // Merge
            tsConfigJson: 'tsconfig.json',
            localClientDir: '.local-client',
            syncStateFile: 'sync-state.json',
            backups: 'backups',
            errorsFile: 'errors.md',
            securityStateFile: 'security-state.json',
            // Written by the server only, whole : a file which is not sent any more is gone.
            securityReport: 'api_security_report'
        });
        _define_property(this, "ws", void 0);
        /**
     * The socket goes inside the encrypted channel of the server (see "local_client_utils/channel.ts") : the sync token
     * never travels, everything said is sealed, and the server proves that it knows the token. The tests of the
     * protocol turn it off to speak in the clear.
     */ _define_property(this, "secureChannel", true);
        /** What seals & opens the messages of the socket, inside the encrypted channel. */ _define_property(this, "sealing", null);
        /** The session of the socket : what the proof of the server is checked with. */ _define_property(this, "secureSession", null);
        /** The server proved that it knows the sync token on this socket. */ _define_property(this, "serverProved", false);
        /** The id the server knows this local client by (its "wsClientId"). */ _define_property(this, "clientId", '');
        /** The local clients of the account, this one among them, as the server last said ; null until it said. */ _define_property(this, "localClients", null);
        /** Who could not be reached is said once until it answers again. */ _define_property(this, "channelProblem", '');
        /**
     * What this local client itself wrote or removed in the folder lately, by the absolute path : the events of the
     * watcher for them are its own, not changes of the person, and nothing is sent for them (see "isOwnChange"). A file
     * keeps the hash of the bytes written, so a change typed in right after is still sent.
     */ _define_property(this, "ownChanges", new Map());
        _define_property(this, "skipFileWritingForLocal", {});
        _define_property(this, "orangeStart", '\x1b[38;2;255;165;0m');
        _define_property(this, "cyanStart", '\x1b[36m');
        _define_property(this, "colorEnd", '\x1b[0m');
        _define_property(this, "watcher", void 0);
        _define_property(this, "shuttingDown", void 0);
        _define_property(this, "fullSyncCounter", 0);
        /**
     * The server sends "syncMeta" with all the data when it can merge (see "performMergeSync"). An older server does not,
     * then the full sync overwrites the local files with the data of the server, the way it always did.
     */ _define_property(this, "serverSupportsMerge", false);
        _define_property(this, "syncState", void 0);
        _define_property(this, "saveSyncStateTimer", void 0);
        /** Changes sent to the server which it did not answer yet, by "requestId". See "onLocalChangesApplied". */ _define_property(this, "pendingChanges", new Map());
        /** Saved items whose files hold something nobody reads, with what the server says of it, by their folders. */ _define_property(this, "unusedSettings", new Map());
        /** Items whose folder was deleted locally, sent to the server together once the deletions stop coming. */ _define_property(this, "deletedUnits", new Map());
        /** Websites files were taken out of, by their folders : sent without them once the removals stop coming. */ _define_property(this, "unitsToSend", new Map());
        /** Messages of the server are processed one after the other, in the order they came. See "queueServerMessage". */ _define_property(this, "serverMessages", Promise.resolve());
        /** More items than this deleted locally at once are written back instead of being deleted on the server. */ _define_property(this, "maxUnitDeletions", 10);
        _define_property(this, "backupRetentionDays", 7);
        /** Written into folders by the file managers of the operating systems, a folder with only these in it is empty. */ _define_property(this, "osMetadataFiles", new Set([
            '.DS_Store',
            'Thumbs.db',
            'desktop.ini'
        ]));
        /** Set in "start" : the enums are declared at the end of this file, after the line which creates the local client. */ _define_property(this, "syncCategories", void 0);
        /** "npm run test" : the run this process is for, nothing is synced then. See "startTestMode". */ _define_property(this, "testMode", null);
        // Delays, in one place so the tests can shorten them.
        /** A closed or failed connection is opened again after this. */ _define_property(this, "reconnectDelayMs", 3000);
        /** Events of the disk which come together (a folder deleted, files removed one after the other) are handled together. */ _define_property(this, "debounceMs", 500);
        /** A file is sent once its size stayed the same this long (a save which writes it in parts is sent whole), looked at this often. */ _define_property(this, "writeSettleMs", 75);
        _define_property(this, "writeSettlePollMs", 25);
        /** How long a write or a removal of this local client is known as its own : its events come well within it. */ _define_property(this, "ownChangeMemoryMs", 10_000);
        /** The sync state is saved this long after it changed. */ _define_property(this, "saveStateDelayMs", 500);
        /** The process leaves this long after the shutdown started, whatever hangs. */ _define_property(this, "exitDelayMs", 200);
        /** A run of the test cases waits this long at most for the server to save what its sync sent. */ _define_property(this, "testRunSyncWaitMs", 120_000);
        /** A scan somebody asked for ("npm run security") is waited for this long at most. */ _define_property(this, "securityScanWaitMs", 10 * 60_000);
        /** ".local-client/running.json" is renewed this often while "npm run start" runs. */ _define_property(this, "runningMarkMs", 5000);
        _define_property(this, "runningTimer", void 0);
        /** See "EVENTS_ENV". Read once, when the local client is created. */ _define_property(this, "eventsMode", process.env[EVENTS_ENV] === 'json');
        /** The handlers of "addProcessHooks", so they can be removed again (the tests create many local clients). */ _define_property(this, "processHandlers", []);
        _define_property(this, "sendDeletedUnitsToServerDebounce", this.debounce(this.sendDeletedUnitsToServer));
        _define_property(this, "sendUnitsWithoutRemovedFilesDebounce", this.debounce(this.sendUnitsWithoutRemovedFiles));
        _define_property(this, "syncAllDataWithServerDebounce", this.debounce(this.syncAllDataWithServer));
    }
}
function runCommand(argv) {
    const command = (0, _cli.parseCommand)(argv);
    switch(command.job){
        case 'test':
            new LocalClient().startTestMode(command.args).then();
            return;
        case 'security':
            new LocalClient().startSecurityMode(command.args).then();
            return;
        case 'help':
            console.log((0, _cli.cliUsage)());
            process.exit(0);
            return;
        case 'version':
            console.log(_cli.CLIENT_VERSION);
            process.exit(0);
            return;
        case 'unknown':
            for (const error of command.errors)console.error(error);
            console.log((0, _cli.cliUsage)());
            process.exit(2);
            return;
        default:
            new LocalClient().start(command.force).then();
    }
}
// Started when this file is the script of the process ("node localClient.js [test]"), not when it is imported (the tests).
if (require.main === module) runCommand(process.argv.slice(2));
var EWSObjectType = /*#__PURE__*/ function(EWSObjectType) {
    EWSObjectType["REGISTER"] = "REGISTER";
    EWSObjectType["UNREGISTER"] = "UNREGISTER";
    EWSObjectType["CONNECTED"] = "CONNECTED";
    EWSObjectType["UNKNOWN"] = "UNKNOWN";
    EWSObjectType["TOKEN_VALIDATION"] = "TOKEN_VALIDATION";
    EWSObjectType["NOTIFICATION"] = "NOTIFICATION";
    // Below is only used for local client sync
    EWSObjectType["LC_DATA_REQ_RES"] = "LC_DATA_REQ_RES";
    return EWSObjectType;
}({});
var ELocalClientSubEventType = /*#__PURE__*/ function(ELocalClientSubEventType) {
    ELocalClientSubEventType["LC_SEND_ALL_DATA"] = "LC_SEND_ALL_DATA";
    ELocalClientSubEventType["LC_DATA_MODIFIED_IN_DATABASE"] = "LC_DATA_MODIFIED_IN_DATABASE";
    ELocalClientSubEventType["LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM"] = "LC_FOLDER_CHANGED_ON_LOCAL_SYSTEM";
    ELocalClientSubEventType["LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM"] = "LC_FOLDERS_DELETED_ON_LOCAL_SYSTEM";
    ELocalClientSubEventType["LC_LOCAL_CHANGES_APPLIED"] = "LC_LOCAL_CHANGES_APPLIED";
    ELocalClientSubEventType["LC_RUN_TEST_CASES"] = "LC_RUN_TEST_CASES";
    ELocalClientSubEventType["LC_CANCEL_TEST_RUN"] = "LC_CANCEL_TEST_RUN";
    ELocalClientSubEventType["LC_TEST_RUN_PROGRESS"] = "LC_TEST_RUN_PROGRESS";
    ELocalClientSubEventType["LC_TEST_RUN_FINISHED"] = "LC_TEST_RUN_FINISHED";
    ELocalClientSubEventType["LC_LOCAL_CLIENTS"] = "LC_LOCAL_CLIENTS";
    ELocalClientSubEventType["LC_RUN_SECURITY_SCAN"] = "LC_RUN_SECURITY_SCAN";
    ELocalClientSubEventType["LC_SECURITY_SCANNED"] = "LC_SECURITY_SCANNED";
    ELocalClientSubEventType["LC_SECURITY_STATE"] = "LC_SECURITY_STATE";
    return ELocalClientSubEventType;
}({});
var EMongooseHookMethods = /*#__PURE__*/ function(EMongooseHookMethods) {
    EMongooseHookMethods["POST"] = "POST";
    EMongooseHookMethods["PUT"] = "PUT";
    EMongooseHookMethods["PUT_REPLACE"] = "PUT_REPLACE";
    EMongooseHookMethods["DELETE"] = "DELETE";
    EMongooseHookMethods["DELETE_ALL"] = "DELETE_ALL";
    return EMongooseHookMethods;
}({});
/** The hash of bytes as they are on the disk : what the local client wrote is told from what was typed in after it. */ function hashOfBytes(bytes) {
    return _crypto.createHash('sha1').update(bytes).digest('hex');
}
var EAMModelNames = /*#__PURE__*/ function(EAMModelNames) {
    EAMModelNames["AmEvents"] = "am_events";
    EAMModelNames["WebSocketEvents"] = "am_web_socket_events";
    EAMModelNames["CustomApis"] = "am_custom_apis";
    EAMModelNames["TokenGenerators"] = "am_token_generators";
    EAMModelNames["InstanceApiSettings"] = "am_instance_api_settings";
    EAMModelNames["InstanceApiHooks"] = "am_instance_api_hooks";
    EAMModelNames["InstanceHooks"] = "am_instance_hooks";
    EAMModelNames["DatabaseHooks"] = "am_database_hooks";
    EAMModelNames["CollectionHooks"] = "am_collection_hooks";
    EAMModelNames["Schedulers"] = "am_schedulers";
    EAMModelNames["Schemas"] = "am_schemas";
    EAMModelNames["SystemApiSettings"] = "am_system_api_settings";
    EAMModelNames["SystemApiHooks"] = "am_system_api_hooks";
    EAMModelNames["UtilityClasses"] = "am_utility_classes";
    EAMModelNames["DatabasesMigrations"] = "am_database_migrations";
    EAMModelNames["ProcessInitializers"] = "am_process_initializers";
    EAMModelNames["AmTestCases"] = "am_test_cases";
    EAMModelNames["Groups"] = "am_groups";
    EAMModelNames["ApiUsers"] = "am_api_users";
    EAMModelNames["Instances"] = "am_instances";
    EAMModelNames["LogProfiles"] = "am_log_profiles";
    return EAMModelNames;
}({});
var EGitSyncType = /*#__PURE__*/ function(EGitSyncType) {
    EGitSyncType["ADMIN_USER"] = "Admin user";
    EGitSyncType["CUSTOM_APIS"] = "Custom APIs";
    EGitSyncType["AUTH_PROVIDERS"] = "Auth Providers";
    EGitSyncType["DB_MIGRATIONS"] = "Database migrations";
    EGitSyncType["PROCESS_INITIALIZERS"] = "Process initializers";
    EGitSyncType["EVENTS"] = "Events";
    EGitSyncType["INSTANCE_API_HOOKS"] = "Instance API hooks";
    EGitSyncType["INSTANCE_HOOKS"] = "Instance hooks";
    EGitSyncType["DATABASE_HOOKS"] = "Database hooks";
    EGitSyncType["COLLECTION_HOOKS"] = "Collection hooks";
    EGitSyncType["INSTANCE_API_SETTINGS"] = "Instance API settings";
    EGitSyncType["SCHEDULERS"] = "Schedulers";
    EGitSyncType["SCHEMAS"] = "Schemas";
    EGitSyncType["SYSTEM_API_HOOKS"] = "System API hooks";
    EGitSyncType["SYSTEM_API_SETTINGS"] = "System API settings";
    EGitSyncType["TEST_CASES"] = "Test cases";
    EGitSyncType["UTILITY_CLASSES"] = "Utility classes";
    EGitSyncType["EVENTS_WS"] = "WebSocket events";
    EGitSyncType["SSR_WEBSITES"] = "SSR Websites";
    EGitSyncType["GROUPS"] = "Groups";
    EGitSyncType["API_TESTING_STATES"] = "API testing states";
    EGitSyncType["API_USERS"] = "API users";
    EGitSyncType["INSTANCES"] = "Instances";
    EGitSyncType["LOG_PROFILES"] = "Log profiles";
    return EGitSyncType;
}({});

},
function (module, exports) {
/*! chokidar - MIT License (c) 2012 Paul Miller (paulmillr.com) */ // Vendored from chokidar@5.0.0 (https://github.com/paulmillr/chokidar/tree/5.0.0/src) so the local client needs no npm install. Only the readdirp import differs.
"use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get FSWatcher () {
        return FSWatcher;
    },
    get WatchHelper () {
        return WatchHelper;
    },
    get default () {
        return _default;
    },
    get watch () {
        return watch;
    }
});
const _nodeevents = require("node:events");
const _nodefs = require("node:fs");
const _promises = require("node:fs/promises");
const _nodepath = require("node:path");
const _index = __lcRequire(2);
const _handler = __lcRequire(3);
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const SLASH = '/';
const SLASH_SLASH = '//';
const ONE_DOT = '.';
const TWO_DOTS = '..';
const STRING_TYPE = 'string';
const BACK_SLASH_RE = /\\/g;
const DOUBLE_SLASH_RE = /\/\//g;
const DOT_RE = /\..*\.(sw[px])$|~$|\.subl.*\.tmp/;
const REPLACER_RE = /^\.[/\\]/;
function arrify(item) {
    return Array.isArray(item) ? item : [
        item
    ];
}
const isMatcherObject = (matcher)=>typeof matcher === 'object' && matcher !== null && !(matcher instanceof RegExp);
function createPattern(matcher) {
    if (typeof matcher === 'function') return matcher;
    if (typeof matcher === 'string') return (string)=>matcher === string;
    if (matcher instanceof RegExp) return (string)=>matcher.test(string);
    if (typeof matcher === 'object' && matcher !== null) {
        return (string)=>{
            if (matcher.path === string) return true;
            if (matcher.recursive) {
                const relative = _nodepath.relative(matcher.path, string);
                if (!relative) {
                    return false;
                }
                return !relative.startsWith('..') && !_nodepath.isAbsolute(relative);
            }
            return false;
        };
    }
    return ()=>false;
}
function normalizePath(path) {
    if (typeof path !== 'string') throw new Error('string expected');
    path = _nodepath.normalize(path);
    path = path.replace(/\\/g, '/');
    let prepend = false;
    if (path.startsWith('//')) prepend = true;
    path = path.replace(DOUBLE_SLASH_RE, '/');
    if (prepend) path = '/' + path;
    return path;
}
function matchPatterns(patterns, testString, stats) {
    const path = normalizePath(testString);
    for(let index = 0; index < patterns.length; index++){
        const pattern = patterns[index];
        if (pattern(path, stats)) {
            return true;
        }
    }
    return false;
}
function anymatch(matchers, testString) {
    if (matchers == null) {
        throw new TypeError('anymatch: specify first argument');
    }
    // Early cache for matchers.
    const matchersArray = arrify(matchers);
    const patterns = matchersArray.map((matcher)=>createPattern(matcher));
    if (testString == null) {
        return (testString, stats)=>{
            return matchPatterns(patterns, testString, stats);
        };
    }
    return matchPatterns(patterns, testString);
}
const unifyPaths = (paths_)=>{
    const paths = arrify(paths_).flat();
    if (!paths.every((p)=>typeof p === STRING_TYPE)) {
        throw new TypeError(`Non-string provided as watch path: ${paths}`);
    }
    return paths.map(normalizePathToUnix);
};
// If SLASH_SLASH occurs at the beginning of path, it is not replaced
//     because "//StoragePC/DrivePool/Movies" is a valid network path
const toUnix = (string)=>{
    let str = string.replace(BACK_SLASH_RE, SLASH);
    let prepend = false;
    if (str.startsWith(SLASH_SLASH)) {
        prepend = true;
    }
    str = str.replace(DOUBLE_SLASH_RE, SLASH);
    if (prepend) {
        str = SLASH + str;
    }
    return str;
};
// Our version of upath.normalize
// TODO: this is not equal to path-normalize module - investigate why
const normalizePathToUnix = (path)=>toUnix(_nodepath.normalize(toUnix(path)));
// TODO: refactor
const normalizeIgnored = (cwd = '')=>(path)=>{
        if (typeof path === 'string') {
            return normalizePathToUnix(_nodepath.isAbsolute(path) ? path : _nodepath.join(cwd, path));
        } else {
            return path;
        }
    };
const getAbsolutePath = (path, cwd)=>{
    if (_nodepath.isAbsolute(path)) {
        return path;
    }
    return _nodepath.join(cwd, path);
};
const EMPTY_SET = Object.freeze(new Set());
/**
 * Directory entry.
 */ class DirEntry {
    add(item) {
        const { items } = this;
        if (!items) return;
        if (item !== ONE_DOT && item !== TWO_DOTS) items.add(item);
    }
    async remove(item) {
        const { items } = this;
        if (!items) return;
        items.delete(item);
        if (items.size > 0) return;
        const dir = this.path;
        try {
            await (0, _promises.readdir)(dir);
        } catch (err) {
            if (this._removeWatcher) {
                this._removeWatcher(_nodepath.dirname(dir), _nodepath.basename(dir));
            }
        }
    }
    has(item) {
        const { items } = this;
        if (!items) return;
        return items.has(item);
    }
    getChildren() {
        const { items } = this;
        if (!items) return [];
        return [
            ...items.values()
        ];
    }
    dispose() {
        this.items.clear();
        this.path = '';
        this._removeWatcher = _handler.EMPTY_FN;
        this.items = EMPTY_SET;
        Object.freeze(this);
    }
    constructor(dir, removeWatcher){
        _define_property(this, "path", void 0);
        _define_property(this, "_removeWatcher", void 0);
        _define_property(this, "items", void 0);
        this.path = dir;
        this._removeWatcher = removeWatcher;
        this.items = new Set();
    }
}
const STAT_METHOD_F = 'stat';
const STAT_METHOD_L = 'lstat';
class WatchHelper {
    entryPath(entry) {
        return _nodepath.join(this.watchPath, _nodepath.relative(this.watchPath, entry.fullPath));
    }
    filterPath(entry) {
        const { stats } = entry;
        if (stats && stats.isSymbolicLink()) return this.filterDir(entry);
        const resolvedPath = this.entryPath(entry);
        // TODO: what if stats is undefined? remove !
        return this.fsw._isntIgnored(resolvedPath, stats) && this.fsw._hasReadPermissions(stats);
    }
    filterDir(entry) {
        return this.fsw._isntIgnored(this.entryPath(entry), entry.stats);
    }
    constructor(path, follow, fsw){
        _define_property(this, "fsw", void 0);
        _define_property(this, "path", void 0);
        _define_property(this, "watchPath", void 0);
        _define_property(this, "fullWatchPath", void 0);
        _define_property(this, "dirParts", void 0);
        _define_property(this, "followSymlinks", void 0);
        _define_property(this, "statMethod", void 0);
        this.fsw = fsw;
        const watchPath = path;
        this.path = path = path.replace(REPLACER_RE, '');
        this.watchPath = watchPath;
        this.fullWatchPath = _nodepath.resolve(watchPath);
        this.dirParts = [];
        this.dirParts.forEach((parts)=>{
            if (parts.length > 1) parts.pop();
        });
        this.followSymlinks = follow;
        this.statMethod = follow ? STAT_METHOD_F : STAT_METHOD_L;
    }
}
class FSWatcher extends _nodeevents.EventEmitter {
    _addIgnoredPath(matcher) {
        if (isMatcherObject(matcher)) {
            // return early if we already have a deeply equal matcher object
            for (const ignored of this._ignoredPaths){
                if (isMatcherObject(ignored) && ignored.path === matcher.path && ignored.recursive === matcher.recursive) {
                    return;
                }
            }
        }
        this._ignoredPaths.add(matcher);
    }
    _removeIgnoredPath(matcher) {
        this._ignoredPaths.delete(matcher);
        // now find any matcher objects with the matcher as path
        if (typeof matcher === 'string') {
            for (const ignored of this._ignoredPaths){
                // TODO (43081j): make this more efficient.
                // probably just make a `this._ignoredDirectories` or some
                // such thing.
                if (isMatcherObject(ignored) && ignored.path === matcher) {
                    this._ignoredPaths.delete(ignored);
                }
            }
        }
    }
    // Public methods
    /**
   * Adds paths to be watched on an existing FSWatcher instance.
   * @param paths_ file or file list. Other arguments are unused
   */ add(paths_, _origAdd, _internal) {
        const { cwd } = this.options;
        this.closed = false;
        this._closePromise = undefined;
        let paths = unifyPaths(paths_);
        if (cwd) {
            paths = paths.map((path)=>{
                const absPath = getAbsolutePath(path, cwd);
                // Check `path` instead of `absPath` because the cwd portion can't be a glob
                return absPath;
            });
        }
        paths.forEach((path)=>{
            this._removeIgnoredPath(path);
        });
        this._userIgnored = undefined;
        if (!this._readyCount) this._readyCount = 0;
        this._readyCount += paths.length;
        Promise.all(paths.map(async (path)=>{
            const res = await this._nodeFsHandler._addToNodeFs(path, !_internal, undefined, 0, _origAdd);
            if (res) this._emitReady();
            return res;
        })).then((results)=>{
            if (this.closed) return;
            results.forEach((item)=>{
                if (item) this.add(_nodepath.dirname(item), _nodepath.basename(_origAdd || item));
            });
        });
        return this;
    }
    /**
   * Close watchers or start ignoring events from specified paths.
   */ unwatch(paths_) {
        if (this.closed) return this;
        const paths = unifyPaths(paths_);
        const { cwd } = this.options;
        paths.forEach((path)=>{
            // convert to absolute path unless relative path already matches
            if (!_nodepath.isAbsolute(path) && !this._closers.has(path)) {
                if (cwd) path = _nodepath.join(cwd, path);
                path = _nodepath.resolve(path);
            }
            this._closePath(path);
            this._addIgnoredPath(path);
            if (this._watched.has(path)) {
                this._addIgnoredPath({
                    path,
                    recursive: true
                });
            }
            // reset the cached userIgnored anymatch fn
            // to make ignoredPaths changes effective
            this._userIgnored = undefined;
        });
        return this;
    }
    /**
   * Close watchers and remove all listeners from watched paths.
   */ close() {
        if (this._closePromise) {
            return this._closePromise;
        }
        this.closed = true;
        // Memory management.
        this.removeAllListeners();
        const closers = [];
        this._closers.forEach((closerList)=>closerList.forEach((closer)=>{
                const promise = closer();
                if (promise instanceof Promise) closers.push(promise);
            }));
        this._streams.forEach((stream)=>stream.destroy());
        this._userIgnored = undefined;
        this._readyCount = 0;
        this._readyEmitted = false;
        this._watched.forEach((dirent)=>dirent.dispose());
        this._closers.clear();
        this._watched.clear();
        this._streams.clear();
        this._symlinkPaths.clear();
        this._throttled.clear();
        this._closePromise = closers.length ? Promise.all(closers).then(()=>undefined) : Promise.resolve();
        return this._closePromise;
    }
    /**
   * Expose list of watched paths
   * @returns for chaining
   */ getWatched() {
        const watchList = {};
        this._watched.forEach((entry, dir)=>{
            const key = this.options.cwd ? _nodepath.relative(this.options.cwd, dir) : dir;
            const index = key || ONE_DOT;
            watchList[index] = entry.getChildren().sort();
        });
        return watchList;
    }
    emitWithAll(event, args) {
        this.emit(event, ...args);
        if (event !== _handler.EVENTS.ERROR) this.emit(_handler.EVENTS.ALL, event, ...args);
    }
    // Common helpers
    // --------------
    /**
   * Normalize and emit events.
   * Calling _emit DOES NOT MEAN emit() would be called!
   * @param event Type of event
   * @param path File or directory path
   * @param stats arguments to be passed with event
   * @returns the error if defined, otherwise the value of the FSWatcher instance's `closed` flag
   */ async _emit(event, path, stats) {
        if (this.closed) return;
        const opts = this.options;
        if (_handler.isWindows) path = _nodepath.normalize(path);
        if (opts.cwd) path = _nodepath.relative(opts.cwd, path);
        const args = [
            path
        ];
        if (stats != null) args.push(stats);
        const awf = opts.awaitWriteFinish;
        let pw;
        if (awf && (pw = this._pendingWrites.get(path))) {
            pw.lastChange = new Date();
            return this;
        }
        if (opts.atomic) {
            if (event === _handler.EVENTS.UNLINK) {
                this._pendingUnlinks.set(path, [
                    event,
                    ...args
                ]);
                setTimeout(()=>{
                    this._pendingUnlinks.forEach((entry, path)=>{
                        this.emit(...entry);
                        this.emit(_handler.EVENTS.ALL, ...entry);
                        this._pendingUnlinks.delete(path);
                    });
                }, typeof opts.atomic === 'number' ? opts.atomic : 100);
                return this;
            }
            if (event === _handler.EVENTS.ADD && this._pendingUnlinks.has(path)) {
                event = _handler.EVENTS.CHANGE;
                this._pendingUnlinks.delete(path);
            }
        }
        if (awf && (event === _handler.EVENTS.ADD || event === _handler.EVENTS.CHANGE) && this._readyEmitted) {
            const awfEmit = (err, stats)=>{
                if (err) {
                    event = _handler.EVENTS.ERROR;
                    args[0] = err;
                    this.emitWithAll(event, args);
                } else if (stats) {
                    // if stats doesn't exist the file must have been deleted
                    if (args.length > 1) {
                        args[1] = stats;
                    } else {
                        args.push(stats);
                    }
                    this.emitWithAll(event, args);
                }
            };
            this._awaitWriteFinish(path, awf.stabilityThreshold, event, awfEmit);
            return this;
        }
        if (event === _handler.EVENTS.CHANGE) {
            const isThrottled = !this._throttle(_handler.EVENTS.CHANGE, path, 50);
            if (isThrottled) return this;
        }
        if (opts.alwaysStat && stats === undefined && (event === _handler.EVENTS.ADD || event === _handler.EVENTS.ADD_DIR || event === _handler.EVENTS.CHANGE)) {
            const fullPath = opts.cwd ? _nodepath.join(opts.cwd, path) : path;
            let stats;
            try {
                stats = await (0, _promises.stat)(fullPath);
            } catch (err) {
            // do nothing
            }
            // Suppress event when fs_stat fails, to avoid sending undefined 'stat'
            if (!stats || this.closed) return;
            args.push(stats);
        }
        this.emitWithAll(event, args);
        return this;
    }
    /**
   * Common handler for errors
   * @returns The error if defined, otherwise the value of the FSWatcher instance's `closed` flag
   */ _handleError(error) {
        const code = error && error.code;
        if (error && code !== 'ENOENT' && code !== 'ENOTDIR' && (!this.options.ignorePermissionErrors || code !== 'EPERM' && code !== 'EACCES')) {
            this.emit(_handler.EVENTS.ERROR, error);
        }
        return error || this.closed;
    }
    /**
   * Helper utility for throttling
   * @param actionType type being throttled
   * @param path being acted upon
   * @param timeout duration of time to suppress duplicate actions
   * @returns tracking object or false if action should be suppressed
   */ _throttle(actionType, path, timeout) {
        if (!this._throttled.has(actionType)) {
            this._throttled.set(actionType, new Map());
        }
        const action = this._throttled.get(actionType);
        if (!action) throw new Error('invalid throttle');
        const actionPath = action.get(path);
        if (actionPath) {
            actionPath.count++;
            return false;
        }
        // eslint-disable-next-line prefer-const
        let timeoutObject;
        const clear = ()=>{
            const item = action.get(path);
            const count = item ? item.count : 0;
            action.delete(path);
            clearTimeout(timeoutObject);
            if (item) clearTimeout(item.timeoutObject);
            return count;
        };
        timeoutObject = setTimeout(clear, timeout);
        const thr = {
            timeoutObject,
            clear,
            count: 0
        };
        action.set(path, thr);
        return thr;
    }
    _incrReadyCount() {
        return this._readyCount++;
    }
    /**
   * Awaits write operation to finish.
   * Polls a newly created file for size variations. When files size does not change for 'threshold' milliseconds calls callback.
   * @param path being acted upon
   * @param threshold Time in milliseconds a file size must be fixed before acknowledging write OP is finished
   * @param event
   * @param awfEmit Callback to be called when ready for event to be emitted.
   */ _awaitWriteFinish(path, threshold, event, awfEmit) {
        const awf = this.options.awaitWriteFinish;
        if (typeof awf !== 'object') return;
        const pollInterval = awf.pollInterval;
        let timeoutHandler;
        let fullPath = path;
        if (this.options.cwd && !_nodepath.isAbsolute(path)) {
            fullPath = _nodepath.join(this.options.cwd, path);
        }
        const now = new Date();
        const writes = this._pendingWrites;
        function awaitWriteFinishFn(prevStat) {
            (0, _nodefs.stat)(fullPath, (err, curStat)=>{
                if (err || !writes.has(path)) {
                    if (err && err.code !== 'ENOENT') awfEmit(err);
                    return;
                }
                const now = Number(new Date());
                if (prevStat && curStat.size !== prevStat.size) {
                    writes.get(path).lastChange = now;
                }
                const pw = writes.get(path);
                const df = now - pw.lastChange;
                if (df >= threshold) {
                    writes.delete(path);
                    awfEmit(undefined, curStat);
                } else {
                    timeoutHandler = setTimeout(awaitWriteFinishFn, pollInterval, curStat);
                }
            });
        }
        if (!writes.has(path)) {
            writes.set(path, {
                lastChange: now,
                cancelWait: ()=>{
                    writes.delete(path);
                    clearTimeout(timeoutHandler);
                    return event;
                }
            });
            timeoutHandler = setTimeout(awaitWriteFinishFn, pollInterval);
        }
    }
    /**
   * Determines whether user has asked to ignore this path.
   */ _isIgnored(path, stats) {
        if (this.options.atomic && DOT_RE.test(path)) return true;
        if (!this._userIgnored) {
            const { cwd } = this.options;
            const ign = this.options.ignored;
            const ignored = (ign || []).map(normalizeIgnored(cwd));
            const ignoredPaths = [
                ...this._ignoredPaths
            ];
            const list = [
                ...ignoredPaths.map(normalizeIgnored(cwd)),
                ...ignored
            ];
            this._userIgnored = anymatch(list, undefined);
        }
        return this._userIgnored(path, stats);
    }
    _isntIgnored(path, stat) {
        return !this._isIgnored(path, stat);
    }
    /**
   * Provides a set of common helpers and properties relating to symlink handling.
   * @param path file or directory pattern being watched
   */ _getWatchHelpers(path) {
        return new WatchHelper(path, this.options.followSymlinks, this);
    }
    // Directory helpers
    // -----------------
    /**
   * Provides directory tracking objects
   * @param directory path of the directory
   */ _getWatchedDir(directory) {
        const dir = _nodepath.resolve(directory);
        if (!this._watched.has(dir)) this._watched.set(dir, new DirEntry(dir, this._boundRemove));
        return this._watched.get(dir);
    }
    // File helpers
    // ------------
    /**
   * Check for read permissions: https://stackoverflow.com/a/11781404/1358405
   */ _hasReadPermissions(stats) {
        if (this.options.ignorePermissionErrors) return true;
        return Boolean(Number(stats.mode) & 0o400);
    }
    /**
   * Handles emitting unlink events for
   * files and directories, and via recursion, for
   * files and directories within directories that are unlinked
   * @param directory within which the following item is located
   * @param item      base path of item/directory
   */ _remove(directory, item, isDirectory) {
        // if what is being deleted is a directory, get that directory's paths
        // for recursive deleting and cleaning of watched object
        // if it is not a directory, nestedDirectoryChildren will be empty array
        const path = _nodepath.join(directory, item);
        const fullPath = _nodepath.resolve(path);
        isDirectory = isDirectory != null ? isDirectory : this._watched.has(path) || this._watched.has(fullPath);
        // prevent duplicate handling in case of arriving here nearly simultaneously
        // via multiple paths (such as _handleFile and _handleDir)
        if (!this._throttle('remove', path, 100)) return;
        // if the only watched file is removed, watch for its return
        if (!isDirectory && this._watched.size === 1) {
            this.add(directory, item, true);
        }
        // This will create a new entry in the watched object in either case
        // so we got to do the directory check beforehand
        const wp = this._getWatchedDir(path);
        const nestedDirectoryChildren = wp.getChildren();
        // Recursively remove children directories / files.
        nestedDirectoryChildren.forEach((nested)=>this._remove(path, nested));
        // Check if item was on the watched list and remove it
        const parent = this._getWatchedDir(directory);
        const wasTracked = parent.has(item);
        parent.remove(item);
        // Fixes issue #1042 -> Relative paths were detected and added as symlinks
        // (https://github.com/paulmillr/chokidar/blob/e1753ddbc9571bdc33b4a4af172d52cb6e611c10/lib/nodefs-handler.js#L612),
        // but never removed from the map in case the path was deleted.
        // This leads to an incorrect state if the path was recreated:
        // https://github.com/paulmillr/chokidar/blob/e1753ddbc9571bdc33b4a4af172d52cb6e611c10/lib/nodefs-handler.js#L553
        if (this._symlinkPaths.has(fullPath)) {
            this._symlinkPaths.delete(fullPath);
        }
        // If we wait for this file to be fully written, cancel the wait.
        let relPath = path;
        if (this.options.cwd) relPath = _nodepath.relative(this.options.cwd, path);
        if (this.options.awaitWriteFinish && this._pendingWrites.has(relPath)) {
            const event = this._pendingWrites.get(relPath).cancelWait();
            if (event === _handler.EVENTS.ADD) return;
        }
        // The Entry will either be a directory that just got removed
        // or a bogus entry to a file, in either case we have to remove it
        this._watched.delete(path);
        this._watched.delete(fullPath);
        const eventName = isDirectory ? _handler.EVENTS.UNLINK_DIR : _handler.EVENTS.UNLINK;
        if (wasTracked && !this._isIgnored(path)) this._emit(eventName, path);
        // Avoid conflicts if we later create another file with the same name
        this._closePath(path);
    }
    /**
   * Closes all watchers for a path
   */ _closePath(path) {
        this._closeFile(path);
        const dir = _nodepath.dirname(path);
        this._getWatchedDir(dir).remove(_nodepath.basename(path));
    }
    /**
   * Closes only file-specific watchers
   */ _closeFile(path) {
        const closers = this._closers.get(path);
        if (!closers) return;
        closers.forEach((closer)=>closer());
        this._closers.delete(path);
    }
    _addPathCloser(path, closer) {
        if (!closer) return;
        let list = this._closers.get(path);
        if (!list) {
            list = [];
            this._closers.set(path, list);
        }
        list.push(closer);
    }
    _readdirp(root, opts) {
        if (this.closed) return;
        const options = {
            type: _handler.EVENTS.ALL,
            alwaysStat: true,
            lstat: true,
            ...opts,
            depth: 0
        };
        let stream = (0, _index.readdirp)(root, options);
        this._streams.add(stream);
        stream.once(_handler.STR_CLOSE, ()=>{
            stream = undefined;
        });
        stream.once(_handler.STR_END, ()=>{
            if (stream) {
                this._streams.delete(stream);
                stream = undefined;
            }
        });
        return stream;
    }
    // Not indenting methods for history sake; for now.
    constructor(_opts = {}){
        super(), _define_property(this, "closed", void 0), _define_property(this, "options", void 0), _define_property(this, "_closers", void 0), _define_property(this, "_ignoredPaths", void 0), _define_property(this, "_throttled", void 0), _define_property(this, "_streams", void 0), _define_property(this, "_symlinkPaths", void 0), _define_property(this, "_watched", void 0), _define_property(this, "_pendingWrites", void 0), _define_property(this, "_pendingUnlinks", void 0), _define_property(this, "_readyCount", void 0), _define_property(this, "_emitReady", void 0), _define_property(this, "_closePromise", void 0), _define_property(this, "_userIgnored", void 0), _define_property(this, "_readyEmitted", void 0), _define_property(this, "_emitRaw", void 0), _define_property(this, "_boundRemove", void 0), _define_property(this, "_nodeFsHandler", void 0);
        this.closed = false;
        this._closers = new Map();
        this._ignoredPaths = new Set();
        this._throttled = new Map();
        this._streams = new Set();
        this._symlinkPaths = new Map();
        this._watched = new Map();
        this._pendingWrites = new Map();
        this._pendingUnlinks = new Map();
        this._readyCount = 0;
        this._readyEmitted = false;
        const awf = _opts.awaitWriteFinish;
        const DEF_AWF = {
            stabilityThreshold: 2000,
            pollInterval: 100
        };
        const opts = {
            // Defaults
            persistent: true,
            ignoreInitial: false,
            ignorePermissionErrors: false,
            interval: 100,
            binaryInterval: 300,
            followSymlinks: true,
            usePolling: false,
            // useAsync: false,
            atomic: true,
            ..._opts,
            // Change format
            ignored: _opts.ignored ? arrify(_opts.ignored) : arrify([]),
            awaitWriteFinish: awf === true ? DEF_AWF : typeof awf === 'object' ? {
                ...DEF_AWF,
                ...awf
            } : false
        };
        // Always default to polling on IBM i because fs.watch() is not available on IBM i.
        if (_handler.isIBMi) opts.usePolling = true;
        // Editor atomic write normalization enabled by default with fs.watch
        if (opts.atomic === undefined) opts.atomic = !opts.usePolling;
        // opts.atomic = typeof _opts.atomic === 'number' ? _opts.atomic : 100;
        // Global override. Useful for developers, who need to force polling for all
        // instances of chokidar, regardless of usage / dependency depth
        const envPoll = process.env.CHOKIDAR_USEPOLLING;
        if (envPoll !== undefined) {
            const envLower = envPoll.toLowerCase();
            if (envLower === 'false' || envLower === '0') opts.usePolling = false;
            else if (envLower === 'true' || envLower === '1') opts.usePolling = true;
            else opts.usePolling = !!envLower;
        }
        const envInterval = process.env.CHOKIDAR_INTERVAL;
        if (envInterval) opts.interval = Number.parseInt(envInterval, 10);
        // This is done to emit ready only once, but each 'add' will increase that?
        let readyCalls = 0;
        this._emitReady = ()=>{
            readyCalls++;
            if (readyCalls >= this._readyCount) {
                this._emitReady = _handler.EMPTY_FN;
                this._readyEmitted = true;
                // use process.nextTick to allow time for listener to be bound
                process.nextTick(()=>this.emit(_handler.EVENTS.READY));
            }
        };
        this._emitRaw = (...args)=>this.emit(_handler.EVENTS.RAW, ...args);
        this._boundRemove = this._remove.bind(this);
        this.options = opts;
        this._nodeFsHandler = new _handler.NodeFsHandler(this);
        // You’re frozen when your heart’s not open.
        Object.freeze(opts);
    }
}
function watch(paths, options = {}) {
    const watcher = new FSWatcher(options);
    watcher.add(paths);
    return watcher;
}
const _default = {
    watch: watch,
    FSWatcher: FSWatcher
};

},
function (module, exports) {
// Vendored from readdirp@5.1.1 (https://github.com/paulmillr/readdirp/tree/5.1.1), the only dependency of chokidar, unchanged.
/**
 * Recursive version of readdir. Exposes a streaming API and promise API.
 * Streaming API allows to use a small amount of RAM.
 *
 * @module
 * @example
```js
import readdirp from 'readdirp';
for await (const entry of readdirp('.')) {
  const {path} = entry;
  console.log(`${JSON.stringify({path})}`);
}
```
 */ /*! readdirp - MIT License (c) 2012-2019 Thorsten Lorenz, Paul Miller (https://paulmillr.com) */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get EntryTypes () {
        return EntryTypes;
    },
    get ReaddirpStream () {
        return ReaddirpStream;
    },
    get default () {
        return _default;
    },
    get readdirp () {
        return readdirp;
    },
    get readdirpPromise () {
        return readdirpPromise;
    }
});
const _promises = require("node:fs/promises");
const _nodepath = require("node:path");
const _nodestream = require("node:stream");
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const EntryTypes = {
    FILE_TYPE: 'files',
    DIR_TYPE: 'directories',
    FILE_DIR_TYPE: 'files_directories',
    EVERYTHING_TYPE: 'all'
};
const defaultOptions = {
    root: '.',
    fileFilter: (_entryInfo)=>true,
    directoryFilter: (_entryInfo)=>true,
    type: EntryTypes.FILE_TYPE,
    lstat: false,
    depth: 2147483648,
    alwaysStat: false,
    // Throughput is flat from 16 to 65536 (traversal is I/O-bound), but
    // batches of 1024+ entries survive young-gen GC and bloat RSS ~20-60%.
    highWaterMark: 256
};
Object.freeze(defaultOptions);
const RECURSIVE_ERROR_CODE = 'READDIRP_RECURSIVE_ERROR';
const NORMAL_FLOW_ERRORS = new Set([
    'ENOENT',
    'EPERM',
    'EACCES',
    'ELOOP',
    RECURSIVE_ERROR_CODE
]);
const ALL_TYPES = [
    EntryTypes.DIR_TYPE,
    EntryTypes.EVERYTHING_TYPE,
    EntryTypes.FILE_DIR_TYPE,
    EntryTypes.FILE_TYPE
];
const DIR_TYPES = new Set([
    EntryTypes.DIR_TYPE,
    EntryTypes.EVERYTHING_TYPE,
    EntryTypes.FILE_DIR_TYPE
]);
const FILE_TYPES = new Set([
    EntryTypes.EVERYTHING_TYPE,
    EntryTypes.FILE_DIR_TYPE,
    EntryTypes.FILE_TYPE
]);
const isNormalFlowError = (error)=>NORMAL_FLOW_ERRORS.has(error.code);
const wantBigintFsStats = process.platform === 'win32';
const emptyFn = (_entryInfo)=>true;
const normalizeFilter = (filter)=>{
    if (filter === undefined) return emptyFn;
    if (typeof filter === 'function') return filter;
    if (typeof filter === 'string') {
        const fl = filter.trim();
        return (entry)=>entry.basename === fl;
    }
    if (Array.isArray(filter)) {
        const trItems = filter.map((item)=>item.trim());
        return (entry)=>trItems.some((f)=>entry.basename === f);
    }
    return emptyFn;
};
class ReaddirpStream extends _nodestream.Readable {
    async _read(batch) {
        if (this.reading) return;
        this.reading = true;
        try {
            while(!this.destroyed && batch > 0){
                const par = this.parent;
                const fil = par && par.files;
                if (fil && fil.length > 0) {
                    const { path, depth } = par;
                    const slice = fil.splice(0, batch).map((dirent)=>this._formatEntry(dirent, path));
                    // In dirent mode _formatEntry is synchronous: skip Promise.all and
                    // its per-entry microtask overhead.
                    const awaited = this._isDirent ? slice : await Promise.all(slice);
                    for (const entry of awaited){
                        if (!entry) continue;
                        if (this.destroyed) return;
                        // Only symlinks require async work; plain files / dirs resolve synchronously.
                        let entryType = this._getEntryType(entry);
                        if (typeof entryType !== 'string') entryType = await entryType;
                        if (entryType === 'directory' && this._directoryFilter(entry)) {
                            if (depth <= this._maxDepth) {
                                // Lazy: don't readdir until this dir is popped. Keeping whole
                                // listings for every queued dir would balloon RAM on wide trees.
                                this.parents.push({
                                    path: entry.fullPath,
                                    depth: depth + 1
                                });
                            }
                            if (this._wantsDir) {
                                this.push(entry);
                                batch--;
                            }
                        } else if ((entryType === 'file' || this._includeAsFile(entry)) && this._fileFilter(entry)) {
                            if (this._wantsFile) {
                                this.push(entry);
                                batch--;
                            }
                        }
                    }
                } else {
                    const parent = this.parents.pop();
                    if (!parent) {
                        this.push(null);
                        break;
                    }
                    const dir = parent.pending ?? this._exploreDir(parent.path, parent.depth);
                    // Prefetch the next dir so its readdir overlaps with processing
                    // this one's entries. Only the stack top is prefetched, keeping at
                    // most a handful of listings (~tree depth) in RAM at once.
                    const next = this.parents[this.parents.length - 1];
                    if (next && !next.pending) {
                        next.pending = this._exploreDir(next.path, next.depth);
                    }
                    this.parent = await dir;
                    if (this.destroyed) return;
                }
            }
        } catch (error) {
            this.destroy(error);
        } finally{
            this.reading = false;
        }
    }
    // NOTE: native `readdir(path, { recursive: true })` was evaluated as a
    // replacement for this per-directory traversal and rejected:
    // - Not faster: node implements it in JS, walking directories sequentially
    //   just like this loop, but with extra path bookkeeping. Benchmarks
    //   (node 24): ~10% slower on wide trees, ~40% slower on small ones,
    //   parity on deep ones.
    // - Much more RAM: it buffers the entire subtree listing in one array,
    //   instead of one directory at a time, defeating streaming.
    // - Semantics diverge: it can't limit depth, can't skip directories a
    //   directoryFilter rejects, doesn't follow symlinked dirs, and fails
    //   wholesale (all entries lost) if anything in the subtree is unreadable,
    //   instead of emitting a 'warn' and continuing.
    async _exploreDir(path, depth) {
        let files;
        try {
            files = await (0, _promises.readdir)(path, this._rdOptions);
        } catch (error) {
            this._onError(error);
        }
        return {
            files,
            depth,
            path
        };
    }
    // Synchronous in dirent mode; returns a promise only when stats are needed.
    _formatEntry(dirent, path) {
        const basename = this._isDirent ? dirent.name : dirent;
        // `path` is always an absolute, normalized parent dir (see _exploreDir
        // seeding in the constructor), so a plain join is enough — resolve()
        // would re-read cwd on every entry.
        const fullPath = (0, _nodepath.join)(path, basename);
        // Slice instead of path.relative(): equivalent here (fullPath is always
        // under _root) and avoids several intermediate allocations per entry.
        const entry = {
            path: fullPath.slice(this._relStart),
            fullPath,
            basename
        };
        if (this._isDirent) {
            entry.dirent = dirent;
            return entry;
        }
        return this._stat(fullPath).then((stats)=>{
            entry.stats = stats;
            return entry;
        }, (err)=>{
            this._onError(err);
            return undefined;
        });
    }
    _onError(err) {
        if (isNormalFlowError(err) && !this.destroyed) {
            this.emit('warn', err);
        } else {
            this.destroy(err);
        }
    }
    // Synchronous for regular files and directories; returns a promise only for
    // symlinks, which need realpath() to be classified.
    _getEntryType(entry) {
        // entry may be undefined, because a warning or an error were emitted
        // and the statsProp is undefined
        if (!entry || !(this._statsProp in entry)) {
            return '';
        }
        const stats = entry[this._statsProp];
        if (stats.isFile()) return 'file';
        if (stats.isDirectory()) return 'directory';
        if (stats.isSymbolicLink()) return this._getSymlinkEntryType(entry);
        return '';
    }
    async _getSymlinkEntryType(entry) {
        const full = entry.fullPath;
        try {
            const entryRealPath = await (0, _promises.realpath)(full);
            const entryRealPathStats = await (0, _promises.lstat)(entryRealPath);
            if (entryRealPathStats.isFile()) {
                return 'file';
            }
            if (entryRealPathStats.isDirectory()) {
                const len = entryRealPath.length;
                if (full.startsWith(entryRealPath) && full[len] === _nodepath.sep) {
                    const recursiveError = new Error(`Circular symlink detected: "${full}" points to "${entryRealPath}"`);
                    // @ts-ignore
                    recursiveError.code = RECURSIVE_ERROR_CODE;
                    this._onError(recursiveError);
                    return '';
                }
                return 'directory';
            }
        } catch (error) {
            this._onError(error);
        }
        return '';
    }
    _includeAsFile(entry) {
        const stats = entry && entry[this._statsProp];
        return stats && this._wantsEverything && !stats.isDirectory();
    }
    constructor(options = {}){
        super({
            objectMode: true,
            autoDestroy: true,
            highWaterMark: options.highWaterMark ?? defaultOptions.highWaterMark
        }), /**
   * Directories discovered but not yet emitted from. Listings are read
   * lazily (on pop, plus one prefetch) instead of eagerly on discovery:
   * keeping whole listings for every queued dir balloons RAM on wide trees.
   */ _define_property(this, "parents", void 0), _define_property(this, "reading", void 0), _define_property(this, "parent", void 0), _define_property(this, "_stat", void 0), _define_property(this, "_maxDepth", void 0), _define_property(this, "_wantsDir", void 0), _define_property(this, "_wantsFile", void 0), _define_property(this, "_wantsEverything", void 0), _define_property(this, "_root", void 0), _define_property(this, "_isDirent", void 0), _define_property(this, "_statsProp", void 0), _define_property(this, "_rdOptions", void 0), _define_property(this, "_fileFilter", void 0), _define_property(this, "_directoryFilter", void 0), _define_property(this, "_relStart", void 0);
        const opts = {
            ...defaultOptions,
            ...options
        };
        // Use ?? so an explicit `undefined` in user options doesn't shadow defaults.
        const root = opts.root ?? defaultOptions.root;
        const type = opts.type ?? defaultOptions.type;
        this._fileFilter = normalizeFilter(opts.fileFilter);
        this._directoryFilter = normalizeFilter(opts.directoryFilter);
        const statMethod = opts.lstat ? _promises.lstat : _promises.stat;
        // Use bigint stats if it's windows and stat() supports options (node 10+).
        if (wantBigintFsStats) {
            this._stat = (path)=>statMethod(path, {
                    bigint: true
                });
        } else {
            this._stat = statMethod;
        }
        this._maxDepth = opts.depth != null && Number.isSafeInteger(opts.depth) ? opts.depth : defaultOptions.depth;
        this._wantsDir = DIR_TYPES.has(type);
        this._wantsFile = FILE_TYPES.has(type);
        this._wantsEverything = type === EntryTypes.EVERYTHING_TYPE;
        this._root = (0, _nodepath.resolve)(root);
        // Every fullPath is `_root + sep + relative path` (see _formatEntry), so
        // the relative path is a slice starting past the root and its trailing
        // separator (which resolved paths lack, except fs roots like '/', 'C:\').
        this._relStart = this._root.endsWith(_nodepath.sep) ? this._root.length : this._root.length + 1;
        this._isDirent = !opts.alwaysStat;
        this._statsProp = this._isDirent ? 'dirent' : 'stats';
        this._rdOptions = {
            encoding: 'utf8',
            withFileTypes: this._isDirent
        };
        // Launch stream with one parent, the root dir, whose readdir starts
        // right away. Explore the resolved root so all parent paths stay
        // absolute even if process.cwd() changes mid-iteration.
        const rootDir = {
            path: this._root,
            depth: 1
        };
        rootDir.pending = this._exploreDir(this._root, 1);
        this.parents = [
            rootDir
        ];
        this.reading = false;
        this.parent = undefined;
    }
}
function readdirp(root, options = {}) {
    // @ts-ignore
    let type = options.entryType || options.type;
    if (type === 'both') type = EntryTypes.FILE_DIR_TYPE; // backwards-compatibility
    if (!root) {
        throw new Error('readdirp: root argument is required. Usage: readdirp(root, options)');
    } else if (typeof root !== 'string') {
        throw new TypeError('readdirp: root argument must be a string. Usage: readdirp(root, options)');
    } else if (type && !ALL_TYPES.includes(type)) {
        throw new Error(`readdirp: Invalid type passed. Use one of ${ALL_TYPES.join(', ')}`);
    }
    // Copy options instead of mutating the caller's object.
    const opts = {
        ...options,
        root
    };
    if (type) opts.type = type;
    return new ReaddirpStream(opts);
}
function readdirpPromise(root, options = {}) {
    return new Promise((resolve, reject)=>{
        const files = [];
        readdirp(root, options).on('data', (entry)=>files.push(entry)).on('end', ()=>resolve(files)).on('error', (error)=>reject(error));
    });
}
const _default = readdirp;

},
function (module, exports) {
// Vendored from chokidar@5.0.0 (https://github.com/paulmillr/chokidar/tree/5.0.0/src) so the local client needs no npm install. Only the readdirp import differs.
"use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get EMPTY_FN () {
        return EMPTY_FN;
    },
    get EVENTS () {
        return EVENTS;
    },
    get IDENTITY_FN () {
        return IDENTITY_FN;
    },
    get NodeFsHandler () {
        return NodeFsHandler;
    },
    get STR_CLOSE () {
        return STR_CLOSE;
    },
    get STR_DATA () {
        return STR_DATA;
    },
    get STR_END () {
        return STR_END;
    },
    get isFreeBSD () {
        return isFreeBSD;
    },
    get isIBMi () {
        return isIBMi;
    },
    get isLinux () {
        return isLinux;
    },
    get isMacos () {
        return isMacos;
    },
    get isWindows () {
        return isWindows;
    }
});
const _nodefs = require("node:fs");
const _promises = require("node:fs/promises");
const _nodeos = require("node:os");
const _nodepath = require("node:path");
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const STR_DATA = 'data';
const STR_END = 'end';
const STR_CLOSE = 'close';
const EMPTY_FN = ()=>{};
const IDENTITY_FN = (val)=>val;
const pl = process.platform;
const isWindows = pl === 'win32';
const isMacos = pl === 'darwin';
const isLinux = pl === 'linux';
const isFreeBSD = pl === 'freebsd';
const isIBMi = (0, _nodeos.type)() === 'OS400';
const EVENTS = {
    ALL: 'all',
    READY: 'ready',
    ADD: 'add',
    CHANGE: 'change',
    ADD_DIR: 'addDir',
    UNLINK: 'unlink',
    UNLINK_DIR: 'unlinkDir',
    RAW: 'raw',
    ERROR: 'error'
};
const EV = EVENTS;
const THROTTLE_MODE_WATCH = 'watch';
const statMethods = {
    lstat: _promises.lstat,
    stat: _promises.stat
};
const KEY_LISTENERS = 'listeners';
const KEY_ERR = 'errHandlers';
const KEY_RAW = 'rawEmitters';
const HANDLER_KEYS = [
    KEY_LISTENERS,
    KEY_ERR,
    KEY_RAW
];
// prettier-ignore
const binaryExtensions = new Set([
    '3dm',
    '3ds',
    '3g2',
    '3gp',
    '7z',
    'a',
    'aac',
    'adp',
    'afdesign',
    'afphoto',
    'afpub',
    'ai',
    'aif',
    'aiff',
    'alz',
    'ape',
    'apk',
    'appimage',
    'ar',
    'arj',
    'asf',
    'au',
    'avi',
    'bak',
    'baml',
    'bh',
    'bin',
    'bk',
    'bmp',
    'btif',
    'bz2',
    'bzip2',
    'cab',
    'caf',
    'cgm',
    'class',
    'cmx',
    'cpio',
    'cr2',
    'cur',
    'dat',
    'dcm',
    'deb',
    'dex',
    'djvu',
    'dll',
    'dmg',
    'dng',
    'doc',
    'docm',
    'docx',
    'dot',
    'dotm',
    'dra',
    'DS_Store',
    'dsk',
    'dts',
    'dtshd',
    'dvb',
    'dwg',
    'dxf',
    'ecelp4800',
    'ecelp7470',
    'ecelp9600',
    'egg',
    'eol',
    'eot',
    'epub',
    'exe',
    'f4v',
    'fbs',
    'fh',
    'fla',
    'flac',
    'flatpak',
    'fli',
    'flv',
    'fpx',
    'fst',
    'fvt',
    'g3',
    'gh',
    'gif',
    'graffle',
    'gz',
    'gzip',
    'h261',
    'h263',
    'h264',
    'icns',
    'ico',
    'ief',
    'img',
    'ipa',
    'iso',
    'jar',
    'jpeg',
    'jpg',
    'jpgv',
    'jpm',
    'jxr',
    'key',
    'ktx',
    'lha',
    'lib',
    'lvp',
    'lz',
    'lzh',
    'lzma',
    'lzo',
    'm3u',
    'm4a',
    'm4v',
    'mar',
    'mdi',
    'mht',
    'mid',
    'midi',
    'mj2',
    'mka',
    'mkv',
    'mmr',
    'mng',
    'mobi',
    'mov',
    'movie',
    'mp3',
    'mp4',
    'mp4a',
    'mpeg',
    'mpg',
    'mpga',
    'mxu',
    'nef',
    'npx',
    'numbers',
    'nupkg',
    'o',
    'odp',
    'ods',
    'odt',
    'oga',
    'ogg',
    'ogv',
    'otf',
    'ott',
    'pages',
    'pbm',
    'pcx',
    'pdb',
    'pdf',
    'pea',
    'pgm',
    'pic',
    'png',
    'pnm',
    'pot',
    'potm',
    'potx',
    'ppa',
    'ppam',
    'ppm',
    'pps',
    'ppsm',
    'ppsx',
    'ppt',
    'pptm',
    'pptx',
    'psd',
    'pya',
    'pyc',
    'pyo',
    'pyv',
    'qt',
    'rar',
    'ras',
    'raw',
    'resources',
    'rgb',
    'rip',
    'rlc',
    'rmf',
    'rmvb',
    'rpm',
    'rtf',
    'rz',
    's3m',
    's7z',
    'scpt',
    'sgi',
    'shar',
    'snap',
    'sil',
    'sketch',
    'slk',
    'smv',
    'snk',
    'so',
    'stl',
    'suo',
    'sub',
    'swf',
    'tar',
    'tbz',
    'tbz2',
    'tga',
    'tgz',
    'thmx',
    'tif',
    'tiff',
    'tlz',
    'ttc',
    'ttf',
    'txz',
    'udf',
    'uvh',
    'uvi',
    'uvm',
    'uvp',
    'uvs',
    'uvu',
    'viv',
    'vob',
    'war',
    'wav',
    'wax',
    'wbmp',
    'wdp',
    'weba',
    'webm',
    'webp',
    'whl',
    'wim',
    'wm',
    'wma',
    'wmv',
    'wmx',
    'woff',
    'woff2',
    'wrm',
    'wvx',
    'xbm',
    'xif',
    'xla',
    'xlam',
    'xls',
    'xlsb',
    'xlsm',
    'xlsx',
    'xlt',
    'xltm',
    'xltx',
    'xm',
    'xmind',
    'xpi',
    'xpm',
    'xwd',
    'xz',
    'z',
    'zip',
    'zipx'
]);
const isBinaryPath = (filePath)=>binaryExtensions.has(_nodepath.extname(filePath).slice(1).toLowerCase());
// TODO: emit errors properly. Example: EMFILE on Macos.
const foreach = (val, fn)=>{
    if (val instanceof Set) {
        val.forEach(fn);
    } else {
        fn(val);
    }
};
const addAndConvert = (main, prop, item)=>{
    let container = main[prop];
    if (!(container instanceof Set)) {
        main[prop] = container = new Set([
            container
        ]);
    }
    container.add(item);
};
const clearItem = (cont)=>(key)=>{
        const set = cont[key];
        if (set instanceof Set) {
            set.clear();
        } else {
            delete cont[key];
        }
    };
const delFromSet = (main, prop, item)=>{
    const container = main[prop];
    if (container instanceof Set) {
        container.delete(item);
    } else if (container === item) {
        delete main[prop];
    }
};
const isEmptySet = (val)=>val instanceof Set ? val.size === 0 : !val;
const FsWatchInstances = new Map();
/**
 * Instantiates the fs_watch interface
 * @param path to be watched
 * @param options to be passed to fs_watch
 * @param listener main event handler
 * @param errHandler emits info about errors
 * @param emitRaw emits raw event data
 * @returns {NativeFsWatcher}
 */ function createFsWatchInstance(path, options, listener, errHandler, emitRaw) {
    const handleEvent = (rawEvent, evPath)=>{
        listener(path);
        emitRaw(rawEvent, evPath, {
            watchedPath: path
        });
        // emit based on events occurring for files from a directory's watcher in
        // case the file's watcher misses it (and rely on throttling to de-dupe)
        if (evPath && path !== evPath) {
            fsWatchBroadcast(_nodepath.resolve(path, evPath), KEY_LISTENERS, _nodepath.join(path, evPath));
        }
    };
    try {
        return (0, _nodefs.watch)(path, {
            persistent: options.persistent
        }, handleEvent);
    } catch (error) {
        errHandler(error);
        return undefined;
    }
}
/**
 * Helper for passing fs_watch event data to a collection of listeners
 * @param fullPath absolute path bound to fs_watch instance
 */ const fsWatchBroadcast = (fullPath, listenerType, val1, val2, val3)=>{
    const cont = FsWatchInstances.get(fullPath);
    if (!cont) return;
    foreach(cont[listenerType], (listener)=>{
        listener(val1, val2, val3);
    });
};
/**
 * Instantiates the fs_watch interface or binds listeners
 * to an existing one covering the same file system entry
 * @param path
 * @param fullPath absolute path
 * @param options to be passed to fs_watch
 * @param handlers container for event listener functions
 */ const setFsWatchListener = (path, fullPath, options, handlers)=>{
    const { listener, errHandler, rawEmitter } = handlers;
    let cont = FsWatchInstances.get(fullPath);
    let watcher;
    if (!options.persistent) {
        watcher = createFsWatchInstance(path, options, listener, errHandler, rawEmitter);
        if (!watcher) return;
        return watcher.close.bind(watcher);
    }
    if (cont) {
        addAndConvert(cont, KEY_LISTENERS, listener);
        addAndConvert(cont, KEY_ERR, errHandler);
        addAndConvert(cont, KEY_RAW, rawEmitter);
    } else {
        watcher = createFsWatchInstance(path, options, fsWatchBroadcast.bind(null, fullPath, KEY_LISTENERS), errHandler, fsWatchBroadcast.bind(null, fullPath, KEY_RAW));
        if (!watcher) return;
        watcher.on(EV.ERROR, async (error)=>{
            const broadcastErr = fsWatchBroadcast.bind(null, fullPath, KEY_ERR);
            if (cont) cont.watcherUnusable = true; // documented since Node 10.4.1
            // Workaround for https://github.com/joyent/node/issues/4337
            if (isWindows && error.code === 'EPERM') {
                try {
                    const fd = await (0, _promises.open)(path, 'r');
                    await fd.close();
                    broadcastErr(error);
                } catch (err) {
                // do nothing
                }
            } else {
                broadcastErr(error);
            }
        });
        cont = {
            listeners: listener,
            errHandlers: errHandler,
            rawEmitters: rawEmitter,
            watcher
        };
        FsWatchInstances.set(fullPath, cont);
    }
    // const index = cont.listeners.indexOf(listener);
    // removes this instance's listeners and closes the underlying fs_watch
    // instance if there are no more listeners left
    return ()=>{
        delFromSet(cont, KEY_LISTENERS, listener);
        delFromSet(cont, KEY_ERR, errHandler);
        delFromSet(cont, KEY_RAW, rawEmitter);
        if (isEmptySet(cont.listeners)) {
            // Check to protect against issue gh-730.
            // if (cont.watcherUnusable) {
            cont.watcher.close();
            // }
            FsWatchInstances.delete(fullPath);
            HANDLER_KEYS.forEach(clearItem(cont));
            // @ts-ignore
            cont.watcher = undefined;
            Object.freeze(cont);
        }
    };
};
// fs_watchFile helpers
// object to hold per-process fs_watchFile instances
// (may be shared across chokidar FSWatcher instances)
const FsWatchFileInstances = new Map();
/**
 * Instantiates the fs_watchFile interface or binds listeners
 * to an existing one covering the same file system entry
 * @param path to be watched
 * @param fullPath absolute path
 * @param options options to be passed to fs_watchFile
 * @param handlers container for event listener functions
 * @returns closer
 */ const setFsWatchFileListener = (path, fullPath, options, handlers)=>{
    const { listener, rawEmitter } = handlers;
    let cont = FsWatchFileInstances.get(fullPath);
    // let listeners = new Set();
    // let rawEmitters = new Set();
    const copts = cont && cont.options;
    if (copts && (copts.persistent < options.persistent || copts.interval > options.interval)) {
        // "Upgrade" the watcher to persistence or a quicker interval.
        // This creates some unlikely edge case issues if the user mixes
        // settings in a very weird way, but solving for those cases
        // doesn't seem worthwhile for the added complexity.
        // listeners = cont.listeners;
        // rawEmitters = cont.rawEmitters;
        (0, _nodefs.unwatchFile)(fullPath);
        cont = undefined;
    }
    if (cont) {
        addAndConvert(cont, KEY_LISTENERS, listener);
        addAndConvert(cont, KEY_RAW, rawEmitter);
    } else {
        // TODO
        // listeners.add(listener);
        // rawEmitters.add(rawEmitter);
        cont = {
            listeners: listener,
            rawEmitters: rawEmitter,
            options,
            watcher: (0, _nodefs.watchFile)(fullPath, options, (curr, prev)=>{
                foreach(cont.rawEmitters, (rawEmitter)=>{
                    rawEmitter(EV.CHANGE, fullPath, {
                        curr,
                        prev
                    });
                });
                const currmtime = curr.mtimeMs;
                if (curr.size !== prev.size || currmtime > prev.mtimeMs || currmtime === 0) {
                    foreach(cont.listeners, (listener)=>listener(path, curr));
                }
            })
        };
        FsWatchFileInstances.set(fullPath, cont);
    }
    // const index = cont.listeners.indexOf(listener);
    // Removes this instance's listeners and closes the underlying fs_watchFile
    // instance if there are no more listeners left.
    return ()=>{
        delFromSet(cont, KEY_LISTENERS, listener);
        delFromSet(cont, KEY_RAW, rawEmitter);
        if (isEmptySet(cont.listeners)) {
            FsWatchFileInstances.delete(fullPath);
            (0, _nodefs.unwatchFile)(fullPath);
            cont.options = cont.watcher = undefined;
            Object.freeze(cont);
        }
    };
};
class NodeFsHandler {
    /**
   * Watch file for changes with fs_watchFile or fs_watch.
   * @param path to file or dir
   * @param listener on fs change
   * @returns closer for the watcher instance
   */ _watchWithNodeFs(path, listener) {
        const opts = this.fsw.options;
        const directory = _nodepath.dirname(path);
        const basename = _nodepath.basename(path);
        const parent = this.fsw._getWatchedDir(directory);
        parent.add(basename);
        const absolutePath = _nodepath.resolve(path);
        const options = {
            persistent: opts.persistent
        };
        if (!listener) listener = EMPTY_FN;
        let closer;
        if (opts.usePolling) {
            const enableBin = opts.interval !== opts.binaryInterval;
            options.interval = enableBin && isBinaryPath(basename) ? opts.binaryInterval : opts.interval;
            closer = setFsWatchFileListener(path, absolutePath, options, {
                listener,
                rawEmitter: this.fsw._emitRaw
            });
        } else {
            closer = setFsWatchListener(path, absolutePath, options, {
                listener,
                errHandler: this._boundHandleError,
                rawEmitter: this.fsw._emitRaw
            });
        }
        return closer;
    }
    /**
   * Watch a file and emit add event if warranted.
   * @returns closer for the watcher instance
   */ _handleFile(file, stats, initialAdd) {
        if (this.fsw.closed) {
            return;
        }
        const dirname = _nodepath.dirname(file);
        const basename = _nodepath.basename(file);
        const parent = this.fsw._getWatchedDir(dirname);
        // stats is always present
        let prevStats = stats;
        // if the file is already being watched, do nothing
        if (parent.has(basename)) return;
        const listener = async (path, newStats)=>{
            if (!this.fsw._throttle(THROTTLE_MODE_WATCH, file, 5)) return;
            if (!newStats || newStats.mtimeMs === 0) {
                try {
                    const newStats = await (0, _promises.stat)(file);
                    if (this.fsw.closed) return;
                    // Check that change event was not fired because of changed only accessTime.
                    const at = newStats.atimeMs;
                    const mt = newStats.mtimeMs;
                    if (!at || at <= mt || mt !== prevStats.mtimeMs) {
                        this.fsw._emit(EV.CHANGE, file, newStats);
                    }
                    if ((isMacos || isLinux || isFreeBSD) && prevStats.ino !== newStats.ino) {
                        this.fsw._closeFile(path);
                        prevStats = newStats;
                        const closer = this._watchWithNodeFs(file, listener);
                        if (closer) this.fsw._addPathCloser(path, closer);
                    } else {
                        prevStats = newStats;
                    }
                } catch (error) {
                    // Fix issues where mtime is null but file is still present
                    this.fsw._remove(dirname, basename);
                }
            // add is about to be emitted if file not already tracked in parent
            } else if (parent.has(basename)) {
                // Check that change event was not fired because of changed only accessTime.
                const at = newStats.atimeMs;
                const mt = newStats.mtimeMs;
                if (!at || at <= mt || mt !== prevStats.mtimeMs) {
                    this.fsw._emit(EV.CHANGE, file, newStats);
                }
                prevStats = newStats;
            }
        };
        // kick off the watcher
        const closer = this._watchWithNodeFs(file, listener);
        // emit an add event if we're supposed to
        if (!(initialAdd && this.fsw.options.ignoreInitial) && this.fsw._isntIgnored(file)) {
            if (!this.fsw._throttle(EV.ADD, file, 0)) return;
            this.fsw._emit(EV.ADD, file, stats);
        }
        return closer;
    }
    /**
   * Handle symlinks encountered while reading a dir.
   * @param entry returned by readdirp
   * @param directory path of dir being read
   * @param path of this item
   * @param item basename of this item
   * @returns true if no more processing is needed for this entry.
   */ async _handleSymlink(entry, directory, path, item) {
        if (this.fsw.closed) {
            return;
        }
        const full = entry.fullPath;
        const dir = this.fsw._getWatchedDir(directory);
        if (!this.fsw.options.followSymlinks) {
            // watch symlink directly (don't follow) and detect changes
            this.fsw._incrReadyCount();
            let linkPath;
            try {
                linkPath = await (0, _promises.realpath)(path);
            } catch (e) {
                this.fsw._emitReady();
                return true;
            }
            if (this.fsw.closed) return;
            if (dir.has(item)) {
                if (this.fsw._symlinkPaths.get(full) !== linkPath) {
                    this.fsw._symlinkPaths.set(full, linkPath);
                    this.fsw._emit(EV.CHANGE, path, entry.stats);
                }
            } else {
                dir.add(item);
                this.fsw._symlinkPaths.set(full, linkPath);
                this.fsw._emit(EV.ADD, path, entry.stats);
            }
            this.fsw._emitReady();
            return true;
        }
        // don't follow the same symlink more than once
        if (this.fsw._symlinkPaths.has(full)) {
            return true;
        }
        this.fsw._symlinkPaths.set(full, true);
    }
    _handleRead(directory, initialAdd, wh, target, dir, depth, throttler) {
        // Normalize the directory name on Windows
        directory = _nodepath.join(directory, '');
        const throttleKey = target ? `${directory}:${target}` : directory;
        throttler = this.fsw._throttle('readdir', throttleKey, 1000);
        if (!throttler) return;
        const previous = this.fsw._getWatchedDir(wh.path);
        const current = new Set();
        let stream = this.fsw._readdirp(directory, {
            fileFilter: (entry)=>wh.filterPath(entry),
            directoryFilter: (entry)=>wh.filterDir(entry)
        });
        if (!stream) return;
        stream.on(STR_DATA, async (entry)=>{
            if (this.fsw.closed) {
                stream = undefined;
                return;
            }
            const item = entry.path;
            let path = _nodepath.join(directory, item);
            current.add(item);
            if (entry.stats.isSymbolicLink() && await this._handleSymlink(entry, directory, path, item)) {
                return;
            }
            if (this.fsw.closed) {
                stream = undefined;
                return;
            }
            // Files that present in current directory snapshot
            // but absent in previous are added to watch list and
            // emit `add` event.
            if (item === target || !target && !previous.has(item)) {
                this.fsw._incrReadyCount();
                // ensure relativeness of path is preserved in case of watcher reuse
                path = _nodepath.join(dir, _nodepath.relative(dir, path));
                this._addToNodeFs(path, initialAdd, wh, depth + 1);
            }
        }).on(EV.ERROR, this._boundHandleError);
        return new Promise((resolve, reject)=>{
            if (!stream) return reject();
            stream.once(STR_END, ()=>{
                if (this.fsw.closed) {
                    stream = undefined;
                    return;
                }
                const wasThrottled = throttler ? throttler.clear() : false;
                resolve(undefined);
                // Files that absent in current directory snapshot
                // but present in previous emit `remove` event
                // and are removed from @watched[directory].
                previous.getChildren().filter((item)=>{
                    return item !== directory && !current.has(item);
                }).forEach((item)=>{
                    this.fsw._remove(directory, item);
                });
                stream = undefined;
                // one more time for any missed in case changes came in extremely quickly
                if (wasThrottled) this._handleRead(directory, false, wh, target, dir, depth, throttler);
            });
        });
    }
    /**
   * Read directory to add / remove files from `@watched` list and re-read it on change.
   * @param dir fs path
   * @param stats
   * @param initialAdd
   * @param depth relative to user-supplied path
   * @param target child path targeted for watch
   * @param wh Common watch helpers for this path
   * @param realpath
   * @returns closer for the watcher instance.
   */ async _handleDir(dir, stats, initialAdd, depth, target, wh, realpath) {
        const parentDir = this.fsw._getWatchedDir(_nodepath.dirname(dir));
        const tracked = parentDir.has(_nodepath.basename(dir));
        if (!(initialAdd && this.fsw.options.ignoreInitial) && !target && !tracked) {
            this.fsw._emit(EV.ADD_DIR, dir, stats);
        }
        // ensure dir is tracked (harmless if redundant)
        parentDir.add(_nodepath.basename(dir));
        this.fsw._getWatchedDir(dir);
        let throttler;
        let closer;
        const oDepth = this.fsw.options.depth;
        if ((oDepth == null || depth <= oDepth) && !this.fsw._symlinkPaths.has(realpath)) {
            if (!target) {
                await this._handleRead(dir, initialAdd, wh, target, dir, depth, throttler);
                if (this.fsw.closed) return;
            }
            closer = this._watchWithNodeFs(dir, (dirPath, stats)=>{
                // if current directory is removed, do nothing
                if (stats && stats.mtimeMs === 0) return;
                this._handleRead(dirPath, false, wh, target, dir, depth, throttler);
            });
        }
        return closer;
    }
    /**
   * Handle added file, directory, or glob pattern.
   * Delegates call to _handleFile / _handleDir after checks.
   * @param path to file or ir
   * @param initialAdd was the file added at watch instantiation?
   * @param priorWh depth relative to user-supplied path
   * @param depth Child path actually targeted for watch
   * @param target Child path actually targeted for watch
   */ async _addToNodeFs(path, initialAdd, priorWh, depth, target) {
        const ready = this.fsw._emitReady;
        if (this.fsw._isIgnored(path) || this.fsw.closed) {
            ready();
            return false;
        }
        const wh = this.fsw._getWatchHelpers(path);
        if (priorWh) {
            wh.filterPath = (entry)=>priorWh.filterPath(entry);
            wh.filterDir = (entry)=>priorWh.filterDir(entry);
        }
        // evaluate what is at the path we're being asked to watch
        try {
            const stats = await statMethods[wh.statMethod](wh.watchPath);
            if (this.fsw.closed) return;
            if (this.fsw._isIgnored(wh.watchPath, stats)) {
                ready();
                return false;
            }
            const follow = this.fsw.options.followSymlinks;
            let closer;
            if (stats.isDirectory()) {
                const absPath = _nodepath.resolve(path);
                const targetPath = follow ? await (0, _promises.realpath)(path) : path;
                if (this.fsw.closed) return;
                closer = await this._handleDir(wh.watchPath, stats, initialAdd, depth, target, wh, targetPath);
                if (this.fsw.closed) return;
                // preserve this symlink's target path
                if (absPath !== targetPath && targetPath !== undefined) {
                    this.fsw._symlinkPaths.set(absPath, targetPath);
                }
            } else if (stats.isSymbolicLink()) {
                const targetPath = follow ? await (0, _promises.realpath)(path) : path;
                if (this.fsw.closed) return;
                const parent = _nodepath.dirname(wh.watchPath);
                this.fsw._getWatchedDir(parent).add(wh.watchPath);
                this.fsw._emit(EV.ADD, wh.watchPath, stats);
                closer = await this._handleDir(parent, stats, initialAdd, depth, path, wh, targetPath);
                if (this.fsw.closed) return;
                // preserve this symlink's target path
                if (targetPath !== undefined) {
                    this.fsw._symlinkPaths.set(_nodepath.resolve(path), targetPath);
                }
            } else {
                closer = this._handleFile(wh.watchPath, stats, initialAdd);
            }
            ready();
            if (closer) this.fsw._addPathCloser(path, closer);
            return false;
        } catch (error) {
            if (this.fsw._handleError(error)) {
                ready();
                return path;
            }
        }
    }
    constructor(fsW){
        _define_property(this, "fsw", void 0);
        _define_property(this, "_boundHandleError", void 0);
        this.fsw = fsW;
        this._boundHandleError = (error)=>fsW._handleError(error);
    }
}

},
function (module, exports) {
/**
 * Decides how the "src" folder of the local client & the server are merged, when they meet in a full sync.
 *
 * It is a three way merge, the way git or any file synchronizer does it. Next to the two versions of every file, the
 * local client keeps a third one : the hash every file had the last time both sides were known to be the same (the
 * "base", kept in ".local-client/sync-state.json"). Comparing each side with the base tells which side changed :
 *  - only the server changed it  : the server version is written to the disk.
 *  - only the local copy changed : the item is sent to the server.
 *  - both of them changed it     : the newer change wins. The local side is dated by the modification time of its
 *                                  files, the server side by "updatedAt" of the row, which mongoose keeps up to date.
 *                                  Whatever loses is copied into ".local-client/backups" first, so nothing is lost.
 *
 * The server stores one row per item and an item is a folder of files (yaml, code, versions, hooks), so the files are
 * compared one by one but an item is always sent to the server as a whole folder, the way the file watcher sends it.
 *
 * Without a base (the very first sync of the folder) nothing can tell a local edit from a stale file. The modification
 * time does not help either : a git clone or a checkout dates every file "now". So the first sync keeps the old
 * behavior, the server wins, and every local file which differed from it is backed up before being replaced.
 *
 * Everything here is pure & synchronous, the local client does the file system & the web socket work around it.
 */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get getLocalChangesOverwrittenByServer () {
        return getLocalChangesOverwrittenByServer;
    },
    get getUnitOfPath () {
        return getUnitOfPath;
    },
    get getUnitsOfBase () {
        return getUnitsOfBase;
    },
    get guardUnitDeletions () {
        return guardUnitDeletions;
    },
    get hashContent () {
        return hashContent;
    },
    get hashUnit () {
        return hashUnit;
    },
    get isIgnoredName () {
        return isIgnoredName;
    },
    get isIgnoredPath () {
        return isIgnoredPath;
    },
    get isInCategory () {
        return isInCategory;
    },
    get planFullSync () {
        return planFullSync;
    }
});
const _crypto = require("crypto");
const IGNORED_FILE_NAMES = new Set([
    'Thumbs.db',
    'desktop.ini'
]);
// Swap & backup files of editors, and the temporary files of the "safe write" of JetBrains IDEs.
const IGNORED_FILE_SUFFIXES = [
    '~',
    '.swp',
    '.swo',
    '.swx',
    '___jb_tmp___',
    '___jb_old___'
];
function isIgnoredName(name) {
    return name.startsWith('.') || IGNORED_FILE_NAMES.has(name) || IGNORED_FILE_SUFFIXES.some((suffix)=>name.endsWith(suffix));
}
function isIgnoredPath(relPath) {
    return relPath.split('/').some(isIgnoredName);
}
function hashContent(content) {
    const isBinary = content.subarray(0, 8000).includes(0);
    const normalized = isBinary ? content : Buffer.from(content.toString('utf8').replace(/\r\n?/g, '\n').trim(), 'utf8');
    return _crypto.createHash('sha1').update(normalized).digest('hex');
}
function hashUnit(fileHashes) {
    const hash = _crypto.createHash('sha1');
    for (const relPath of [
        ...fileHashes.keys()
    ].sort())hash.update(`${relPath}\0${fileHashes.get(relPath)}\n`);
    return hash.digest('hex');
}
function getUnitOfPath(relPath, categories) {
    const segments = relPath.split('/');
    if (segments[0] !== 'src' || segments.length < 3) return null;
    const category = segments[1];
    if (!categories.mergeable.has(category)) return null;
    if (categories.singleFolder.has(category)) {
        return {
            category,
            unitPath: segments.slice(0, 2).join('/')
        };
    }
    if (segments.length < 4) return null; // A file straight in the folder of the category is not an item.
    return {
        category,
        unitPath: segments.slice(0, 3).join('/')
    };
}
function isInCategory(relPath, categories) {
    const segments = relPath.split('/');
    return segments[0] === 'src' && segments.length > 2 && categories.all.has(segments[1]);
}
function planFullSync(input) {
    const { local, server, base, categories } = input;
    const isFirstSync = !base;
    const plan = {
        writeLocal: [],
        deleteLocal: [],
        backupLocal: [],
        backupServer: [],
        pushUnits: [],
        deleteUnits: [],
        restoredUnits: [],
        conflicts: [],
        base: new Map()
    };
    const filesOfUnits = new Map();
    const serverOwned = [];
    for (const relPath of new Set([
        ...local.keys(),
        ...server.keys(),
        ...base ? base.keys() : []
    ])){
        const unit = getUnitOfPath(relPath, categories);
        if (!unit) {
            serverOwned.push(relPath);
            continue;
        }
        let filesOfUnit = filesOfUnits.get(unit.unitPath);
        if (!filesOfUnit) {
            filesOfUnit = {
                unit,
                relPaths: []
            };
            filesOfUnits.set(unit.unitPath, filesOfUnit);
        }
        filesOfUnit.relPaths.push(relPath);
    }
    for (const relPath of serverOwned)planServerOwnedFile(plan, input, relPath);
    const deletionCandidates = [];
    for (const { unit, relPaths } of filesOfUnits.values()){
        const isDeletionCandidate = planUnit(plan, input, unit, relPaths.map((relPath)=>getFileDecision(relPath, local, server, base, isFirstSync)));
        if (isDeletionCandidate) deletionCandidates.push(unit);
    }
    const localHasAnyUnit = [
        ...local.keys()
    ].some((relPath)=>!!getUnitOfPath(relPath, categories));
    const { allowed, refused } = guardUnitDeletions(deletionCandidates, getUnitsOfBase(base, categories), localHasAnyUnit, input.maxUnitDeletions, categories);
    for (const unit of allowed){
        plan.deleteUnits.push(unit);
        for (const relPath of filesOfUnits.get(unit.unitPath).relPaths){
            if (server.has(relPath)) plan.backupServer.push(relPath);
            if (base?.has(relPath)) plan.base.set(relPath, base.get(relPath)); // until the server confirms the deletion.
        }
    }
    for (const unit of refused){
        plan.restoredUnits.push(unit);
        for (const relPath of filesOfUnits.get(unit.unitPath).relPaths){
            const serverFile = server.get(relPath);
            if (!serverFile) continue;
            plan.writeLocal.push(relPath);
            plan.base.set(relPath, serverFile.hash);
        }
    }
    return plan;
}
function guardUnitDeletions(candidates, unitsOfBaseByCategory, localHasAnyUnit, maxUnitDeletions, categories) {
    const deletable = candidates.filter((unit)=>categories.deletable.has(unit.category));
    const refused = candidates.filter((unit)=>!categories.deletable.has(unit.category));
    if (!deletable.length) {
        return {
            allowed: [],
            refused
        };
    }
    if (!localHasAnyUnit || deletable.length > maxUnitDeletions) {
        return {
            allowed: [],
            refused: candidates
        };
    }
    const deletedByCategory = new Map();
    for (const unit of deletable)deletedByCategory.set(unit.category, (deletedByCategory.get(unit.category) || 0) + 1);
    const allowed = [];
    for (const unit of deletable){
        const unitsOfCategory = unitsOfBaseByCategory.get(unit.category)?.size || 0;
        if (unitsOfCategory > 1 && deletedByCategory.get(unit.category) >= unitsOfCategory) refused.push(unit);
        else allowed.push(unit);
    }
    return {
        allowed,
        refused
    };
}
function getUnitsOfBase(base, categories) {
    const unitsByCategory = new Map();
    for (const relPath of base ? base.keys() : []){
        const unit = getUnitOfPath(relPath, categories);
        if (!unit) continue;
        if (!unitsByCategory.has(unit.category)) unitsByCategory.set(unit.category, new Set());
        unitsByCategory.get(unit.category).add(unit.unitPath);
    }
    return unitsByCategory;
}
function getLocalChangesOverwrittenByServer(incoming, local, base, categories, receivedUnits = new Set()) {
    const overwritten = [];
    for (const [relPath, incomingHash] of incoming){
        const localHash = local.get(relPath);
        if (localHash === undefined || localHash === incomingHash || !isInCategory(relPath, categories)) continue;
        if (base && localHash === base.get(relPath)) continue; // unchanged since the last sync, nothing of it is lost.
        if (receivedUnits.has(getUnitOfPath(relPath, categories)?.unitPath)) continue;
        overwritten.push(relPath);
    }
    return overwritten;
}
function getFileDecision(relPath, local, server, base, isFirstSync) {
    const decision = {
        relPath,
        localHash: local.get(relPath)?.hash,
        serverHash: server.get(relPath)?.hash,
        baseHash: base?.get(relPath),
        kind: 'same'
    };
    if (decision.localHash === decision.serverHash) decision.kind = 'same';
    else if (isFirstSync) decision.kind = 'conflict';
    else {
        const isLocalChanged = decision.localHash !== decision.baseHash;
        const isServerChanged = decision.serverHash !== decision.baseHash;
        if (!isLocalChanged) decision.kind = 'pull';
        else if (!isServerChanged) decision.kind = 'local';
        else decision.kind = 'conflict';
    }
    return decision;
}
/** Generated files & the files of the categories which are not merged : the server is the only one writing them. */ function planServerOwnedFile(plan, input, relPath) {
    const localHash = input.local.get(relPath)?.hash;
    const serverHash = input.server.get(relPath)?.hash;
    const baseHash = input.base?.get(relPath);
    if (localHash !== serverHash) {
        if (serverHash !== undefined) plan.writeLocal.push(relPath);
        else plan.deleteLocal.push(relPath);
        if (localHash !== undefined && localHash !== baseHash && isInCategory(relPath, input.categories)) plan.backupLocal.push(relPath);
    }
    if (serverHash !== undefined) plan.base.set(relPath, serverHash);
}
/** Returns true when the whole folder of the item was deleted locally & nothing else happened to it since the last sync. */ function planUnit(plan, input, unit, files) {
    const isFirstSync = !input.base;
    const pull = (file, withBackup)=>{
        if (file.serverHash !== undefined) plan.writeLocal.push(file.relPath);
        else plan.deleteLocal.push(file.relPath);
        if (withBackup && file.localHash !== undefined && file.localHash !== file.baseHash) plan.backupLocal.push(file.relPath);
    };
    const keepServerAsBase = ()=>{
        for (const file of files)if (file.serverHash !== undefined) plan.base.set(file.relPath, file.serverHash);
    };
    const differing = files.filter((file)=>file.kind !== 'same');
    if (!differing.length) {
        keepServerAsBase();
        return false;
    }
    const hasLocal = files.some((file)=>file.localHash !== undefined);
    const isServerChanged = files.some((file)=>file.serverHash !== file.baseHash);
    // The server lost it, or never had it : sent again, whatever the last sync knew of it.
    if (hasLocal && input.unsaved?.has(unit.unitPath) && files.every((file)=>file.serverHash === undefined)) {
        plan.pushUnits.push(unit);
        return false;
    }
    // What is on the disk is exactly what the server confirmed receiving, so the server version is its outcome : the
    // server may have tidied it (trimmed the code, written the yaml its own way) or somebody changed it after that.
    // Either way it is taken as it is, & it is no loss of a local change, so nothing is backed up.
    const localUnitHash = hasLocal ? hashUnit(new Map(files.filter((file)=>file.localHash !== undefined).map((file)=>[
            file.relPath,
            file.localHash
        ]))) : undefined;
    if (!isFirstSync && localUnitHash && input.pushed.get(unit.unitPath) === localUnitHash && isServerChanged) {
        for (const file of differing)pull(file, false);
        keepServerAsBase();
        return false;
    }
    const conflicts = differing.filter((file)=>file.kind === 'conflict');
    if (conflicts.length) {
        const newerSide = isFirstSync ? null : getNewerSide(files, input);
        const winner = newerSide || 'server';
        for (const file of conflicts)file.kind = winner === 'local' ? 'local' : 'pull';
        if (!isFirstSync) {
            plan.conflicts.push({
                unit,
                winner,
                isWinnerNewer: !!newerSide
            });
        }
    }
    const localChanges = differing.filter((file)=>file.kind === 'local');
    // The whole folder is gone locally.
    if (!hasLocal) {
        if (localChanges.length && !isServerChanged) return true; // deleted locally, untouched on the server : see "guardUnitDeletions".
        for (const file of differing)pull(file, true); // The server changed it after it was deleted locally, keep the newer one.
        keepServerAsBase();
        return false;
    }
    // Files of an item which lost some of its files & did not change otherwise were lost, not removed on purpose : a
    // removed hook or version also changes the yaml of the item. Sent as it is, the item would lose that code on the
    // server as well, so the missing files are written back. A website is the files it has : one taken away is gone.
    const isLooseFiles = !!input.categories.looseFiles?.has(unit.category);
    if (localChanges.length && !isLooseFiles && localChanges.every((file)=>file.localHash === undefined)) {
        for (const file of localChanges)file.kind = 'pull';
    }
    if (!differing.some((file)=>file.kind === 'local')) {
        for (const file of differing)pull(file, true);
        keepServerAsBase();
        return false;
    }
    // Sent to the server as a whole folder. The files only the server changed are written first, so the folder which is
    // sent carries the changes of both sides.
    plan.pushUnits.push(unit);
    for (const file of differing){
        if (file.kind === 'pull') pull(file, true);
        else if (file.serverHash !== undefined && file.serverHash !== file.baseHash) plan.backupServer.push(file.relPath); // a newer local change replaces it.
    }
    for (const file of files){
        // The server does not have the local version of the files which are sent, so they keep their old base until the
        // next full sync tells how it went. Every other file is the same on both sides now.
        const baseHash = file.kind === 'local' ? file.baseHash : file.serverHash;
        if (baseHash !== undefined) plan.base.set(file.relPath, baseHash);
    }
    return false;
}
/**
 * Both sides changed the item since the last sync. The local change is dated by the newest of the files which changed
 * locally, the server change by "updatedAt" of the row. Null when either of them is not known : the server wins then,
 * its version is kept & the local one is backed up.
 */ function getNewerSide(files, input) {
    let localTime;
    for (const file of files){
        if (file.localHash === undefined || file.localHash === file.baseHash) continue;
        const mtimeMs = input.local.get(file.relPath)?.mtimeMs;
        if (mtimeMs !== undefined && (localTime === undefined || mtimeMs > localTime)) localTime = mtimeMs;
    }
    let serverTime;
    for (const file of files){
        const updatedAt = input.server.get(file.relPath)?.updatedAt;
        if (updatedAt !== undefined && (serverTime === undefined || updatedAt > serverTime)) serverTime = updatedAt;
    }
    if (localTime === undefined || serverTime === undefined) return null;
    return localTime + input.clockOffsetMs > serverTime ? 'local' : 'server';
}

},
function (module, exports) {
/**
 * `npm run test` of the local client (see "startTestMode" in local-client.ts) : the arguments, the report printed
 * while the server runs the test cases, and the coverage files written for the IDE. Everything here is pure, the
 * local client does the socket and the file system work around it. Bundled into the local client like sync-merge.ts,
 * so nothing is imported at runtime : the shapes of the server are typed here again (they are never renamed there).
 */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get TEST_RUN_EVENT () {
        return TEST_RUN_EVENT;
    },
    get TEST_RUN_STATUS () {
        return TEST_RUN_STATUS;
    },
    get TestRunReporter () {
        return TestRunReporter;
    },
    get coverageSummaryJson () {
        return coverageSummaryJson;
    },
    get coverageTableLines () {
        return coverageTableLines;
    },
    get exitCodeOf () {
        return exitCodeOf;
    },
    get formatDuration () {
        return formatDuration;
    },
    get lcovReport () {
        return lcovReport;
    },
    get makeColors () {
        return makeColors;
    },
    get messageLines () {
        return messageLines;
    },
    get parseTestArgs () {
        return parseTestArgs;
    },
    get usage () {
        return usage;
    }
});
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const TEST_RUN_EVENT = {
    PLAN: 'PLAN',
    TEST_CASE_STARTED: 'TEST_CASE_STARTED',
    TEST_CASE_FINISHED: 'TEST_CASE_FINISHED',
    FINISHED: 'FINISHED'
};
const TEST_RUN_STATUS = {
    RUNNING: 'RUNNING',
    PASSED: 'PASSED',
    FAILED: 'FAILED',
    CANCELLED: 'CANCELLED',
    ERROR: 'ERROR'
};
function parseTestArgs(argv) {
    const args = {
        coverage: true,
        bail: false,
        sync: true,
        push: false,
        coverageDir: 'coverage',
        verbose: false,
        help: false,
        errors: []
    };
    const words = [];
    const list = [
        ...argv || []
    ];
    const valueOf = (name, inline)=>{
        if (inline !== undefined) return inline;
        const next = list.shift();
        if (next === undefined) args.errors.push(`${name} needs a value.`);
        return next;
    };
    while(list.length){
        const arg = list.shift();
        if (arg === undefined) break;
        const eq = arg.indexOf('=');
        const name = arg.startsWith('--') && eq > 0 ? arg.slice(0, eq) : arg;
        const inline = arg.startsWith('--') && eq > 0 ? arg.slice(eq + 1) : undefined;
        switch(name){
            case '--filter':
            case '-f':
                {
                    const value = valueOf(name, inline);
                    if (value !== undefined) words.push(value);
                    break;
                }
            case '--no-coverage':
                args.coverage = false;
                break;
            case '--coverage':
                args.coverage = inline === undefined ? true : inline !== 'false';
                break;
            case '--bail':
            case '-b':
                args.bail = true;
                break;
            case '--verbose':
                args.verbose = true;
                break;
            case '--no-sync':
                args.sync = false;
                break;
            case '--push':
                args.push = true;
                args.sync = true;
                break;
            case '--sync':
                args.sync = inline === undefined ? true : inline !== 'false';
                break;
            case '--json':
                {
                    const value = valueOf(name, inline);
                    if (value !== undefined) args.json = value;
                    break;
                }
            case '--timeout':
                {
                    const value = valueOf(name, inline);
                    const millis = Number(value);
                    if (value !== undefined && (!(millis > 0) || !Number.isFinite(millis))) args.errors.push(`--timeout needs a number of milliseconds, got '${value}'.`);
                    else if (value !== undefined) args.timeoutMS = Math.round(millis);
                    break;
                }
            case '--coverage-dir':
                {
                    const value = valueOf(name, inline);
                    if (value !== undefined) args.coverageDir = value;
                    break;
                }
            case '--help':
            case '-h':
                args.help = true;
                break;
            default:
                if (arg.startsWith('-')) args.errors.push(`Unknown option '${arg}'.`);
                else words.push(arg);
        }
    }
    if (words.length) args.filter = words.join(' ').trim();
    return args;
}
function usage() {
    return [
        'Usage : npm run test -- [filter] [options]',
        '',
        'Runs the test cases of this account on the server and prints the result here.',
        'The changes of this folder are sent to the server first (unless "npm run start" runs here : it keeps the folder',
        'in sync), then the test cases run on the server, with their mocks, in the sandbox of the account.',
        '',
        '  filter, --filter <text>   only the test cases whose name, custom API or utility class contains <text>',
        '  --no-sync                 run what the server has, without sending the changes of this folder first',
        '  --push                    this folder wins where it differs from the server, also in its first sync (a CI job)',
        '  --no-coverage             do not collect the code coverage',
        '  --bail                    stop after the first test case file which fails',
        '  --verbose                 print the messages and the logs of failed tests whole (else their first lines)',
        '  --timeout <ms>            how long one test case file may run (default 60000)',
        '  --json <file>             write the whole result of the run to <file>',
        '  --coverage-dir <folder>   where the coverage files go (default "coverage")',
        '  --help                    this text',
        '',
        'Settings : local-client.config.js, or the variables AM_WEB_SOCKET_URL, AM_SYNC_TOKEN and AM_ADMIN_USER_PATH (a CI job).',
        'Exit code : 0 everything passed, 1 a test failed, 2 the run did not complete.',
        '',
        'Coverage : coverage/lcov.info is written for the IDE.',
        '  VS Code   : install "Coverage Gutters", then "Coverage Gutters: Watch" (or Display Coverage).',
        '  WebStorm  : Run > Show Coverage Data..., "+" and pick coverage/lcov.info.'
    ].join('\n');
}
function formatDuration(millis) {
    const ms = Math.max(0, Math.round(Number(millis) || 0));
    if (ms < 1000) return `${ms} ms`;
    if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
    const minutes = Math.floor(ms / 60_000);
    const seconds = Math.round(ms % 60_000 / 1000);
    return `${minutes} min ${seconds} s`;
}
function lcovReport(coverage, resolvePath) {
    const out = [];
    for (const file of coverage?.files || []){
        out.push('TN:');
        out.push(`SF:${resolvePath ? resolvePath(file.path) : file.path}`);
        const lines = Object.keys(file.lines || {}).map((line)=>Number(line)).filter((line)=>line > 0).sort((a, b)=>a - b);
        let hit = 0;
        for (const line of lines){
            const count = Math.max(0, Math.round(Number(file.lines[line]) || 0));
            if (count > 0) hit++;
            out.push(`DA:${line},${count}`);
        }
        out.push(`LF:${lines.length}`);
        out.push(`LH:${hit}`);
        out.push('end_of_record');
    }
    return out.length ? out.join('\n') + '\n' : '';
}
function coverageSummaryJson(coverage, resolvePath) {
    const summary = {};
    const entry = (totals)=>({
            lines: {
                total: totals.lines,
                covered: totals.covered,
                skipped: 0,
                pct: totals.percent
            }
        });
    summary.total = entry(coverage?.totals || {
        lines: 0,
        covered: 0,
        percent: 100
    });
    for (const file of coverage?.files || [])summary[resolvePath ? resolvePath(file.path) : file.path] = entry(file.totals);
    return summary;
}
function coverageTableLines(coverage, colors) {
    if (!coverage) return [];
    const lines = [];
    const files = [
        ...coverage.files || []
    ].sort((a, b)=>a.path.localeCompare(b.path));
    const width = Math.min(70, Math.max(20, ...files.map((file)=>file.path.length)));
    const pct = (value)=>`${value.toFixed(1).padStart(5)} %`;
    const tone = (value)=>value >= 80 ? colors.green : value >= 50 ? colors.yellow : colors.red;
    lines.push(`${colors.bold('Coverage')} : ${tone(coverage.totals.percent)(pct(coverage.totals.percent))} of the lines ran (${coverage.totals.covered}/${coverage.totals.lines}) in ${files.length} file${files.length === 1 ? '' : 's'}`);
    for (const file of files){
        const name = file.path.length > width ? '…' + file.path.slice(file.path.length - width + 1) : file.path;
        lines.push(`  ${name.padEnd(width)}  ${tone(file.totals.percent)(pct(file.totals.percent))}  ${String(file.totals.covered).padStart(4)}/${String(file.totals.lines).padEnd(4)}${uncoveredLines(file, colors)}`);
    }
    for (const warning of coverage.warnings || [])lines.push(`  ${colors.yellow('!')} ${warning}`);
    return lines;
}
/** The lines which did not run, as ranges : " 12-14, 20". Empty when everything ran or nothing is known. */ function uncoveredLines(file, colors) {
    const missed = Object.keys(file.lines || {}).map((line)=>Number(line)).filter((line)=>!(file.lines[line] > 0)).sort((a, b)=>a - b);
    if (!missed.length) return '';
    const ranges = [];
    let start = missed[0];
    let previous = missed[0];
    for(let index = 1; index <= missed.length; index++){
        const line = missed[index];
        if (line === previous + 1) {
            previous = line;
            continue;
        }
        ranges.push(start === previous ? `${start}` : `${start}-${previous}`);
        start = line;
        previous = line;
    }
    let text = ranges.join(', ');
    if (text.length > 40) text = text.slice(0, 37) + '...';
    return `  ${colors.dim('missed ' + text)}`;
}
/** The most lines of a message which are printed without `--verbose`. */ const MESSAGE_LINES = 10;
function messageLines(message, verbose) {
    const lines = String(message ?? '').replace(/\r\n?/g, '\n').replace(/^\s*\n/, '').trimEnd().split('\n');
    if (verbose || lines.length <= MESSAGE_LINES) return lines;
    return [
        ...lines.slice(0, MESSAGE_LINES),
        `… ${lines.length - MESSAGE_LINES} more line${lines.length - MESSAGE_LINES === 1 ? '' : 's'} (--verbose prints them)`
    ];
}
function makeColors(enabled) {
    const wrap = (open, close)=>(text)=>enabled ? `\x1b[${open}m${text}\x1b[${close}m` : text;
    return {
        green: wrap('32', '39'),
        red: wrap('31', '39'),
        yellow: wrap('33', '39'),
        cyan: wrap('36', '39'),
        dim: wrap('2', '22'),
        bold: wrap('1', '22')
    };
}
class TestRunReporter {
    /** A message of an error, line by line : a database and generated code often say the important part later on. */ printMessage(message, indent) {
        const lines = messageLines(message, this.verbose);
        for (const line of lines)this.out(`${indent}${this.colors.red(line)}`);
    }
    onProgress(progress) {
        const c = this.colors;
        if (progress.eventType === TEST_RUN_EVENT.PLAN) {
            this.startedAt = progress.at || Date.now();
            const files = progress.plan || [];
            for (const item of files)this.plan.set(item._id, item.smallTests.length);
            const tests = progress.totalSmallTests || 0;
            const where = progress.serverName ? ` on ${progress.serverName}` : '';
            this.out('');
            this.out(`${c.bold(`Running ${files.length} test case file${files.length === 1 ? '' : 's'}, ${tests} test${tests === 1 ? '' : 's'}`)}${c.dim(where)}`);
            this.out('');
            if (!files.length) this.out(c.yellow('  No test case matches. Write one in the Test Cases page of the admin panel, or in "src/Test cases" of this folder.'));
        } else if (progress.eventType === TEST_RUN_EVENT.TEST_CASE_FINISHED && progress.result) {
            this.printTestCase(progress.result);
        }
    }
    printTestCase(result) {
        const c = this.colors;
        const passed = result.smallTestCases.filter((test)=>test.testCasePass).length;
        const total = result.smallTestCases.length;
        const mark = result.testCasePass ? c.green('✔') : c.red('✖');
        const target = result.target ? c.dim(` (${result.testCaseType === 'UTILITY_CLASS' ? 'utility class' : 'custom API'} ${result.target})`) : '';
        const counts = result.testCasePass ? c.dim(`${total} test${total === 1 ? '' : 's'}, ${formatDuration(result.durationMS)}`) : c.red(`${total - passed} of ${total} failed`) + c.dim(`, ${formatDuration(result.durationMS)}`);
        this.out(`${mark} ${c.bold(result.name)}${target}  ${counts}`);
        if (result.message && !result.smallTestCases.length) {
            this.printMessage(result.message, '      ');
            this.printStack(result.stack);
        }
        for (const test of result.smallTestCases){
            if (test.testCasePass) this.out(`    ${c.green('✔')} ${c.dim(test.name)}${test.durationMS > 250 ? c.yellow(` (${formatDuration(test.durationMS)})`) : ''}`);
            else {
                this.out(`    ${c.red('✖')} ${test.name}`);
                if (test.message) this.printMessage(test.message, '        ');
                if (test.expected !== undefined || test.actual !== undefined) {
                    this.out(`        ${c.green('expected')} : ${this.oneLine(test.expected)}`);
                    this.out(`        ${c.red('actual  ')} : ${this.oneLine(test.actual)}`);
                }
                this.printStack(test.stack);
            }
        }
        const logs = result.logs || [];
        for (const log of this.verbose ? logs : logs.slice(0, 20))this.out(`      ${c.dim('log')} ${this.verbose ? String(log) : this.oneLine(log)}`);
        if (!this.verbose && logs.length > 20) this.out(`      ${c.dim(`… and ${logs.length - 20} more logs (--verbose prints them)`)}`);
        if (!result.testCasePass) this.failures.push(result);
    }
    /** The frames of the code of the account : a test file (MainSandbox.ts), a utility class or a custom API, never the ones of the server. */ printStack(stack) {
        const lines = Array.isArray(stack) ? stack : typeof stack === 'string' ? stack.split('\n') : [];
        const internal = /[\\/](src|node_modules|bundle_am|bundle_store)[\\/]|node:internal|EvalUtils|SandboxUtils|OverrideRequire/;
        const all = lines.map((line)=>String(line).trim()).filter((line)=>line.startsWith('at '));
        const at = this.verbose ? all : all.filter((line)=>!internal.test(line)).slice(0, 3);
        for (const line of at)this.out(`        ${this.colors.dim(line)}`);
    }
    oneLine(value) {
        let text = typeof value === 'string' ? value : JSON.stringify(value);
        if (text === undefined) text = 'undefined';
        text = text.replace(/\s*\n\s*/g, ' ');
        return text.length > 160 ? text.slice(0, 157) + '...' : text;
    }
    /** The end : the totals, the coverage, and where the failures are. Returns the exit code of the process. */ onFinished(result) {
        const c = this.colors;
        const summary = result.summary;
        this.out('');
        if (result.status === TEST_RUN_STATUS.ERROR) {
            this.out(`${c.red('✖ The run failed')} : ${result.error || 'unknown error'}`);
            return 2;
        }
        const parts = [];
        parts.push(c.green(`${summary.passed} passed`));
        if (summary.failed) parts.push(c.red(`${summary.failed} failed`));
        parts.push(`${summary.total} total`);
        if (summary.testCasesFailed) parts.push(c.red(`${summary.testCasesFailed} of ${summary.testCases} file${summary.testCases === 1 ? '' : 's'} failed`));
        this.out(`${c.bold('Tests')} : ${parts.join(', ')} ${c.dim(`in ${formatDuration(result.durationMS || Date.now() - this.startedAt)}`)}`);
        if (result.status === TEST_RUN_STATUS.CANCELLED) this.out(c.yellow('The run was cancelled before every test case ran.'));
        for (const line of coverageTableLines(result.coverage, c))this.out(line);
        if (result.status === TEST_RUN_STATUS.CANCELLED) return 2;
        return result.status === TEST_RUN_STATUS.PASSED ? 0 : 1;
    }
    constructor(out, colorsEnabled, verbose = false){
        _define_property(this, "out", void 0);
        _define_property(this, "verbose", void 0);
        _define_property(this, "colors", void 0);
        _define_property(this, "plan", void 0);
        _define_property(this, "failures", void 0);
        _define_property(this, "startedAt", void 0);
        this.out = out;
        this.verbose = verbose;
        this.plan = new Map();
        this.failures = [];
        this.startedAt = Date.now();
        this.colors = makeColors(colorsEnabled);
    }
}
function exitCodeOf(result) {
    if (!result) return 2;
    if (result.status === TEST_RUN_STATUS.PASSED) return 0;
    if (result.status === TEST_RUN_STATUS.FAILED) return 1;
    return 2;
}

},
function (module, exports) {
/**
 * The arguments of `node localClient.js` : which of its jobs a process is for. Everything it does not know prints the
 * help text and ends : a word which is not understood never starts a second local client for the folder.
 */ /** The version of API Maker this local client came with : the server writes it here when it writes the file. */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get CLIENT_VERSION () {
        return CLIENT_VERSION;
    },
    get cliUsage () {
        return cliUsage;
    },
    get parseCommand () {
        return parseCommand;
    }
});
const CLIENT_VERSION = '__AM_VERSION__';
function parseCommand(argv) {
    const [first, ...rest] = argv || [];
    const command = (job, more = {})=>({
            job,
            args: [],
            force: false,
            errors: [],
            ...more
        });
    if (first === 'test' || first === 'security') return command(first, {
        args: rest
    });
    let force = false;
    const errors = [];
    for (const arg of argv || []){
        switch(arg){
            case '--help':
            case '-h':
            case 'help':
                return command('help');
            case '--version':
            case '-v':
            case 'version':
                return command('version');
            case '--force':
                force = true;
                break;
            case 'start':
                break;
            default:
                errors.push(arg.startsWith('-') ? `Unknown option '${arg}'.` : `Unknown command '${arg}'.`);
        }
    }
    return errors.length ? command('unknown', {
        errors
    }) : command('start', {
        force
    });
}
function cliUsage() {
    return [
        'Usage : node localClient.js [command] [options]',
        '',
        'Keeps this folder in sync with your account on the server, and runs its tests and its security scan there.',
        '',
        '  (no command)     npm run start : syncs this folder, until you stop it',
        '  test             npm run test : runs the test cases of the account ("npm run test -- --help")',
        '  security         npm run security : scans the account and lists what is open ("npm run security -- --help")',
        '',
        '  --force          starts also when another local client runs in this folder',
        '  --version        the version of this local client',
        '  --help           this text',
        '',
        'Settings : local-client.config.js, or the variables AM_WEB_SOCKET_URL, AM_SYNC_TOKEN and AM_ADMIN_USER_PATH (a CI job).'
    ].join('\n');
}

},
function (module, exports) {
/**
 * `npm run security` of the local client (see "startSecurityMode" in local-client.ts) : the arguments, what is printed of
 * a scan, and the exit code. Everything here is pure, the local client does the socket work around it.
 */ "use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get SEVERITIES () {
        return SEVERITIES;
    },
    get exitCodeOfScan () {
        return exitCodeOfScan;
    },
    get parseSecurityArgs () {
        return parseSecurityArgs;
    },
    get scanLine () {
        return scanLine;
    },
    get scanLines () {
        return scanLines;
    },
    get securityUsage () {
        return securityUsage;
    }
});
const _testrun = __lcRequire(5);
const SEVERITIES = [
    'CRITICAL',
    'HIGH',
    'MEDIUM',
    'LOW',
    'INFO'
];
function parseSecurityArgs(argv) {
    const args = {
        sync: true,
        push: false,
        failOn: 'HIGH',
        help: false,
        errors: []
    };
    const list = [
        ...argv || []
    ];
    while(list.length){
        const arg = list.shift();
        const eq = arg.indexOf('=');
        const name = arg.startsWith('--') && eq > 0 ? arg.slice(0, eq) : arg;
        const inline = arg.startsWith('--') && eq > 0 ? arg.slice(eq + 1) : undefined;
        const value = ()=>{
            const given = inline !== undefined ? inline : list.shift();
            if (given === undefined) args.errors.push(`${name} needs a value.`);
            return given;
        };
        switch(name){
            case '--no-sync':
                args.sync = false;
                break;
            case '--push':
                args.push = true;
                args.sync = true;
                break;
            case '--fail-on':
                {
                    const given = value();
                    if (given === undefined) break;
                    const severity = given.toUpperCase();
                    if (severity === 'NONE' || SEVERITIES.includes(severity)) args.failOn = severity;
                    else args.errors.push(`--fail-on is one of ${[
                        ...SEVERITIES,
                        'NONE'
                    ].join(', ').toLowerCase()}, not '${given}'.`);
                    break;
                }
            case '--json':
                {
                    const given = value();
                    if (given !== undefined) args.json = given;
                    break;
                }
            case '--help':
            case '-h':
                args.help = true;
                break;
            default:
                args.errors.push(`Unknown option '${arg}'.`);
        }
    }
    return args;
}
function securityUsage() {
    return [
        'Usage : npm run security -- [options]',
        '',
        'Scans this account on the server and lists the open findings here. The changes of this folder are sent to the server',
        'first (unless "npm run start" runs here : it keeps the folder in sync).',
        '',
        '  --fail-on <severity>   exit code 1 when a finding this bad is open : critical, high (the default), medium, low, info, none',
        '  --json <file>          write what the scan found to <file>',
        '  --no-sync              scan what the server has, without sending the changes of this folder first',
        '  --push                 this folder wins where it differs from the server, also in its first sync (a CI job)',
        '  --help                 this text',
        '',
        'Exit code : 0 nothing this bad is open, 1 something is, 2 the scan did not complete.',
        'Each finding has a file with its proof and its fixes in src/api_security_report/findings/.'
    ].join('\n');
}
function exitCodeOfScan(scanned, failOn) {
    if (!scanned || scanned.outcome === 'FAILED' || scanned.outcome === 'BUSY' || !Array.isArray(scanned.findings)) return 2;
    if (failOn === 'NONE') return 0;
    const limit = SEVERITIES.indexOf(failOn);
    // A severity nobody knows is taken for a bad one.
    const counts = scanned.counts || {};
    const isOpen = Object.keys(counts).some((severity)=>counts[severity] > 0 && SEVERITIES.indexOf(severity) <= limit);
    return isOpen || scanned.findings.some((finding)=>SEVERITIES.indexOf(finding.severity) <= limit) ? 1 : 0;
}
function scanLine(scanned) {
    if (scanned.outcome === 'FAILED') return `the scan failed : ${scanned.message}`;
    const score = scanned.score === undefined ? '' : ` (score ${scanned.score}${scanned.grade ? `, ${scanned.grade}` : ''})`;
    return `scanned, ${scanned.open ?? 0} open${score}${scanned.outcome === 'UNCHANGED' ? ', nothing new' : ''}`;
}
function scanLines(scanned, colorsEnabled, reportFolder) {
    const c = (0, _testrun.makeColors)(colorsEnabled);
    const tone = (severity)=>severity === 'CRITICAL' || severity === 'HIGH' ? c.red : severity === 'MEDIUM' ? c.yellow : c.dim;
    const lines = [];
    if (scanned.outcome === 'FAILED' || scanned.outcome === 'BUSY') return [
        c.red(`✖ ${scanned.message}`)
    ];
    const findings = scanned.findings || [];
    const keys = new Set(findings.map((finding)=>finding.key));
    const below = new Map();
    for (const finding of findings){
        if (!finding.cause || !keys.has(finding.cause)) continue;
        if (!below.has(finding.cause)) below.set(finding.cause, []);
        below.get(finding.cause).push(finding);
    }
    for (const finding of findings){
        if (finding.cause && keys.has(finding.cause)) continue;
        const others = below.get(finding.key) || [];
        lines.push(`${tone(finding.severity)(finding.severity.padEnd(8))} ${finding.title}${others.length ? c.dim(`  (closes ${others.length} more)`) : ''}`);
        if (finding.file) lines.push(`         ${c.dim(`${reportFolder}/${finding.file}`)}`);
    }
    if (!findings.length) lines.push(c.green('✔ No open finding.'));
    lines.push('');
    const counts = SEVERITIES.filter((severity)=>scanned.counts?.[severity] > 0).map((severity)=>`${scanned.counts[severity]} ${severity.toLowerCase()}`).join(', ');
    const took = scanned.durationMs === undefined || scanned.durationMs === null ? '' : c.dim(` · scanned in ${(0, _testrun.formatDuration)(scanned.durationMs)}`);
    lines.push(`${c.bold(`Score ${scanned.score ?? 0} / 100${scanned.grade ? `, grade ${scanned.grade}` : ''}`)} : ${scanned.open ?? findings.length} open${counts ? ` (${counts})` : ''}, ${scanned.skipped ?? 0} skipped${took}`);
    return lines;
}

},
function (module, exports) {
"use strict";
function _export(target, all) {
    for(var name in all)Object.defineProperty(target, name, {
        enumerable: true,
        get: Object.getOwnPropertyDescriptor(all, name).get
    });
}
_export(exports, {
    get CLIENT_PROOF () {
        return CLIENT_PROOF;
    },
    get HANDSHAKE_PATH () {
        return HANDSHAKE_PATH;
    },
    get SERVER_PROOF () {
        return SERVER_PROOF;
    },
    get SESSION_OVER () {
        return SESSION_OVER;
    },
    get WsSealing () {
        return WsSealing;
    },
    get exportedOf () {
        return exportedOf;
    },
    get handshakeUrlOf () {
        return handshakeUrlOf;
    },
    get isSameProof () {
        return isSameProof;
    },
    get newKeyPair () {
        return newKeyPair;
    },
    get open () {
        return open;
    },
    get proofOf () {
        return proofOf;
    },
    get seal () {
        return seal;
    },
    get secureAddressOf () {
        return secureAddressOf;
    },
    get startSession () {
        return startSession;
    }
});
const _crypto = require("crypto");
function _define_property(obj, key, value) {
    if (key in obj) {
        Object.defineProperty(obj, key, {
            value: value,
            enumerable: true,
            configurable: true,
            writable: true
        });
    } else obj[key] = value;
    return obj;
}
const HANDSHAKE_PATH = '/api/secure/handshake';
const SESSION_OVER = 4001;
const VERSION = 1;
const NONCE_LEN = 12;
const TAG_LEN = 16;
const PUBLIC_KEY_LEN = 65;
const SESSION_INFO = Buffer.from('am-sc1 session key');
const AAD_WS_QUERY = Buffer.from('am-sc1 ws query');
/** What the proofs of the sync token are bound to : the value of the session for this label. */ const EXPORT_LABEL = Buffer.from('am-lc1 exporter');
const CLIENT_PROOF = 'am-lc1 client ';
const SERVER_PROOF = 'am-lc1 server ';
function newKeyPair() {
    const ecdh = _crypto.createECDH('prime256v1');
    const publicKey = ecdh.generateKeys(); // uncompressed : 0x04, x, y.
    return {
        publicKey,
        agree (serverPublicKey) {
            if (serverPublicKey.length !== PUBLIC_KEY_LEN || serverPublicKey[0] !== 0x04) throw new Error('the public key of the server is not an uncompressed point of P-256');
            const shared = ecdh.computeSecret(serverPublicKey);
            // HKDF-SHA256, the salt being both public keys (the one of the client first).
            return Buffer.from(_crypto.hkdfSync('sha256', shared, Buffer.concat([
                publicKey,
                serverPublicKey
            ]), SESSION_INFO, 32));
        }
    };
}
function seal(key, aad, plain) {
    const nonce = _crypto.randomBytes(NONCE_LEN);
    const cipher = _crypto.createCipheriv('aes-256-gcm', key, nonce, {
        authTagLength: TAG_LEN
    });
    cipher.setAAD(aad);
    return Buffer.concat([
        nonce,
        cipher.update(plain),
        cipher.final(),
        cipher.getAuthTag()
    ]);
}
function open(key, aad, sealed) {
    const bytes = Buffer.from(sealed);
    if (bytes.length < NONCE_LEN + TAG_LEN) throw new Error('the message is too short');
    const decipher = _crypto.createDecipheriv('aes-256-gcm', key, bytes.subarray(0, NONCE_LEN), {
        authTagLength: TAG_LEN
    });
    decipher.setAAD(aad);
    decipher.setAuthTag(bytes.subarray(bytes.length - TAG_LEN));
    return Buffer.concat([
        decipher.update(bytes.subarray(NONCE_LEN, bytes.length - TAG_LEN)),
        decipher.final()
    ]);
}
function exportedOf(key) {
    return _crypto.createHmac('sha256', key).update(EXPORT_LABEL).digest();
}
function proofOf(syncToken, label, exported) {
    return _crypto.createHmac('sha256', syncToken).update(Buffer.concat([
        Buffer.from(label),
        exported
    ])).digest('base64url');
}
function isSameProof(given, expected) {
    if (typeof given !== 'string' || !expected) return false;
    const a = Buffer.from(given);
    const b = Buffer.from(expected);
    return a.length === b.length && _crypto.timingSafeEqual(a, b);
}
function handshakeUrlOf(webSocketURL) {
    const url = new URL(webSocketURL);
    if (url.protocol === 'wss:') url.protocol = 'https:';
    else if (url.protocol === 'ws:') url.protocol = 'http:';
    url.search = '';
    url.hash = '';
    return url.toString().replace(/\/+$/, '') + HANDSHAKE_PATH;
}
async function startSession(webSocketURL, fetchImpl = fetch) {
    const pair = newKeyPair();
    const address = handshakeUrlOf(webSocketURL);
    let response;
    try {
        response = await fetchImpl(address, {
            method: 'POST',
            headers: {
                'content-type': 'application/json'
            },
            body: JSON.stringify({
                v: VERSION,
                key: pair.publicKey.toString('base64url')
            }),
            cache: 'no-store'
        });
    } catch (e) {
        throw new Error(`${address} could not be reached (${e?.cause?.code || e?.message || e})`);
    }
    const answer = await response.json().catch(()=>null);
    const data = answer?.data;
    if (!response.ok || !data?.key || !data?.ticket) {
        const said = answer?.errors?.[0]?.message || `HTTP ${response.status}`;
        throw new Error(`the encrypted channel could not be started at ${address} (${said})`);
    }
    const key = pair.agree(Buffer.from(data.key, 'base64url'));
    return {
        key,
        ticket: data.ticket,
        exported: exportedOf(key)
    };
}
function secureAddressOf(webSocketURL, session, query) {
    const sealed = seal(session.key, AAD_WS_QUERY, Buffer.from(query));
    return `${webSocketURL}${webSocketURL.includes('?') ? '&' : '?'}amsc=${encodeURIComponent(session.ticket)}&q=${sealed.toString('base64url')}`;
}
class WsSealing {
    /** A text for the server, sealed. */ seal(text) {
        return seal(this.key, Buffer.from(`am-sc1 ws c2s ${this.sent++}`), Buffer.from(text));
    }
    /** A message of the server, opened. A text frame is no message of the channel. */ open(message) {
        if (typeof message === 'string') throw new Error('a message in the clear inside the encrypted channel');
        const bytes = ArrayBuffer.isView(message) ? Buffer.from(message.buffer, message.byteOffset, message.byteLength) : Buffer.from(message);
        const plain = open(this.key, Buffer.from(`am-sc1 ws s2c ${this.received}`), bytes);
        this.received++;
        return plain.toString('utf8');
    }
    constructor(key){
        _define_property(this, "key", void 0);
        _define_property(this, "sent", void 0);
        _define_property(this, "received", void 0);
        this.key = key;
        this.sent = 0;
        this.received = 0;
    }
}

},
];
const __lcCache = [];
function __lcRequire(id) {
    if (!__lcCache[id]) {
        // The entry runs as the real module of the file, so "require.main === module" holds in it (see the end of local-client.ts).
        __lcCache[id] = id === 0 ? module : { exports: {} };
        __lcModules[id].call(__lcCache[id].exports, __lcCache[id], __lcCache[id].exports);
    }
    return __lcCache[id].exports;
}
module.exports = __lcRequire(0);
