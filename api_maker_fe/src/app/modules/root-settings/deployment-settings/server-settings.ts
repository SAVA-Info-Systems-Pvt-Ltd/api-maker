import {
    IServerConfiguration,
    IServerConfigurationHistoryEntry,
    IServerConfigurationReport,
    IServerConfigurationValue,
    IServerEnvironmentVariable,
    IServerSetting,
    IServerSettingGroup,
    IServerSettingOnServer,
    IServerSettingsCatalog,
    TServerSettingOrigin,
} from '../../../interfaces/shared/models/IServerConfiguration';

/** The six fields of a cron expression of API Maker : the first one is the seconds. */
export const CRON_FIELDS = [
    { label: 'Seconds', min: 0, max: 59 },
    { label: 'Minutes', min: 0, max: 59 },
    { label: 'Hours', min: 0, max: 23 },
    { label: 'Day of month', min: 1, max: 31 },
    { label: 'Month', min: 0, max: 11 },
    { label: 'Day of week', min: 0, max: 6 },
];

/** Words of each layer a value comes from. */
export const ORIGINS: Record<TServerSettingOrigin, { label: string; short: string; icon: string }> = {
    default: { label: 'Built-in default', short: 'default', icon: 'fas fa-cube' },
    file: { label: 'Settings file (package.json / --settingsPath)', short: 'settings file', icon: 'fas fa-file-code' },
    configured: { label: 'Set on this page', short: 'this page', icon: 'fas fa-sliders-h' },
    envFile: { label: '.env file of the server', short: '.env', icon: 'fas fa-file-alt' },
    environment: { label: 'Environment of the process', short: 'environment', icon: 'fas fa-terminal' },
    commandLine: { label: 'Command line', short: 'command line', icon: 'fas fa-chevron-right' },
};

/** The layers of a server which win over this page. */
const OWN_LAYERS: TServerSettingOrigin[] = ['envFile', 'environment', 'commandLine'];

/** A value which was not changed : in the draft, a setting without a value is `undefined`. */
const UNSET = undefined;

/** One change which is not saved, for the review. */
export interface IServerSettingChange {
    setting: IServerSetting;
    before: any;
    after: any;
    /** On which servers the value changes nothing : their own layers win there. */
    overriddenOn: { server: string; origin: TServerSettingOrigin }[];
    /** On which servers a restart applies it. */
    appliesOn: string[];
}

/** An option of a dropdown. */
export interface IOption {
    label: string;
    value: any;
}

/**
 * The settings of the `am` block of the page Deployment settings, as the page edits them : the catalog of every
 * setting, the values saved, the values of the page (what Save keeps), and what each server says about them. Every
 * server reads the values saved when it starts.
 */
export class ServerSettings {
    data?: IServerConfiguration;
    catalog?: IServerSettingsCatalog;

    /** The values saved, by path. */
    saved: Record<string, any> = {};
    /** The values of the page, by path : what Save would keep. A path without a value is the default. */
    draft: Record<string, any> = {};
    /** The text of the settings which are typed as text but kept as something else (lists). */
    texts: Record<string, string> = {};
    /** The secrets shown in clear. */
    revealed = new Set<string>();
    /** The settings whose servers are shown. */
    expanded = new Set<string>();
    /** The time zones a browser knows, for the check of a time zone. */
    timeZones: string[] = [];

    /** The options of the dropdowns, by path : built once per catalog. */
    private optionsByPath: Record<string, IOption[]> = {};

    constructor() {
        try {
            this.timeZones = (Intl as any).supportedValuesOf?.('timeZone') || [];
        } catch {
            this.timeZones = [];
        }
    }

    /** What the server answered : the draft becomes the values saved, unless it is kept. */
    apply(data: IServerConfiguration, keepDraft = false) {
        const previous = this.draft;
        this.data = data;
        this.catalog = data.catalog;
        this.saved = {};
        for (const value of data.values || []) this.saved[value.path] = value.value;
        this.draft = keepDraft ? previous : this.clone(this.saved);
        this.texts = {};
        this.optionsByPath = {};
    }

    // ───────────────────────────── what there is ─────────────────────────────

    group(key: string): IServerSettingGroup | undefined {
        return this.catalog?.groups.find(group => group.key === key);
    }

    /** The settings of a group the page shows, in their order : a hidden one keeps its default, or what the .env
     * file of each server says. */
    settingsOf(group: string): IServerSetting[] {
        return this.catalog ? this.catalog.settings.filter(setting => setting.group === group && !setting.hidden) : [];
    }

