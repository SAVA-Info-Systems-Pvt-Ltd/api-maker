import { Component, EventEmitter, Input, OnDestroy, Output } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import {
    IDbCatalog, IDbConnection, IDbEngine, IDbInstalled, IDbJob, IDbServer, IDbSuggestion,
} from 'src/app/interfaces/shared/models/IDbInstaller';
import { DbInstallerS, engineLogo } from 'src/app/services/models/db-installer.s';

type TView = 'form' | 'running' | 'done' | 'failed';

/** How often an install which runs is read again. */
const POLL_MS = 1200;

/**
 * "Install a database" : MongoDB, PostgreSQL, MySQL or MariaDB in a Docker container of a server, in one click, and its
 * instance of API Maker with it. Everything is filled in by the server (a free name, a free port, a password) ; the
 * person may change it under "Advanced". Then the install runs and the dialog follows it, step by step.
 *
 * Used by the page Database Installer and by the Add Instance dialog (`attach` : the instance is made at the end).
 * Its own overlay, above the other dialogs : the Add Instance dialog stays open under it.
 */
@Component({
    selector: 'app-db-install-dialog',
    templateUrl: './db-install-dialog.c.html',
    styleUrls: ['./db-install-dialog.c.scss'],
})
export class DbInstallDialogC implements OnDestroy {
    /** Says where it was opened from, in its title : "Create a database and its instance" from the instance form. */
    @Input() fromInstanceForm = false;
    /** An install ended well. */
    @Output() installed = new EventEmitter<IDbJob>();
    /** The dialog closed. */
    @Output() closed = new EventEmitter<boolean>();

    visible = false;
    view: TView = 'form';
    loading = false;
    suggesting = false;
    starting = false;
    loadError = '';
    advanced = false;
    showPassword = false;
    showLog = false;

    catalog: IDbCatalog;
    engine: IDbEngine;
    server: IDbServer;
    form: IDbSuggestion = <IDbSuggestion>{};
    versionOptions: { label: string; value: string }[] = [];
    serverOptions: { label: string; value: string }[] = [];
    serverId = '';
    formError = '';

    job: IDbJob;
    connections: IDbConnection[] = [];
    copied = '';

    private timer: any;
    private openCount = 0;

    constructor(private dbS: DbInstallerS, private ns: NotificationCS, private generalS: GeneralCS) {
    }

    // <editor-fold desc="Opening, closing">

    /** Opens the form, for `engine` when one is given (the type chosen in the instance form). */
    async open(engine?: string) {
        const count = ++this.openCount;
        this.stopPolling();
        this.visible = true;
        this.view = 'form';
        this.loadError = '';
        this.formError = '';
        this.advanced = false;
        this.showPassword = false;
        this.showLog = false;
        this.job = undefined;
        this.connections = [];
        this.loading = true;
        try {
            const res = await this.dbS.catalog();
            if (count !== this.openCount) return;
            this.catalog = res.data;
            this.serverOptions = this.catalog.servers.map(server => ({
                label: server.name + (server.here ? ' (this server)' : '') + (server.docker ? '' : ' : no Docker'),
                value: server.id,
            }));
            const usable = this.catalog.servers.find(server => server.here && server.docker) || this.catalog.servers.find(server => server.docker);
            this.server = usable || this.catalog.servers.find(server => server.here) || this.catalog.servers[0];
            this.serverId = this.server?.id || '';
            const first = this.catalog.engines.find(e => e.id === engine) || this.catalog.engines.find(e => e.id === 'postgresql') || this.catalog.engines[0];
            await this.chooseEngine(first, true);
        } catch (e) {
            if (count !== this.openCount) return;
            this.loadError = this.messageOf(e, 'The Database Installer could not be read.');
        }
        this.loading = false;
    }

    /** Opens on an install which runs or ran : what it does now. */
    async follow(job: IDbJob) {
        this.openCount++;
        this.visible = true;
        this.loadError = '';
        this.job = job;
        this.view = job.state === 'running' ? 'running' : job.state === 'done' ? 'done' : 'failed';
        if (!this.catalog) {
            this.dbS.catalog().then(res => this.catalog = res.data).catch(() => undefined);
        }
        if (job.state === 'running') this.poll();
        if (job.state === 'done') await this.readConnections();
    }

    close() {
        const wasDone = this.view === 'done';
        this.stopPolling();
        this.visible = false;
        this.openCount++;
        this.closed.emit(wasDone);
    }

    /** Escape closes the dialog, except while an install is being sent. */
    onEscape() {
        if (!this.starting) this.close();
    }

    ngOnDestroy() {
        this.stopPolling();
    }

    // </editor-fold>

    // <editor-fold desc="The form">

    get engines(): IDbEngine[] {
        return this.catalog?.engines || [];
    }

    get canAttach(): boolean {
        return !!this.catalog?.canAttach;
    }

    get manyServers(): boolean {
        return (this.catalog?.servers || []).length > 1;
    }

    get title(): string {
        if (this.view === 'running') return 'Installing the database';
        if (this.view === 'done') return 'The database is ready';
        if (this.view === 'failed') return 'The install failed';
        return this.fromInstanceForm ? 'Create a database and its instance' : 'Install a database';
    }

