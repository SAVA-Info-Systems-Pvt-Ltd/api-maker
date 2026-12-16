import { ChangeDetectorRef, Component, HostListener, OnInit } from '@angular/core';
import { AbstractControl, FormBuilder, FormGroup, ValidationErrors, Validators } from '@angular/forms';
import { ConfirmationService } from 'primeng/api';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { environment } from '../../../../../environments/environment';
import { IRootUserSettings, IRootUserSettings_P } from '../../../../interfaces/shared/models/IRootUserSettings';
import { IServerConfigurationFile, IServerConfigurationReport } from '../../../../interfaces/shared/models/IServerConfiguration';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { DataProviderS } from '../../../../services/data-provider.s';
import { RootUserSettingsS } from '../../../../services/models/rootUserSettings.s';
import { ServerConfigurationS } from '../../../../services/models/serverConfiguration.s';
import { IServerSettingChange, ORIGINS, ServerSettings } from '../server-settings';

/** A node of a Redis, as the page edits it. */
interface IRedisNode {
    host: string;
    port: any;
    pass: string;
}

/**
 * The deployment settings of the installation, the root user's alone : the settings of the root user (the database
 * of the logs, the Redis of the cached answers, the secret of the tokens of the API users, the API of API Maker), and
 * the settings of the `am` block every server reads when it starts (its sandboxes, its limits, its secrets...), with
 * what each server runs with. One Save keeps both; a value of the servers applies when they start again.
 */
@Component({
    selector: 'app-dep-set-layout',
    templateUrl: './dep-set-layout.c.html',
    styleUrls: ['./dep-set-layout.c.scss'],
})
export class DepSetLayoutC implements OnInit {
    readonly ORIGINS = ORIGINS;
    readonly BE_HOST_PORT = environment.BE_HOST_PORT;
    readonly docsUrl = `${environment.DOCS_HOST_PORT}/docs/am-resources/api-maker-configurations.html`;
    readonly sampleConnectionString = 'mongodb://username:password@127.0.0.1:27017/databaseName?authSource=admin&replicaSet=rs0&directConnection=true';

    form: FormGroup;
    loading = { form: false, settings: false, saving: false };
    validationResp: IRootUserSettings;

    // Secrets shown in clear.
    showLogDbConnection = false;
    showJwtPassword = false;
    showCommunicationToken = false;
    showRedisPasswords = false;

    /** The Redis of the cached answers (`externalRedisSettingsJsonString`), as the page edits it. */
    redis = { nodes: <IRedisNode[]>[], expire: <number>null, maxChars: <number>null };
    /** What was kept and could not be read as JSON : edited as it is. */
    redisRaw = '';

    /** The settings of the root user as they were read, to tell what changed. */
    private savedForm = '';

    /** The settings of the `am` block every server reads. */
    cfg = new ServerSettings();
    cfgError = '';
    timeZones: { id: string; name: string }[] = [];

    review = { open: false, checking: false, saving: false, problems: <string[]>[], changes: <IServerSettingChange[]>[], rootChanged: false };
    exporter = { open: false, busy: false, password: '', confirm: '', show: false };
    importer = {
        open: false, busy: false, dragging: false, file: <IServerConfigurationFile>null, fileName: '', error: '', password: '', show: false,
        mode: <'merge' | 'replace'>'merge', ignored: <{ path: string; reason: string }[]>[],
    };

    constructor(private fb: FormBuilder,
        public authCS: AuthCS<IUser>,
        private rootUserSettings: RootUserSettingsS,
        private serverConfiguration: ServerConfigurationS,
        private dataProviderS: DataProviderS,
        private generalS: GeneralCS,
        private ns: NotificationCS,
        private confirmationService: ConfirmationService,
        private cd: ChangeDetectorRef,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('Deployment Settings');
        this.timeZones = (this.dataProviderS.getTimeZones() || []).map(zone => ({ id: String(zone.id), name: String(zone.name) }));
        this.createForm();
        this.form.get('operateUsingApi').valueChanges.subscribe((checked: boolean) => {
            const tokenCtrl = this.form.get('rootUserCommunicationToken');
            tokenCtrl.setValidators(checked ? [Validators.required, Validators.minLength(48)] : [Validators.minLength(48)]);
            tokenCtrl.updateValueAndValidity();
        });
        await Promise.all([this.loadData(), this.loadSettings()]);
    }