    settingOf(path: string): IServerSetting | undefined {
        return this.catalog?.settings.find(setting => setting.path === path);
    }

    get servers(): IServerConfigurationReport[] {
        return this.data?.servers || [];
    }

    get thisServer(): IServerConfigurationReport | undefined {
        return this.servers.find(server => server.serverId === this.data?.thisServer) || this.servers[0];
    }

    get environmentVariables(): IServerEnvironmentVariable[] {
        return this.catalog?.environment || [];
    }

    get history(): IServerConfigurationHistoryEntry[] {
        return [...(this.data?.history || [])].reverse();
    }

    get setCount() {
        return this.catalog ? this.catalog.settings.filter(setting => this.isSet(setting)).length : 0;
    }

    get unsaved(): IServerSetting[] {
        return this.catalog ? this.catalog.settings.filter(setting => this.isUnsaved(setting)) : [];
    }

    get unsavedCount() {
        return this.unsaved.length;
    }

    /** The saved values a restart still has to apply, by server. */
    get pendingByServer() {
        return this.servers
            .map(server => ({ server, settings: (server.settings || []).filter(row => row.pending) }))
            .filter(entry => entry.settings.length);
    }

    pendingCountOf(server: IServerConfigurationReport) {
        return (server.settings || []).filter(row => row.pending).length;
    }

    get pendingSettingsCount() {
        const paths = new Set<string>();
        for (const entry of this.pendingByServer) {
            for (const row of entry.settings) paths.add(row.path);
        }
        return paths.size;
    }

    /** Servers which started with the values saved here, and could not start with them any more. */
    get troubledServers() {
        return this.servers.filter(server => !server.refused?.length && server.problems?.length);
    }

    get refusedServers() {
        return this.servers.filter(server => server.refused?.length);
    }

    get unreadableServers() {
        return this.servers.filter(server => server.error);
    }

    // ───────────────────────────── one setting ─────────────────────────────

    variable(setting: IServerSetting) {
        return `am__${setting.path.split('.').join('__')}`;
    }

    isSet(setting: IServerSetting) {
        return this.draft[setting.path] !== UNSET;
    }

    isUnsaved(setting: IServerSetting) {
        return !this.same(this.draft[setting.path], this.saved[setting.path]);
    }

    wasSet(setting: IServerSetting) {
        return this.saved[setting.path] !== UNSET;
    }

    rowsOf(setting: IServerSetting): { server: IServerConfigurationReport; row: IServerSettingOnServer }[] {
        return this.servers
            .map(server => ({ server, row: (server.settings || []).find(row => row.path === setting.path) }))
            .filter(entry => !!entry.row);
    }

    rowHere(setting: IServerSetting): IServerSettingOnServer | undefined {
        return this.thisServer?.settings?.find(row => row.path === setting.path);
    }

    /** The servers whose own layers win over the value of this page : the value saved does nothing there. */
    overriddenServers(setting: IServerSetting) {
        if (!this.wasSet(setting) && !this.isSet(setting)) return [];
        return this.rowsOf(setting).filter(({ row }) => OWN_LAYERS.includes(row.nextOrigin || row.origin));
    }

    pendingServers(setting: IServerSetting) {
        return this.rowsOf(setting).filter(({ row }) => row.pending);
    }

    setValue(setting: IServerSetting, value: any) {
        this.draft = { ...this.draft, [setting.path]: value };
    }

    /** Back to the default : nothing set on this page. */
    reset(setting: IServerSetting) {
        const draft = { ...this.draft };
        delete draft[setting.path];
        this.draft = draft;
        delete this.texts[setting.path];
    }

    /** Back to the value saved. */
    undo(setting: IServerSetting) {
        const draft = { ...this.draft };
        if (this.saved[setting.path] === UNSET) delete draft[setting.path];
        else draft[setting.path] = this.clone(this.saved[setting.path]);
        this.draft = draft;
        delete this.texts[setting.path];
    }

    discardAll() {
        this.draft = this.clone(this.saved);
        this.texts = {};
    }

    toggleExpanded(setting: IServerSetting) {
        if (this.expanded.has(setting.path)) this.expanded.delete(setting.path);
        else this.expanded.add(setting.path);
    }

    toggleReveal(path: string) {
        if (this.revealed.has(path)) this.revealed.delete(path);
        else this.revealed.add(path);
    }

    /** The value the input shows : the one of the page, else nothing (the placeholder says the default). */
    inputValue(setting: IServerSetting) {
        const value = this.draft[setting.path];
        return value === UNSET || value === null ? '' : value;
    }

