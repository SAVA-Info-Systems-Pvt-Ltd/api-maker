import { Component, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { MonacoEditorProxy } from 'common/app/interfaces/shared/MonacoEditorProxy';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { EMonacoLanguage } from 'src/app/enums/shared/EMonacoLanguage';
import {
    IDbCatalog, IDbConnection, IDbDetails, IDbEngine, IDbInstalled, IDbJob, IDbList,
} from 'src/app/interfaces/shared/models/IDbInstaller';
import { DbInstallerS, engineLogo, engineName, isJobRunning, isRunning, stateTone } from 'src/app/services/models/db-installer.s';
import { DbInstallDialogC } from 'src/app/shared/c/db-install-dialog/db-install-dialog.c';
import { editor } from 'src/types/monaco/monaco';

/** How often the logs are read again while they are followed. */
const FOLLOW_LOGS_MS = 5000;

/** The time Docker writes before each line of the logs : 2026-12-06T04:39:50.811878926Z and a space. */
const LOG_TIME = /^\d{4}-\d\d-\d\dT[\d:.]+Z ?/gm;

/** A piece of a connection string : the password is marked, to hide it or to show it in its own colour. */
interface IConnPart {
    text: string;
    secret: boolean;
}

/** A connection string of the Connect dialog, cut around its password once, when the dialog opens. */
interface IConnRow {
    connection: IDbConnection;
    parts: IConnPart[];
    icon: string;
}

/** The groups of the Connect dialog : what API Maker uses, what apps use, what a terminal runs. */
interface IConnGroup {
    key: 'apimaker' | 'apps' | 'terminal';
    title: string;
    icon: string;
    note: string;
    rows: IConnRow[];
}

/** How often the page reads the databases again while an install runs, or an action goes on. */
const BUSY_REFRESH_MS = 3000;

/**
 * Database Installer : MongoDB, PostgreSQL, MySQL and MariaDB installed in Docker on a server of the installation, in one
 * click, with their instance of API Maker ; then started, stopped, restarted, read and removed from here. The databases
 * Launchpad runs on the servers are listed too (the root user) : they are managed from Launchpad.
 */
@Component({
    selector: 'app-database-installer',
    templateUrl: './database-installer.c.html',
    styleUrls: ['./database-installer.c.scss'],
})
export class DatabaseInstallerC implements OnInit, OnDestroy {
    @ViewChild('installDialog') installDialog: DbInstallDialogC;

    loading = false;
    loadError = '';
    catalog: IDbCatalog;
    list: IDbList;
    /** What each database does now : start, stop, restart, remove. */
    busy: { [container: string]: string } = {};

    // The dialogs of a database.
    details: IDbDetails;
    detailsOf: IDbInstalled;
    detailsLoading = false;
    showPassword = false;
    copied = '';
    /** The connection strings of the open Connect dialog, in groups. Made once : a getter would make new rows each check. */
    connGroups: IConnGroup[] = [];
    logsOf: IDbInstalled;
    logs = '';
    logsLoading = false;
    logLines = 400;
    readonly logLineOptions = [100, 400, 1000, 5000].map(lines => ({ label: `Last ${lines} lines`, value: lines }));
    /** The logs are read again every few seconds, and the editor stays at their end. */
    followLogs = false;
    logTimes = true;
    logWrap = false;
    logsReadAt = 0;
    logsEditor: MonacoEditorProxy;
    logOptions: editor.IStandaloneEditorConstructionOptions = this.makeLogOptions();
    private followTimer: any;
    removing: IDbInstalled;
    removeData = false;
    removeInstance = true;

    readonly docsUrl = 'https://docs.apimaker.dev/v4/docs/features/database-installer.html';
    private timer: any;
    private destroyed = false;

    constructor(
        private dbS: DbInstallerS,
        private ns: NotificationCS,
        private generalS: GeneralCS,
        private router: Router,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('Database Installer');
        await this.load();
    }

    ngOnDestroy() {
        this.destroyed = true;
        clearTimeout(this.timer);
        clearTimeout(this.followTimer);
    }

    // <editor-fold desc="Reading">

    async load(quiet = false) {
        if (!quiet) this.loading = true;
        try {
            const [catalog, list] = await Promise.all([
                this.catalog ? Promise.resolve(null) : this.dbS.catalog(),
                this.dbS.list(),
            ]);
            if (catalog) this.catalog = catalog.data;
            this.list = list.data;
            this.loadError = '';
        } catch (e) {
            if (!quiet) this.loadError = this.messageOf(e, 'The databases could not be read.');
        }
        this.loading = false;
        this.scheduleRefresh();
    }

    /** Reads the page again on its own while something goes on : an install, an action which was not done at once. */
    private scheduleRefresh() {
        clearTimeout(this.timer);
        if (this.destroyed) return;
        const going = this.runningJobs.length || Object.keys(this.busy).length;
        if (going) this.timer = setTimeout(() => this.load(true), BUSY_REFRESH_MS);
    }

    async refreshCatalog() {
        this.catalog = undefined;
        await this.load();
    }

    get engines(): IDbEngine[] {
        return this.catalog?.engines || [];
    }

    get databases(): IDbInstalled[] {
        return this.list?.databases || [];
    }

    get launchpad(): IDbInstalled[] {
        return this.list?.launchpad || [];
    }

    /** The installs which run, and the ones which failed and left no database behind to read. */
    get runningJobs(): IDbJob[] {
        return (this.list?.jobs || []).filter(isJobRunning);
    }

    get failedJobs(): IDbJob[] {
        return (this.list?.jobs || []).filter(job => job.state === 'failed').slice(0, 3);
    }

    get silentServers() {
        return (this.list?.servers || []).filter(server => !server.answered || server.error);
    }

    get dockerMissing() {
        return (this.catalog?.servers || []).filter(server => server.answered && !server.docker);
    }

    get runningCount(): number {
        return this.databases.filter(isRunning).length;
    }

    logo(engine: string) {
        return engineLogo(engine);
    }

    nameOf(engine: string) {
        return engineName(this.engines, engine);
    }

    tone(state: string) {
        return stateTone(state);
    }

    recommended(engine: IDbEngine) {
        return engine.versions.find(version => version.recommended)?.label || engine.versions[0]?.label;
    }

    /** The recommended version without the engine's name : "MongoDB 8.0" reads "8.0" under the name MongoDB. */
    versionOf(engine: IDbEngine): string {
        const label = this.recommended(engine) || '';
        return label.startsWith(engine.name) ? label.slice(engine.name.length).trim() : label;
    }

    /** How many databases of this engine are installed, on every server. */
    countOf(engine: string): number {
        return this.databases.filter(db => db.engine === engine).length;
    }

    /** Nothing installed and nothing installing : the page explains how it works instead of an empty table. */
    get showEmpty(): boolean {
        return !this.loading && !!this.list && !this.databases.length && !this.runningJobs.length;
    }

    relative(ms: number): string {
        if (!ms) return '—';
        const minutes = Math.round((Date.now() - ms) / 60000);
        if (minutes < 1) return 'just now';
        if (minutes < 60) return `${minutes} min ago`;
        const hours = Math.round(minutes / 60);
        if (hours < 48) return `${hours} h ago`;
        return `${Math.round(hours / 24)} days ago`;
    }

    trackDb(index: number, db: IDbInstalled) {
        return db.server + '/' + db.container;
    }

    // </editor-fold>

    // <editor-fold desc="Installing">

    install(engine?: string) {
        this.installDialog.open(engine);
    }

    follow(job: IDbJob) {
        this.installDialog.follow(job);
    }

    onInstalled() {
        this.load(true);
    }

    onDialogClosed() {
        this.load(true);
    }

    // </editor-fold>

    // <editor-fold desc="Actions">

    async act(db: IDbInstalled, action: 'start' | 'stop' | 'restart') {
        if (this.busy[db.container]) return;
        this.busy[db.container] = action;
        try {
            const res = await this.dbS.action(db, action);
            if (res.data.pending) this.ns.showInfo(`${db.name} : the ${action} goes on. The page follows it.`);
            else delete this.busy[db.container];
        } catch (e) {
            delete this.busy[db.container];
            this.ns.showErrorFromResponse(e.error || e, `Unable to ${action} ${db.name}.`);
        }
        await this.load(true);
        if (this.busy[db.container]) setTimeout(() => delete this.busy[db.container], BUSY_REFRESH_MS * 3);
    }

    async attach(db: IDbInstalled) {
        if (this.busy[db.container]) return;
        this.busy[db.container] = 'attach';
        try {
            const res = await this.dbS.attach(db);
            this.ns.showSuccess(`The instance ${res.data.instance.name} is ready.`);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, `Unable to create the instance of ${db.name}.`);
        }
        delete this.busy[db.container];
        await this.load(true);
    }

    openInstances() {
        this.router.navigate(['/api-info/db-cell/layout']);
    }

    // </editor-fold>

    // <editor-fold desc="Details, logs, removal">

    async showDetails(db: IDbInstalled) {
        this.detailsOf = db;
        this.details = undefined;
        this.connGroups = [];
        this.showPassword = false;
        this.detailsLoading = true;
        try {
            this.details = (await this.dbS.details(db)).data;
            this.connGroups = this.groupConnections(this.details);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to read the database.');
            this.detailsOf = undefined;
        }
        this.detailsLoading = false;
    }

    closeDetails() {
        this.detailsOf = undefined;
        this.details = undefined;
        this.connGroups = [];
        this.showPassword = false;
    }

    /** From the Connect dialog to the logs of the same database. */
    openLogsFromDetails() {
        const db = this.detailsOf;
        this.closeDetails();
        if (db) this.showLogs(db);
    }

    private groupConnections(details: IDbDetails): IConnGroup[] {
        const group = (key: IConnGroup['key'], title: string, icon: string, note: string): IConnGroup => ({
            key,
            title,
            icon,
            note,
            rows: [],
        });
        const groups: IConnGroup[] = [
            group('apimaker', 'API Maker', 'fas fa-rocket', 'One string for every database of this server.'),
            group('apps', 'Your apps and tools', 'fas fa-plug', 'With the first database.'),
            group('terminal', 'Terminal', 'fas fa-terminal', 'Run them on the server.'),
        ];
        for (const connection of details.connections || []) {
            const key = connection.kind === 'apimaker' ? 'apimaker' : (connection.kind === 'cli' || connection.kind === 'docker') ? 'terminal' : 'apps';
            groups.find(one => one.key === key).rows.push({
                connection,
                parts: this.cutAroundPassword(connection, details.password),
                icon: this.iconOf(connection.kind),
            });
        }
        return groups.filter(one => one.rows.length);
    }

    private cutAroundPassword(connection: IDbConnection, password: string): IConnPart[] {
        const part = (text: string, secret: boolean): IConnPart => ({
            text,
            secret,
        });
        if (!connection.secret || !password) return [part(connection.value, false)];
        const parts: IConnPart[] = [];
        connection.value.split(password).forEach((text, index) => {
            if (index) parts.push(part(password, true));
            if (text) parts.push(part(text, false));
        });
        return parts;
    }

    private iconOf(kind: string): string {
        switch (kind) {
        case 'apimaker': return 'fas fa-rocket';
        case 'uri': return 'fas fa-link';
        case 'jdbc': return 'fab fa-java';
        case 'cli': return 'fas fa-terminal';
        case 'docker': return 'fab fa-docker';
        default: return 'fas fa-plug';
        }
    }

    async copy(text: string, key: string) {
        if (await this.generalS.copyToClipboard(text)) {
            this.copied = key;
            setTimeout(() => this.copied = this.copied === key ? '' : this.copied, 1500);
        }
    }

    async showLogs(db: IDbInstalled) {
        this.logsOf = db;
        this.logs = '';
        this.logsReadAt = 0;
        this.logsEditor = undefined;
        await this.readLogs();
    }

    closeLogs() {
        clearTimeout(this.followTimer);
        this.followLogs = false;
        this.logsOf = undefined;
        this.logsEditor = undefined;
        this.logs = '';
    }

    /** Reads the logs. `quiet` : a read of the follow mode, without the loading cover and without a toast on each failure. */
    async readLogs(quiet = false) {
        const db = this.logsOf;
        if (!db) return;
        clearTimeout(this.followTimer);
        if (!quiet) this.logsLoading = true;
        try {
            const text = (await this.dbS.logs(db, this.logLines)).data.text || '';
            if (this.logsOf !== db) return;
            this.logs = text.replace(/\s+$/, '');
            this.logsReadAt = Date.now();
            this.paintLogs();
        } catch (e) {
            if (!quiet) {
                this.logs = '';
                this.paintLogs();
                this.ns.showErrorFromResponse(e.error || e, 'Unable to read the logs.');
            }
        } finally {
            if (!quiet) this.logsLoading = false;
            this.scheduleFollow();
        }
    }

    logsEditorReady(proxy: MonacoEditorProxy) {
        this.logsEditor = proxy;
        this.paintLogs();
    }

    /** The logs as they show : with or without the time of each line. */
    get shownLogs(): string {
        return this.logTimes ? this.logs : this.logs.replace(LOG_TIME, '');
    }

    get logLineCount(): number {
        return this.logs ? this.logs.split('\n').length : 0;
    }

    toggleFollow() {
        this.followLogs = !this.followLogs;
        if (this.followLogs) this.readLogs(true);
        else clearTimeout(this.followTimer);
    }

    toggleLogTimes() {
        this.logTimes = !this.logTimes;
        this.paintLogs();
    }

    toggleLogWrap() {
        this.logWrap = !this.logWrap;
        this.logOptions = this.makeLogOptions();
    }

    downloadLogs() {
        if (!this.logsOf) return;
        this.generalS.downloadFile(this.shownLogs, `${this.logsOf.container || this.logsOf.name}.log`);
    }

    /** Puts the logs in the editor, at their end : the last lines are the newest. */
    private paintLogs() {
        if (!this.logsEditor) return;
        const text = this.shownLogs;
        this.logsEditor.setValue(text);
        if (text) this.logsEditor.revealLineInCenter(text.split('\n').length);
    }

    private scheduleFollow() {
        clearTimeout(this.followTimer);
        if (this.followLogs && this.logsOf && !this.destroyed) this.followTimer = setTimeout(() => this.readLogs(true), FOLLOW_LOGS_MS);
    }

    private makeLogOptions(): editor.IStandaloneEditorConstructionOptions {
        return {
            readOnly: true,
            domReadOnly: true,
            language: EMonacoLanguage.plaintext,
            minimap: { enabled: false },
            wordWrap: this.logWrap ? 'on' : 'off',
            scrollBeyondLastLine: false,
            folding: false,
            renderLineHighlight: 'none',
            lineNumbersMinChars: 4,
            stickyScroll: { enabled: false },
            unicodeHighlight: {
                ambiguousCharacters: false,
                invisibleCharacters: false,
            },
        };
    }

    askRemove(db: IDbInstalled) {
        this.removing = db;
        this.removeData = false;
        this.removeInstance = !!db.instance;
    }

    async remove() {
        const db = this.removing;
        if (!db || this.busy[db.container]) return;
        this.busy[db.container] = 'remove';
        this.removing = undefined;
        try {
            const res = await this.dbS.remove(db, this.removeData, this.removeInstance && !!db.instance);
            this.ns.showSuccess(res.data.pending ? `${db.name} is being removed.` : `${db.name} was removed${res.data.instanceRemoved ? ', with its instance' : ''}.`);
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, `Unable to remove ${db.name}.`);
        }
        delete this.busy[db.container];
        await this.load(true);
    }

    // </editor-fold>

    private messageOf(e: any, fallback: string): string {
        return e?.error?.errors?.[0]?.message || e?.errors?.[0]?.message || e?.message || fallback;
    }
}