    /** A page left with changes which are not saved asks first. */
    @HostListener('window:beforeunload', ['$event'])
    beforeUnload(event: BeforeUnloadEvent) {
        if (this.unsavedCount) {
            event.preventDefault();
            event.returnValue = '';
        }
    }

    /** Ctrl+S / Cmd+S saves. */
    @HostListener('document:keydown', ['$event'])
    onKeydown(event: KeyboardEvent) {
        if ((event.ctrlKey || event.metaKey) && event.key?.toLowerCase() === 's') {
            event.preventDefault();
            this.save();
        }
    }

    createForm() {
        this.form = this.fb.group(<IRootUserSettings_P>{
            logDatabaseConnectionString: <any>['', []],
            // Empty : the value of the .env file of each server, else its default (0 0 0 * * *, 100000).
            logRemoveSchedulerInterval: <any>['', [this.cronValidator]],
            maxLogsCount: <any>[null, [Validators.min(1)]],
            universalLoginCaptcha: <any>['', []],
            passJWTOfAPIUsers: <any>['', []],
            jwtTokenExpiresInSeconds: <any>[259200, [Validators.min(60), Validators.max(103680000)]], // 259200 = 3 days
            allowApiUserTokenAcrossAdminUsers: <any>[false, []],
            operateUsingApi: <any>[false, []],
            rootUserCommunicationToken: <any>['', [Validators.minLength(48)]],
        });
    }

    /** Empty, or a cron expression of six fields. */
    private cronValidator = (control: AbstractControl): ValidationErrors | null => {
        const value = (control.value || '').trim();
        const problem = value ? ServerSettings.cronProblem(value) : '';
        return problem ? { cron: problem } : null;
    };

    get cronProblem() {
        const value = (this.form.get('logRemoveSchedulerInterval').value || '').trim();
        return value ? ServerSettings.cronProblem(value) : '';
    }

    // ───────────────────────────── loading ─────────────────────────────

    async loadData() {
        try {
            this.loading.form = true;
            const data: IRootUserSettings = (await this.rootUserSettings.getRootUserSettings().toPromise()).data;
            this.form.reset();
            this.form.patchValue(data || {});
            this.takeRedis(data?.externalRedisSettingsJsonString || '');
            this.savedForm = this.formSnapshot();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load data.');
        } finally {
            this.loading.form = false;
        }
    }

    /** The settings of the servers : the catalog, the values saved, what every server says. */
    async loadSettings(keepDraft = false) {
        this.loading.settings = true;
        this.cfgError = '';
        try {
            this.cfg.apply(await this.serverConfiguration.read(), keepDraft);
        } catch (e) {
            this.cfgError = this.messageOf(e, 'The settings of the servers could not be read.');
        } finally {
            this.loading.settings = false;
        }
    }

    // ───────────────────────────── the Redis of the cached answers ─────────────────────────────