    onText(setting: IServerSetting, text: any) {
        if (setting.type === 'integer' || setting.type === 'number') {
            if (text === '' || text === null || text === undefined) {
                this.reset(setting);
                return;
            }
            const number = Number(text);
            this.setValue(setting, Number.isFinite(number) ? number : text);
            return;
        }
        this.setValue(setting, text);
    }

    /** The options of the dropdown of a setting : its default first, which leaves it to the layers of each server. */
    optionsOf(setting: IServerSetting, timeZones: { id: string; name: string }[] = []): IOption[] {
        if (this.optionsByPath[setting.path]) return this.optionsByPath[setting.path];
        const byDefault: IOption = { label: `Default (${this.defaultShown(setting)})`, value: null };
        let options: IOption[];
        switch (setting.type) {
            case 'boolean':
                options = [byDefault, { label: 'On', value: true }, { label: 'Off', value: false }];
                break;
            case 'timezone':
                options = [byDefault, ...timeZones.map(zone => ({ label: zone.name, value: zone.id }))];
                break;
            default:
                options = [byDefault, ...(setting.options || []).map(option => ({ label: option, value: option }))];
        }
        // A list of zones asked for before the zones are there is made again.
        if (setting.type !== 'timezone' || timeZones.length) this.optionsByPath[setting.path] = options;
        return options;
    }

    /** The value the dropdown of a setting shows : `null` for its default. */
    choiceOf(setting: IServerSetting) {
        const value = this.draft[setting.path];
        return value === UNSET ? null : value;
    }

    onChoice(setting: IServerSetting, value: any) {
        if (value === null || value === undefined || value === '') this.reset(setting);
        else this.setValue(setting, value);
    }

    /** One value, or several separated by commas. */
    audienceText(setting: IServerSetting) {
        if (this.texts[setting.path] !== undefined) return this.texts[setting.path];
        const value = this.draft[setting.path];
        if (value === UNSET || value === null) return '';
        return Array.isArray(value) ? value.join(', ') : String(value);
    }

    onAudience(setting: IServerSetting, text: string) {
        this.texts[setting.path] = text;
        const items = text.split(',').map(item => item.trim()).filter(item => item);
        if (!items.length) {
            this.reset(setting);
            this.texts[setting.path] = text;
            return;
        }
        this.setValue(setting, items.length === 1 ? items[0] : items);
    }

    nodesOf(setting: IServerSetting): { host: string; port: any; pass: string }[] {
        const value = this.draft[setting.path];
        return Array.isArray(value) ? value : [];
    }

    addNode(setting: IServerSetting) {
        const nodes = this.clone(this.nodesOf(setting));
        nodes.push({ host: '127.0.0.1', port: 6379, pass: '' });
        this.setValue(setting, nodes);
    }

    changeNode(setting: IServerSetting, index: number, field: 'host' | 'port' | 'pass', value: string) {
        const nodes = this.clone(this.nodesOf(setting));
        nodes[index] = { ...nodes[index], [field]: field === 'port' ? (value === '' || value === null ? '' : Number(value)) : value };
        this.setValue(setting, nodes);
    }

    removeNode(setting: IServerSetting, index: number) {
        const nodes = this.clone(this.nodesOf(setting));
        nodes.splice(index, 1);
        if (!nodes.length && !this.wasSet(setting)) this.reset(setting);
        else this.setValue(setting, nodes);
    }

    /** 32 letters and digits for a secret. */
    generate(setting: IServerSetting) {
        this.revealed.add(setting.path);
        this.setValue(setting, ServerSettings.randomSecret(32));
    }

    static randomSecret(length: number) {
        const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789';
        const bytes = new Uint32Array(length);
        crypto.getRandomValues(bytes);
        return Array.from(bytes, byte => alphabet[byte % alphabet.length]).join('');
    }