    logo(engine: string): string {
        return engineLogo(engine);
    }

    async chooseEngine(engine: IDbEngine, force = false) {
        if (!engine || (!force && this.engine?.id === engine.id)) return;
        this.engine = engine;
        this.versionOptions = engine.versions.map(version => ({ label: version.label + (version.recommended ? '  (recommended)' : ''), value: version.key }));
        await this.suggest();
    }

    async chooseServer(id: string) {
        this.serverId = id;
        this.server = (this.catalog?.servers || []).find(server => server.id === id);
        await this.suggest();
    }

    /** Asks the server for everything an install of the engine needs. What the person typed is kept, the port is not. */
    async suggest() {
        if (!this.engine || !this.server) return;
        const count = this.openCount;
        this.formError = '';
        this.suggesting = true;
        try {
            const res = await this.dbS.suggest(this.engine.id, this.server.id);
            if (count !== this.openCount) return;
            this.form = { ...res.data, attach: this.canAttach && res.data.attach, defaultData: true, replicaSet: !!res.data.replicaSet };
        } catch (e) {
            if (count !== this.openCount) return;
            this.formError = this.messageOf(e, 'Nothing could be suggested for this server.');
        }
        this.suggesting = false;
    }

    newPassword() {
        const letters = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789';
        const bytes = new Uint8Array(24);
        crypto.getRandomValues(bytes);
        this.form.password = Array.from(bytes, byte => letters[byte % letters.length]).join('');
        this.showPassword = true;
    }

    /** What keeps the form from being sent, in words : nothing when it may go. */
    get problem(): string {
        const f = this.form;
        if (!this.server) return 'Choose a server.';
        if (!this.server.docker) return this.server.error || 'Docker does not answer on this server.';
        if (!f.name || !/^[a-zA-Z][a-zA-Z0-9_]{1,39}$/.test(f.name)) return 'The name : a letter, then letters, digits and _ (2 to 40).';
        if (!f.version) return 'Choose a version.';
        if (!(f.port >= 1024 && f.port <= 65535)) return 'The port : a number from 1024 to 65535.';
        if (!f.database || !/^[a-zA-Z_][a-zA-Z0-9_]{0,29}$/.test(f.database)) return 'The database : letters, digits and _ (up to 30).';
        if (!f.password || !/^[a-zA-Z0-9_]{8,64}$/.test(f.password)) return 'The password : 8 to 64 letters, digits or _.';
        return '';
    }

    async install() {
        if (this.problem || this.starting) return;
        this.starting = true;
        this.formError = '';
        try {
            const res = await this.dbS.install({
                ...this.form, engine: this.engine.id, server: this.server.id,
                replicaSet: this.engine.id === 'mongodb' && !!this.form.replicaSet,
            });
            this.job = res.data.job;
            this.view = 'running';
            this.poll();
        } catch (e) {
            this.formError = this.messageOf(e, 'The install could not start.');
        }
        this.starting = false;
    }

    // </editor-fold>

    // <editor-fold desc="The install">

    private poll() {
        this.stopPolling();
        this.timer = setTimeout(async () => {
            if (!this.visible || !this.job) return;
            try {
                const res = await this.dbS.job(this.job.id);
                this.job = res.data.job;
            } catch (e) {
                // A server which restarts answers again a moment later : the install is read again then.
            }
            if (this.job.state === 'running') {
                this.poll();
            } else if (this.job.state === 'done') {
                this.view = 'done';
                this.installed.emit(this.job);
                await this.readConnections();
            } else {
                this.view = 'failed';
            }
        }, POLL_MS);
    }

    private stopPolling() {
        if (this.timer) clearTimeout(this.timer);
        this.timer = undefined;
    }

    get pulling(): boolean {
        return this.job?.steps?.some(step => step.key === 'pull' && step.state === 'running');
    }

    stepIcon(state: string): string {
        switch (state) {
            case 'done': return 'fas fa-check-circle text-success';
            case 'running': return 'fas fa-dot-circle text-info';
            case 'failed': return 'fas fa-times-circle text-danger';
            case 'skipped': return 'fas fa-minus-circle text-muted';
            default: return 'far fa-circle text-muted';
        }
    }

    /** The database the install made, as the page reads one. */
    private get installedDb(): IDbInstalled {
        return <IDbInstalled>{ server: this.job.server, container: this.job.container };
    }

    private async readConnections() {
        if (!this.job) return;
        try {
            const res = await this.dbS.details(this.installedDb);
            this.connections = (res.data.connections || []).filter(connection => connection.kind === 'apimaker' || connection.kind === 'uri');
        } catch (e) {
            this.connections = [];
        }
    }

    async copy(text: string, key: string) {
        if (await this.generalS.copyToClipboard(text)) {
            this.copied = key;
            setTimeout(() => this.copied = this.copied === key ? '' : this.copied, 1500);
        }
    }

    /** Back to the form, to try again : the name of the failed install is taken by its container. */
    again() {
        this.open(this.job?.engine);
    }

    // </editor-fold>

    private messageOf(e: any, fallback: string): string {
        return e?.error?.errors?.[0]?.message || e?.errors?.[0]?.message || e?.message || fallback;
    }
}