    /** The kept text of the Redis : JSON, or JSON5 of an installation of the Node.js edition. */
    private takeRedis(text: string) {
        this.redis = { nodes: [], expire: null, maxChars: null };
        this.redisRaw = '';
        if (!text?.trim()) return;
        const parsed = this.parseLoose(text);
        if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
            this.redisRaw = text;
            return;
        }
        this.redis = {
            nodes: (Array.isArray(parsed.nodes) ? parsed.nodes : []).map(node => ({ host: node?.host || '', port: node?.port ?? '', pass: node?.pass || '' })),
            expire: parsed.redisValueExpireInSeconds ?? null,
            maxChars: parsed.maxCharsResToCache ?? null,
        };
    }

    /** JSON, or JSON5 as it is written by hand : names without quotes, texts in single quotes, commas at the end. */
    private parseLoose(text: string): any {
        try {
            return JSON.parse(text);
        } catch {
            try {
                const json = text
                    .replace(/'((?:[^'\\]|\\.)*)'/g, (_, inner) => JSON.stringify(inner.replace(/\\'/g, '\'')))
                    .replace(/([{,]\s*)([A-Za-z_$][\w$]*)\s*:/g, '$1"$2":')
                    .replace(/,\s*([}\]])/g, '$1');
                return JSON.parse(json);
            } catch {
                return null;
            }
        }
    }

    /** The text which is kept : empty when no node is named (the Redis of the settings of the servers is used). */
    private redisText(): string {
        if (this.redisRaw) return this.redisRaw;
        if (!this.redis.nodes.length) return '';
        const value: any = { nodes: this.redis.nodes.map(node => ({ host: (node.host || '').trim(), port: Number(node.port), pass: node.pass || '' })) };
        if (this.redis.expire !== null && this.redis.expire !== undefined && <any>this.redis.expire !== '') value.redisValueExpireInSeconds = Number(this.redis.expire);
        if (this.redis.maxChars !== null && this.redis.maxChars !== undefined && <any>this.redis.maxChars !== '') value.maxCharsResToCache = Number(this.redis.maxChars);
        return JSON.stringify(value);
    }

    get redisProblem(): string {
        if (this.redisRaw) return this.parseLoose(this.redisRaw) ? '' : 'Not JSON : fix it, or empty it and name the nodes again.';
        const nodes = ServerSettings.nodesProblem(this.redis.nodes);
        if (nodes) return nodes;
        for (const [value, name] of [[this.redis.expire, 'The lifetime'], [this.redis.maxChars, 'The longest answer']] as [any, string][]) {
            if (value !== null && value !== undefined && value !== '' && (!Number.isInteger(Number(value)) || Number(value) < 1)) return `${name} is a whole number from 1.`;
        }
        return '';
    }

    addRedisNode() {
        this.redis.nodes = [...this.redis.nodes, { host: '127.0.0.1', port: 6390, pass: '' }];
    }

    removeRedisNode(index: number) {
        this.redis.nodes = this.redis.nodes.filter((_, at) => at !== index);
    }

    // ───────────────────────────── what changed ─────────────────────────────

    private formSnapshot() {
        const value = { ...this.form.getRawValue(), externalRedisSettingsJsonString: this.redisText() };
        return ServerSettings.canonical(value);
    }

    get rootChanged() {
        return !!this.form && this.formSnapshot() !== this.savedForm;
    }

    get unsavedCount() {
        return this.cfg.unsavedCount + (this.rootChanged ? 1 : 0);
    }

    discardAll() {
        this.cfg.discardAll();
        this.loadData();
    }

    // ───────────────────────────── saving ─────────────────────────────

    /** Checks what the page holds, then saves it : a change of the settings of the servers is reviewed first, with
     * what it does on each server. */
    async save() {
        if (this.loading.saving || this.review.open) return;
        const problem = this.problemOfPage();
        if (problem) {
            this.ns.showError(problem);
            return;
        }
        if (!this.unsavedCount) {
            this.ns.showInfo('Nothing changed.');
            return;
        }
        if (!this.cfg.unsavedCount) {
            await this.saveAll();
            return;
        }
        this.review = { open: true, checking: true, saving: false, problems: [], changes: this.cfg.changes(), rootChanged: this.rootChanged };
        try {
            const checked = await this.serverConfiguration.check(this.cfg.valuesOfDraft());
            this.review.problems = checked.problems || [];
            ServerSettings.impactOn(this.review.changes, checked.servers || []);
        } catch (e) {
            this.review.problems = [this.messageOf(e, 'The change could not be checked on the servers.')];
        } finally {
            this.review.checking = false;
        }
    }

    /** What is wrong with the page before anything is sent. The other deployment settings are checked when they
     * changed : a change of the settings of the servers alone is not held up by them. */
    private problemOfPage(): string {
        if (this.rootChanged) {
            const cron = this.form.get('logRemoveSchedulerInterval');
            if (cron.invalid) {
                cron.markAsTouched();
                return `Log remove CRON : ${this.cronProblem}`;
            }
            if (this.form.get('operateUsingApi').value && this.form.get('rootUserCommunicationToken').invalid) {
                return 'Communication Token is required and must be at least 48 characters.';
            }
            if (this.form.get('jwtTokenExpiresInSeconds').invalid) return 'The lifetime of the tokens is from 60 to 103680000 seconds.';
            if (this.redisProblem) return `Redis of the cached answers : ${this.redisProblem}`;
        }
        if (this.cfg.hasProblems) return 'Some values are not right yet : they are marked in red.';
        return '';
    }

    closeReview() {
        if (!this.review.saving) this.review.open = false;
    }

    /** Saves the settings of the root user, then the settings of the servers. */
    async saveAll() {
        this.loading.saving = true;
        this.review.saving = true;
        try {
            if (this.rootChanged) {
                const formData: IRootUserSettings = { ...this.form.getRawValue(), externalRedisSettingsJsonString: this.redisText() };
                this.validationResp = (await this.rootUserSettings.verifyRootUserSettings<IRootUserSettings>(formData)).data;
                const said = this.validationResp?.logDatabaseConnectionMessage || this.validationResp?.externalRedisSettingsJsonMessage
                    || this.validationResp?.logRemoveSchedulerIntervalMessage;
                if (said) {
                    this.ns.showError(said);
                    this.review.open = false;
                    return;
                }
                await this.rootUserSettings.saveRootUserSettings<any>(formData);
                this.savedForm = this.formSnapshot();
            }
            if (this.cfg.unsavedCount) {
                this.cfg.apply(await this.serverConfiguration.save(this.cfg.valuesOfDraft()));
            }
            this.review.open = false;
            this.ns.showSuccess(this.cfg.pendingSettingsCount
                ? 'Saved. The servers take the new values of their settings when they start again.'
                : 'Settings verified and saved successfully.');
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'Unable to save.');
        } finally {
            this.loading.saving = false;
            this.review.saving = false;
            this.cd.detectChanges();
        }
    }

    // ───────────────────────────── restart ─────────────────────────────

    restart(server?: IServerConfigurationReport) {
        const name = server ? (server.serverName || server.serverId) : '';
        const many = this.cfg.servers.length > 1;
        this.confirmationService.confirm({
            header: server ? `Restart ${name}?` : (many ? 'Restart every server?' : 'Restart the server?'),
            icon: 'fas fa-redo',
            message: server
                ? `${name} stops and starts again in a few seconds, with the settings as they are saved. Requests it is answering are finished first.`
                : `${many ? 'Every server stops' : 'The server stops'} and starts again in a few seconds, with the settings as they are saved. Requests are finished first. The admin panel is back once a server answers again.`,
            acceptLabel: 'Restart',
            rejectLabel: 'Cancel',
            accept: async () => {
                try {
                    await this.serverConfiguration.restart(server?.serverId);
                    this.ns.showInfo(server ? `${name} restarts now.` : 'The servers restart now.');
                    setTimeout(() => this.loadSettings(true), 8000);
                } catch (e) {
                    this.ns.showErrorFromResponse(e?.error || e, 'The restart could not be asked.');
                }
            },
        });
    }

    // ───────────────────────────── the secrets of the root user ─────────────────────────────

    /** 32 characters, in six groups. */
    generateRandomValue(formFieldName: string) {
        const parts = Array.from({ length: 6 }, () => this.generalS.getRandomStringWithCapitals(5));
        this.form.get(formFieldName).setValue(parts.join('_'));
        this.showJwtPassword = true;
    }

    /** 48 characters and more, for the communication token. */
    generateRootUserCommunicationToken() {
        const parts = Array.from({ length: 10 }, () => this.generalS.getRandomStringWithCapitals(5));
        this.form.get('rootUserCommunicationToken').setValue(parts.join('_'));
        this.showCommunicationToken = true;
    }

    async copyToClipboard(text: string) {
        try {
            await navigator.clipboard.writeText(text);
            this.ns.showSuccess('Copied to clipboard.');
        } catch {
            this.ns.showError('The clipboard could not be written.');
        }
    }

    // ───────────────────────────── export ─────────────────────────────

    openExport() {
        this.exporter = { open: true, busy: false, password: '', confirm: '', show: false };
    }

    get passwordStrength(): { score: number; label: string } {
        const password = this.exporter.password || '';
        let score = 0;
        if (password.length >= 8) score++;
        if (password.length >= 14) score++;
        if (/[a-z]/.test(password) && /[A-Z]/.test(password)) score++;
        if (/\d/.test(password)) score++;
        if (/[^A-Za-z0-9]/.test(password)) score++;
        const labels = ['Too short', 'Weak', 'Fair', 'Good', 'Strong', 'Very strong'];
        const shown = password.length < 8 ? 0 : score;
        return { score: shown, label: labels[shown] };
    }

    get exportProblem() {
        if (!this.cfg.secretsSaved.length) return '';
        if ((this.exporter.password || '').length < 8) return 'At least 8 characters.';
        if (this.exporter.password !== this.exporter.confirm) return 'The two passwords differ.';
        return '';
    }

    async doExport() {
        if (this.exportProblem || this.exporter.busy) return;
        this.exporter.busy = true;
        try {
            const secrets = this.cfg.secretsSaved.length;
            const file = await this.serverConfiguration.export(secrets ? this.exporter.password : '');
            const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, '-');
            const blob = new Blob([JSON.stringify(file, null, 4) + '\n'], { type: 'application/json' });
            const link = document.createElement('a');
            link.href = URL.createObjectURL(blob);
            link.download = `api-maker-server-configuration-${stamp}.json`;
            document.body.appendChild(link);
            link.click();
            link.remove();
            setTimeout(() => URL.revokeObjectURL(link.href), 1000);
            this.exporter.open = false;
            this.ns.showSuccess(secrets ? 'Exported : keep the password, it opens the secrets of the file.' : 'Exported.');
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'The settings could not be exported.');
        } finally {
            this.exporter.busy = false;
        }
    }

    // ───────────────────────────── import ─────────────────────────────

    openImport() {
        this.importer = { open: true, busy: false, dragging: false, file: null, fileName: '', error: '', password: '', show: false, mode: 'merge', ignored: [] };
    }

    onDrop(event: DragEvent) {
        event.preventDefault();
        this.importer.dragging = false;
        const file = event.dataTransfer?.files?.[0];
        if (file) this.readFile(file);
    }

    onFilePicked(input: HTMLInputElement) {
        const file = input.files?.[0];
        if (file) this.readFile(file);
        input.value = '';
    }

    private readFile(file: File) {
        this.importer.error = '';
        this.importer.file = null;
        this.importer.ignored = [];
        this.importer.fileName = file.name;
        if (file.size > 2 * 1024 * 1024) {
            this.importer.error = 'This file is too large to be exported settings.';
            return;
        }
        const reader = new FileReader();
        reader.onload = () => {
            try {
                const parsed = JSON.parse(String(reader.result || ''));
                if (parsed?.format !== 'api-maker-server-configuration') this.importer.error = 'This file is no exported settings.';
                else this.importer.file = parsed;
            } catch {
                this.importer.error = 'This file is no JSON.';
            }
            this.cd.detectChanges();
        };
        reader.readAsText(file);
    }

    get importSettingsCount() {
        return Object.keys(this.importer.file?.settings || {}).length;
    }

    get importSecrets() {
        return this.importer.file?.secrets?.paths || [];
    }

    async doImport() {
        const file = this.importer.file;
        if (!file || this.importer.busy) return;
        if (this.importSecrets.length && !this.importer.password) {
            this.importer.error = 'The file has secrets : the password it was exported with opens them.';
            return;
        }
        this.importer.busy = true;
        this.importer.error = '';
        try {
            const read = await this.serverConfiguration.import(file, this.importer.password);
            const draft = this.importer.mode === 'replace' ? {} : { ...this.cfg.draft };
            for (const value of read.values || []) draft[value.path] = value.value;
            this.cfg.draft = draft;
            this.cfg.texts = {};
            this.importer.ignored = read.ignored || [];
            const count = this.cfg.unsavedCount;
            const values = (read.values || []).length;
            this.ns.showSuccess(count
                ? `${values} value${values === 1 ? '' : 's'} read : ${count} change${count === 1 ? '' : 's'} to review, then Save.`
                : 'The file holds the values which are saved already.');
            if (!this.importer.ignored.length) this.importer.open = false;
        } catch (e) {
            this.importer.error = this.messageOf(e, 'The file could not be read.');
        } finally {
            this.importer.busy = false;
        }
    }

    // ───────────────────────────── words ─────────────────────────────

    relative(time: any) {
        if (!time) return '';
        const millis = typeof time === 'number' ? time : new Date(time?.$date || time).getTime();
        if (!Number.isFinite(millis)) return '';
        const seconds = Math.round((Date.now() - millis) / 1000);
        if (seconds < 60) return 'just now';
        const minutes = Math.round(seconds / 60);
        if (minutes < 60) return `${minutes} min ago`;
        const hours = Math.round(minutes / 60);
        if (hours < 48) return `${hours} h ago`;
        return `${Math.round(hours / 24)} days ago`;
    }

    dateOf(time: any) {
        if (!time) return '';
        const date = new Date(typeof time === 'number' ? time : time?.$date || time);
        return Number.isFinite(date.getTime()) ? date.toLocaleString() : '';
    }

    private messageOf(e: any, fallback: string) {
        const errors = e?.error?.errors || e?.errors;
        if (Array.isArray(errors) && errors.length) return errors.map(error => error?.message || error).join(' ');
        return e?.error?.message || e?.message || fallback;
    }
}