    /** What is wrong with the value of the page, before the server is asked. */
    problemOf(setting: IServerSetting): string {
        if (!this.isSet(setting)) return '';
        const value = this.draft[setting.path];
        const empty = (typeof value === 'string' && !value.trim()) || (Array.isArray(value) && !value.length);
        if (setting.required && empty) return 'Can not be empty : use the default instead.';
        switch (setting.type) {
            case 'integer':
            case 'number': {
                if (typeof value !== 'number' || !Number.isFinite(value)) return 'A number, please.';
                if (setting.type === 'integer' && !Number.isInteger(value)) return 'A whole number, please.';
                if (setting.min !== undefined && setting.min !== null && value < setting.min) return `At least ${this.number(setting.min)}.`;
                if (setting.max !== undefined && setting.max !== null && value > setting.max) return `At most ${this.number(setting.max)}.`;
                return '';
            }
            case 'cron':
                return ServerSettings.cronProblem(String(value || ''));
            case 'timezone': {
                const text = String(value || '').trim();
                if (text && this.timeZones.length && !this.timeZones.some(zone => zone.toLowerCase() === text.toLowerCase())
                    && !/^(utc|gmt|local|system|default)([+-]\d{1,2}(:\d{2})?)?$/i.test(text)) {
                    return 'Not a time zone this browser knows : the server checks it on save.';
                }
                return '';
            }
            case 'redisNodes':
                return ServerSettings.nodesProblem(this.nodesOf(setting));
            default:
                return '';
        }
    }

    get hasProblems() {
        return this.unsaved.some(setting => this.problemOf(setting));
    }

    static nodesProblem(nodes: { host: string; port: any }[]): string {
        for (let index = 0; index < nodes.length; index++) {
            const node = nodes[index];
            if (!String(node.host || '').trim()) return `Node ${index + 1} needs a host.`;
            const port = Number(node.port);
            if (!Number.isInteger(port) || port < 1 || port > 65535) return `Node ${index + 1} needs a port between 1 and 65535.`;
        }
        return '';
    }

    static cronProblem(expression: string): string {
        const parts = expression.trim().split(/\s+/).filter(part => part);
        if (!parts.length) return 'A cron expression, please.';
        if (parts.length !== 6) return `6 fields (seconds first), not ${parts.length}.`;
        for (let i = 0; i < 6; i++) {
            const field = CRON_FIELDS[i];
            const problem = ServerSettings.cronFieldProblem(parts[i], field.min, field.max);
            if (problem) return `${field.label} : ${problem}`;
        }
        return '';
    }

    private static cronFieldProblem(token: string, min: number, max: number): string {
        if (token === '*') return '';
        for (const part of token.split(',')) {
            if (!part) return `an empty value in "${token}".`;
            const [range, step] = part.split('/');
            if (step !== undefined && (!Number.isInteger(Number(step)) || Number(step) <= 0)) return `"/${step}" is no step.`;
            if (range === '*') continue;
            const bounds = range.split('-').map(Number);
            if (bounds.some(bound => !Number.isInteger(bound))) return `"${range}" is no number.`;
            if (bounds.some(bound => bound < min || bound > max) || (bounds.length === 2 && bounds[0] > bounds[1])) return `"${range}" is outside ${min}-${max}.`;
        }
        return '';
    }

    // ───────────────────────────── words ─────────────────────────────

    /** A number in words : grouped by thousands from 100,000 on, so ports and small counts stay as they are typed. */
    number(value: number) {
        if (typeof value !== 'number') return String(value);
        return Math.abs(value) >= 100000 ? value.toLocaleString('en-US') : String(value);
    }

    /** A value in words : numbers grouped, with their unit; a secret as dots. */
    show(setting: IServerSetting, value: any, secretAsDots = true): string {
        if (value === UNSET || value === null) return '—';
        if (setting.secret && secretAsDots) {
            if (Array.isArray(value)) return `${value.length} node${value.length === 1 ? '' : 's'}`;
            return value === '' ? 'empty' : '••••••••';
        }
        if (typeof value === 'boolean') return value ? 'on' : 'off';
        if (typeof value === 'number') return `${this.number(value)}${setting.unit ? ' ' + setting.unit : ''}`;
        if (Array.isArray(value)) {
            if (setting.type === 'redisNodes') return value.map(node => `${node.host}:${node.port}`).join(', ') || 'none';
            return value.join(', ');
        }
        if (value === '') return 'empty';
        return String(value);
    }

    defaultShown(setting: IServerSetting) {
        if (setting.defaultText) return setting.defaultText;
        if (setting.default === null || setting.default === undefined || setting.default === '') return 'none';
        if (Array.isArray(setting.default) && !setting.default.length) return 'none';
        return this.show(setting, setting.default, false);
    }

    placeholderOf(setting: IServerSetting) {
        if (setting.default !== null && setting.default !== undefined && setting.default !== '' && !(Array.isArray(setting.default) && !setting.default.length)) {
            return `Default : ${this.show(setting, setting.default, false)}`;
        }
        if (setting.example) return `e.g. ${setting.example}`;
        return setting.defaultText ? `Default : ${setting.defaultText}` : '';
    }

