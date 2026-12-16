import { Component, Input, OnChanges, OnDestroy, OnInit, SimpleChanges } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { cmAction, cmName, cmStrong, cmText, confirmMessage } from 'common/app/utils/confirm-message';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import {
    INativeBoard,
    INativeChosen,
    INativeJob,
    INativeLanguage,
    INativeOverview,
    INativeRelease,
} from '../../../../interfaces/shared/models/ISandbox';
import { SandboxS } from '../../../../services/models/sandbox.s';
import { UserS } from '../../../../services/models/user.s';

/** How often where the servers stand is asked while a version is being installed somewhere. */
const POLL_MS = 2500;

/** Where one server stands with one version. */
export interface INativeServerState {
    serverId: string;
    serverName: string;
    isThisServer: boolean;
    state: 'ready' | 'installing' | 'failed' | 'waiting';
    /** 0 to 100, -1 when not known. */
    percent: number;
    stage: string;
    error: string;
    bytes: number;
    said: string;
}

/** A version the account installed, with where every server stands. */
export interface INativeRow {
    version: string;
    servers: INativeServerState[];
    /** Ready on every server. */
    ready: boolean;
    /** Ready on the server which answered : its runners can run on it there. */
    readyHere: boolean;
    installing: boolean;
    failed: boolean;
    /** The progress over the servers which install it, 0 to 100, -1 when not known. */
    percent: number;
    release?: INativeRelease;
}

/** A version the dropdown of the install offers. */
interface IReleaseChoice {
    label: string;
    value: string;
    release: INativeRelease;
    installed: boolean;
}

/** The program of the server's own PATH, on each server. */
interface ISystemRow {
    serverName: string;
    isThisServer: boolean;
    said: string;
    program: string;
}

/**
 * The versions of a language the account installs for its native code (`runOnNativeProcess`) : on every server, from
 * the official publisher of the language, in `__native_languages_installed`. The native code of the account runs on
 * the version chosen here, or on the program of the server's own PATH. Shown in the first card of the language on the
 * Sandbox Settings page, for the runtime the card shows.
 */
@Component({
    selector: 'app-native-languages-c',
    templateUrl: './native-languages.c.html',
    styleUrls: ['./native-languages.c.scss'],
})
export class NativeLanguagesC implements OnInit, OnChanges, OnDestroy {
    /** The runtime the card shows : `node` or `bun`. */
    @Input() runtime: string;
    /** The admin whose versions these are. */
    @Input() adminUserId: string;

    overview: INativeOverview;
    loading = false;
    loadError = '';
    saving = false;

    /** The releases of each language, newest first, once its publisher answered. */
    releases: { [language: string]: INativeRelease[] } = {};
    releasesLoading = false;
    releasesError = '';
    /** The version picked to install. */
    pick: string = null;

    private pollTimer: any;
    private destroyed = false;
    /** The versions which were being installed at the last look : the ones which are ready since are said so. */
    private wasInstalling = new Set<string>();

    constructor(
        private sandboxS: SandboxS,
        private userS: UserS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
    ) {
    }

    async ngOnInit() {
        await this.load();
    }

    ngOnChanges(changes: SimpleChanges) {
        if (changes.runtime && !changes.runtime.firstChange) {
            this.pick = null;
            this.releasesError = '';
        }
    }

    ngOnDestroy() {
        this.destroyed = true;
        clearTimeout(this.pollTimer);
    }

    // ───────────────────────────────── loading ─────────────────────────────────

    async load() {
        this.loading = !this.overview;
        try {
            this.overview = (await this.sandboxS.nativeLanguages()).data;
            this.loadError = '';
            this.sayWhatIsReady();
        } catch (e) {
            this.loadError = e?.error?.errors?.[0]?.message || e?.message || 'The languages of the native code could not be read.';
        } finally {
            this.loading = false;
        }
        this.poll();
    }

    /** Where the servers stand is asked again while a version of the account is not ready on every one of them. */
    private poll() {
        clearTimeout(this.pollTimer);
        if (this.destroyed || !this.overview) return;
        const pending = Object.keys(this.overview.chosen || {}).some(language => this.rowsOf(language).some(row => !row.ready && !row.failed));
        if (pending) this.pollTimer = setTimeout(() => this.load(), POLL_MS);
    }

    /** A version which was being installed and is ready on every server now : said once. */
    private sayWhatIsReady() {
        const installing = new Set<string>();
        for (const language of Object.keys(this.overview?.chosen || {})) {
            for (const row of this.rowsOf(language)) {
                const key = `${language}@${row.version}`;
                if (!row.ready && !row.failed) installing.add(key);
                else if (row.ready && this.wasInstalling.has(key)) {
                    const name = this.languageOf(language)?.name || language;
                    const using = this.chosenOf(language).use === row.version;
                    this.notificationS.showSuccess(using
                        ? `${name} ${row.version} is installed on every server : your native code runs on it.`
                        : `${name} ${row.version} is installed on every server. Choose it to run your native code on it.`);
                }
            }
        }
        this.wasInstalling = installing;
    }

    async loadReleases(refresh = false) {
        const language = this.runtime;
        if (!language || (!refresh && this.releases[language])) return;
        this.releasesLoading = true;
        this.releasesError = '';
        try {
            const answer = await this.sandboxS.nativeReleases(language, refresh);
            this.releases[language] = answer.data?.releases || [];
            if (!this.pick) this.pick = this.releases[language].find(o => o.recommended && !this.chosen.versions.includes(o.version))?.version || null;
        } catch (e) {
            this.releasesError = e?.error?.errors?.[0]?.message || 'The publisher of the language could not be asked.';
        } finally {
            this.releasesLoading = false;
        }
    }

    // ───────────────────────────────── what is shown ─────────────────────────────────

    languageOf(id: string): INativeLanguage {
        return this.overview?.languages?.find(o => o.id === id);
    }

    get language(): INativeLanguage {
        return this.languageOf(this.runtime);
    }

    chosenOf(id: string): INativeChosen {
        const chosen = this.overview?.chosen?.[id];
        return {
            versions: chosen?.versions || [],
            use: chosen?.use || '',
        };
    }

    get chosen(): INativeChosen {
        return this.chosenOf(this.runtime);
    }

    /** The servers, this one first. */
    get boards(): INativeBoard[] {
        const servers = Object.values(this.overview?.servers || {});
        return servers.sort((a, b) => Number(b.server === this.overview.server) - Number(a.server === this.overview.server) || (a.name || '').localeCompare(b.name || ''));
    }

    /** The versions of a language the account installed, with where every server stands. */
    rowsOf(language: string): INativeRow[] {
        const boards = this.boards;
        return this.chosenOf(language).versions.map(version => {
            const servers: INativeServerState[] = boards.map(board => this.stateOn(board, language, version));
            const installing = servers.filter(o => o.state === 'installing' || o.state === 'waiting');
            const known = installing.filter(o => o.percent >= 0);
            return {
                version,
                servers,
                ready: servers.length > 0 && servers.every(o => o.state === 'ready'),
                readyHere: servers.some(o => o.isThisServer && o.state === 'ready'),
                installing: installing.length > 0,
                failed: servers.some(o => o.state === 'failed'),
                percent: known.length ? Math.round(known.reduce((sum, o) => sum + o.percent, 0) / known.length) : -1,
                release: (this.releases[language] || []).find(o => o.version === version),
            };
        });
    }

    get rows(): INativeRow[] {
        return this.rowsOf(this.runtime);
    }

    private stateOn(board: INativeBoard, language: string, version: string): INativeServerState {
        const base = {
            serverId: board.server,
            serverName: board.name || board.server,
            isThisServer: board.server === this.overview?.server,
            percent: -1,
            stage: '',
            error: '',
            bytes: 0,
            said: '',
        };
        const installed = (board.installed || []).find(o => o.id === language && o.version === version);
        if (installed) return { ...base, state: 'ready', percent: 100, bytes: installed.bytes, said: installed.said };
        const job: INativeJob = (board.jobs || []).find(o => o.id === language && o.version === version);
        if (job?.state === 'failed') return { ...base, state: 'failed', error: job.error };
        if (job?.state === 'installing') {
            const progress = job.progress;
            const percent = progress?.stage === 'download' && progress.total > 0 ? Math.min(99, Math.floor(progress.done * 100 / progress.total)) : (progress?.stage === 'check' ? 99 : -1);
            return { ...base, state: 'installing', percent, stage: progress?.stage || 'download' };
        }
        return { ...base, state: 'waiting' };
    }

    /** The program of the server's own PATH for the language, on each server. */
    get systemRows(): ISystemRow[] {
        return this.boards.map(board => {
            const found = (board.system || []).find(o => o.id === this.runtime);
            return {
                serverName: board.name || board.server,
                isThisServer: board.server === this.overview?.server,
                said: found?.said || '',
                program: found?.program || '',
            };
        });
    }

    /** What the native code of the language runs on, in words. */
    get usingLabel(): string {
        const name = this.language?.name || this.runtime;
        return this.chosen.use ? `${name} ${this.chosen.use}` : `the server's own ${name}`;
    }

    /** The versions the dropdown of the install offers : the ones of the publisher, the installed ones said so. */
    get releaseChoices(): IReleaseChoice[] {
        const list = this.releases[this.runtime] || [];
        const installed = this.chosen.versions;
        if (this.choiceCache.runtime === this.runtime && this.choiceCache.list === list && this.choiceCache.installed === installed.join(',')) return this.choiceCache.choices;
        const choices = list.map(release => ({
            label: release.version,
            value: release.version,
            release,
            installed: installed.includes(release.version),
        }));
        this.choiceCache = {
            runtime: this.runtime,
            list,
            installed: installed.join(','),
            choices,
        };
        return choices;
    }

    private choiceCache: { runtime: string; list: INativeRelease[]; installed: string; choices: IReleaseChoice[] } = {
        runtime: '',
        list: null,
        installed: '',
        choices: [],
    };