    rangeOf(setting: IServerSetting) {
        const has = (value: any) => value !== undefined && value !== null;
        if (has(setting.min) && has(setting.max)) return `${this.number(setting.min)} – ${this.number(setting.max)}`;
        if (has(setting.min)) return `≥ ${this.number(setting.min)}`;
        if (has(setting.max)) return `≤ ${this.number(setting.max)}`;
        return '';
    }

    /** What the help of a setting says when the pointer is on its label : what it does, its default, its range, its
     * variable of the .env file. */
    helpOf(setting: IServerSetting): string {
        const lines = [setting.description, ...(setting.notes || [])];
        const facts = [`Default : ${this.defaultShown(setting)}`];
        const range = this.rangeOf(setting);
        if (range) facts.push(`Range : ${range}${setting.unit ? ' ' + setting.unit : ''}`);
        else if (setting.unit && (setting.type === 'integer' || setting.type === 'number')) facts.push(`In ${setting.unit}`);
        lines.push(facts.join(' · '));
        const names = [this.variable(setting), ...(setting.aliases || []).filter(alias => alias !== setting.path)];
        lines.push(`.env : ${names.join(', ')} (a value there wins over this page)`);
        if (setting.scope === 'server') lines.push('Usually a value of each server.');
        return lines.filter(line => line).join('\n\n');
    }

    /** A value of a server in words : a secret says whether it is set; nothing says what applies then. */
    showOnServer(setting: IServerSetting, row: IServerSettingOnServer, next = false): string {
        if (setting.secret) return row.set ? 'set' : 'not set';
        const value = next ? row.nextValue : row.value;
        if (value === null || value === undefined) return `unset : ${this.defaultShown(setting)}`;
        return this.show(setting, value);
    }

    changeShown(path: string, value: any) {
        const setting = this.settingOf(path);
        if (value === null || value === undefined) return 'default';
        if (!setting) return typeof value === 'object' ? JSON.stringify(value) : String(value);
        if (setting.secret) return String(value);
        return this.show(setting, value);
    }

    envOnServer(server: IServerConfigurationReport, variable: IServerEnvironmentVariable) {
        return server.environment?.find(row => row.name === variable.name);
    }

    // ───────────────────────────── saving ─────────────────────────────

    /** The values Save sends : every value of the page. */
    valuesOfDraft(): IServerConfigurationValue[] {
        return Object.keys(this.draft)
            .filter(path => this.draft[path] !== UNSET && this.draft[path] !== null)
            .map(path => ({ path, value: this.draft[path] }));
    }

    /** The changes which are not saved, for the review. */
    changes(): IServerSettingChange[] {
        return this.unsaved.map(setting => ({
            setting,
            before: this.saved[setting.path],
            after: this.draft[setting.path],
            overriddenOn: [],
            appliesOn: [],
        }));
    }

    /** What every server said of the values of the page : where they change nothing, where a restart applies them. */
    static impactOn(changes: IServerSettingChange[], servers: IServerConfigurationReport[]) {
        for (const change of changes) {
            for (const server of servers || []) {
                const row = server.settings?.find(item => item.path === change.setting.path);
                if (!row) continue;
                const origin = row.nextOrigin || row.origin;
                if (OWN_LAYERS.includes(origin)) change.overriddenOn.push({ server: server.serverName || server.serverId, origin });
                else if (row.pending) change.appliesOn.push(server.serverName || server.serverId);
            }
        }
    }

    get secretsSaved() {
        return Object.keys(this.saved).filter(path => this.settingOf(path)?.secret);
    }

    get valuesSaved() {
        return Object.keys(this.saved).filter(path => !this.settingOf(path)?.secret);
    }

    // ───────────────────────────── helpers ─────────────────────────────

    same(a: any, b: any) {
        return ServerSettings.canonical(a) === ServerSettings.canonical(b);
    }

    static canonical(value: any): string {
        if (value === UNSET) return 'undefined';
        if (value === null || typeof value !== 'object') return JSON.stringify(value);
        if (Array.isArray(value)) return `[${value.map(item => ServerSettings.canonical(item)).join(',')}]`;
        return `{${Object.keys(value).sort().map(key => `${JSON.stringify(key)}:${ServerSettings.canonical(value[key])}`).join(',')}}`;
    }

    clone<T>(value: T): T {
        return value === UNSET ? value : JSON.parse(JSON.stringify(value));
    }
}