    get pickedRelease(): INativeRelease {
        return (this.releases[this.runtime] || []).find(o => o.version === this.pick);
    }

    /** Where the versions are on the server which answered : its last three folders shown, the whole path as a tip. */
    get folderHere(): { name: string; folder: string; short: string } {
        const board = this.overview?.servers?.[this.overview.server];
        if (!board?.folder) return null;
        const parts = board.folder.split(/[\\/]/).filter(o => !!o);
        const short = parts.length > 3 ? `…/${parts.slice(-3).join('/')}` : board.folder;
        return { name: board.name || board.server, folder: board.folder, short };
    }

    get freeOnServers(): string {
        return this.boards.filter(o => o.freeMb > 0).map(o => `${o.name || o.server} : ${this.size(o.freeMb * 1048576)} free`).join(' · ');
    }

    get atMost(): boolean {
        return this.chosen.versions.length >= (this.overview?.mostVersions || 8);
    }

    size(bytes: number): string {
        if (!bytes || bytes < 0) return '';
        if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(1)} GB`;
        if (bytes >= 1048576) return `${Math.round(bytes / 1048576)} MB`;
        return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    }

    stageLabel(state: INativeServerState): string {
        if (state.state === 'ready') return state.bytes ? this.size(state.bytes) : 'Ready';
        if (state.state === 'failed') return 'Failed';
        if (state.state === 'waiting') return 'Waiting';
        const stage = {
            download: 'Downloading',
            unpack: 'Unpacking',
            check: 'Checking',
        }[state.stage] || 'Installing';
        return state.percent >= 0 && state.stage === 'download' ? `${stage} ${state.percent} %` : stage;
    }

    trackByVersion(index: number, row: INativeRow) {
        return row.version;
    }

    trackByServer(index: number, state: INativeServerState) {
        return state.serverId;
    }

    // ───────────────────────────────── changing ─────────────────────────────────

    async install() {
        const version = this.pick;
        if (!version || this.saving) return;
        if (this.chosen.versions.includes(version)) {
            this.notificationS.showInfo(`${this.language?.name} ${version} is installed already.`);
            return;
        }
        const next = {
            versions: [version, ...this.chosen.versions],
            use: this.chosen.use,
        };
        const saved = await this.save(next, `${this.language?.name} ${version} is being installed on every server. Your native code keeps running on ${this.usingLabel} until you choose it.`);
        if (saved) this.pick = null;
    }

    /** The native code of the language runs on a version, or on the server's own program (`''`). */
    async use(version: string) {
        if (this.saving || this.chosen.use === version) return;
        const row = this.rows.find(o => o.version === version);
        if (version && !row?.readyHere) {
            this.notificationS.showInfo(`${this.language?.name} ${version} is not installed on this server yet : it can be chosen once it is.`);
            return;
        }
        const name = this.language?.name || this.runtime;
        await this.save(
            {
                versions: this.chosen.versions,
                use: version,
            },
            version ? `Your native code of ${name} runs on ${name} ${version} now.` : `Your native code of ${name} runs on the server's own ${name} now.`,
        );
    }

    remove(version: string) {
        const name = this.language?.name || this.runtime;
        const using = this.chosen.use === version;
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `${cmAction('Remove')} ${cmName(`${name} ${version}`)} from the versions of your account?`,
                details: [
                    using ? `Your native code of ${cmText(name)} runs on ${cmStrong(`the server's own ${name}`)} from then on.` : '',
                    'It leaves a server once no admin wants it any more : the versions of the other admins stay.',
                ],
            }),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.save(
                    {
                        versions: this.chosen.versions.filter(o => o !== version),
                        use: using ? '' : this.chosen.use,
                    },
                    `${name} ${version} was removed from the versions of your account.`,
                );
            },
        });
    }

    async retry(version: string) {
        try {
            await this.sandboxS.retryNativeLanguage(this.runtime, version);
            this.notificationS.showInfo(`${this.language?.name} ${version} is tried again on every server.`);
            setTimeout(() => this.load(), 800);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The install could not be tried again.');
        }
    }

    /** Saves what the account chose for the language which is shown, with what it chose for the others. */
    private async save(next: INativeChosen, said: string): Promise<boolean> {
        const all: { [language: string]: INativeChosen } = {};
        for (const [language, chosen] of Object.entries(this.overview?.chosen || {})) if (chosen?.versions?.length) all[language] = chosen;
        if (next.versions.length) all[this.runtime] = next;
        else delete all[this.runtime];
        this.saving = true;
        try {
            await this.userS.put<IUser>(this.adminUserId, <any>{ 'settings.nativeLanguages': all }, { select: IModelBaseProps._id }).toPromise();
            this.overview.chosen = all;
            this.notificationS.showSuccess(said);
            // The servers start in a moment : what they say comes with the next look.
            setTimeout(() => this.load(), 700);
            return true;
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'The versions of the language could not be saved.');
            return false;
        } finally {
            this.saving = false;
        }
    }
}
