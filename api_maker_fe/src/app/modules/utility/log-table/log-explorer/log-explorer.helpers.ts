import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { ELogFilterField, ILogSearchFilter, TLogSort } from '../../../../interfaces/shared/models/ILogSearch';

import { themeToken } from '../../../../shared/theme-tokens';
/**
 * Presentation helpers for the Log Explorer.
 *
 * Colours are assigned by identity and never cycled, so one category keeps its hue. Colour is never the
 * only signal — every state also carries a label, an icon, or both.
 */

/**
 * Category -> design token. The values live in root-styles.css (`--series-N`);
 * resolve one with `categoryColor()` rather than reading a colour from here.
 */
export const CATEGORY_COLOR_TOKENS: { [key: string]: string } = {
    [EAPICategory.INSTANCES]: '--series-1', // blue
    [EAPICategory.CUSTOM_APIS]: '--series-2', // green
    [EAPICategory.SYSTEM_APIS]: '--series-3', // purple
    [EAPICategory.SCHEDULERS]: '--series-5', // teal
    [EAPICategory.EVENTS]: '--series-6', // pink
    [EAPICategory.WEB_SOCKET_EVENT]: '--series-7', // indigo
};

export const CATEGORY_LABELS: { [key: string]: string } = {
    [EAPICategory.INSTANCES]: 'Instance',
    [EAPICategory.CUSTOM_APIS]: 'Custom',
    [EAPICategory.SYSTEM_APIS]: 'System',
    [EAPICategory.SCHEDULERS]: 'Scheduler',
    [EAPICategory.EVENTS]: 'Event',
    [EAPICategory.WEB_SOCKET_EVENT]: 'WebSocket',
};

export const STATUS_COLORS = {
    get good() { return themeToken('--status-good'); },
    get warning() { return themeToken('--status-warn'); },
    get critical() { return themeToken('--status-crit'); },
    get info() { return themeToken('--status-info'); },
    get muted() { return themeToken('--status-muted'); },
};

export function categoryColor(category: string): string {
    const tokenName = CATEGORY_COLOR_TOKENS[category];
    return tokenName ? themeToken(tokenName) : STATUS_COLORS.muted;
}

export function categoryLabel(category: string): string {
    return CATEGORY_LABELS[category] || category || 'Unknown';
}

/** Human label for a filterable field — used by the sidebar and by the filter chips. */
export const FIELD_LABELS: { [key in ELogFilterField]?: string } = {
    [ELogFilterField.category]: 'Category',
    [ELogFilterField.requestMethod]: 'Method',
    [ELogFilterField.statusCode]: 'Status code',
    [ELogFilterField.statusClass]: 'Status',
    [ELogFilterField.success]: 'Outcome',
    [ELogFilterField.apiIdentity]: 'API',
    [ELogFilterField.systemApiName]: 'System API',
    [ELogFilterField.instanceName]: 'Instance',
    [ELogFilterField.databaseName]: 'Database',
    [ELogFilterField.collectionName]: 'Collection',
    [ELogFilterField.server]: 'Server',
    [ELogFilterField.apiUserName]: 'API user',
    [ELogFilterField.apiAccessType]: 'Access type',
    [ELogFilterField.isCachedResponse]: 'Cached',
    [ELogFilterField.hasConsoleLogs]: 'Has logs',
    [ELogFilterField.errorCode]: 'Error code',
};

export const FIELD_ICONS: { [key in ELogFilterField]?: string } = {
    [ELogFilterField.category]: 'fa-layer-group',
    [ELogFilterField.requestMethod]: 'fa-code',
    [ELogFilterField.statusCode]: 'fa-hashtag',
    [ELogFilterField.statusClass]: 'fa-adjust',
    [ELogFilterField.apiIdentity]: 'fa-fire',
    [ELogFilterField.instanceName]: 'fa-database',
    [ELogFilterField.server]: 'fa-server',
    [ELogFilterField.apiUserName]: 'fa-user',
    [ELogFilterField.apiAccessType]: 'fa-key',
    [ELogFilterField.errorCode]: 'fa-bug',
};

export function fieldLabel(field: ELogFilterField): string {
    return FIELD_LABELS[field] || field;
}

export function fieldIcon(field: ELogFilterField): string {
    return FIELD_ICONS[field] || 'fa-tag';
}

/** HTTP method → the colour class the app already uses for methods elsewhere. */
export function methodClass(method: string): string {
    const m = (method || '').toUpperCase();
    if (m === 'GET') return 'get';
    if (m === 'POST') return 'post';
    if (m === 'PUT') return 'put';
    if (m === 'DELETE') return 'delete';
    return '';
}

export function statusClassOf(statusCode: number): string {
    if (!statusCode || statusCode < 100) return '';
    return `${Math.floor(statusCode / 100)}xx`;
}

/** 12 345 → "12.3K". */
export function formatNumber(n: number): string {
    if (n == null || isNaN(n)) return '0';
    const abs = Math.abs(n);
    if (abs >= 1e9) return (n / 1e9).toFixed(2) + 'B';
    if (abs >= 1e6) return (n / 1e6).toFixed(2) + 'M';
    if (abs >= 1e3) return (n / 1e3).toFixed(1) + 'K';
    return String(Math.round(n));
}

export function formatBytes(bytes: number): string {
    if (bytes == null || isNaN(bytes) || bytes <= 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let value = bytes;
    let i = 0;
    while (value >= 1024 && i < units.length - 1) {
        value /= 1024;
        i++;
    }
    return `${value.toFixed(value >= 100 || i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatMs(ms: number): string {
    if (ms == null || isNaN(ms)) return '—';
    if (ms >= 1000) return (ms / 1000).toFixed(2) + ' s';
    return Math.round(ms) + ' ms';
}

/** "3 min ago" / "2 h ago" — the relative age shown next to every event. */
export function timeAgo(date: string | Date): string {
    if (!date) return '';
    const then = new Date(date).getTime();
    if (isNaN(then)) return '';
    const seconds = Math.max(0, Math.round((Date.now() - then) / 1000));
    if (seconds < 60) return `${seconds}s ago`;
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `${minutes}m ago`;
    const hours = Math.round(minutes / 60);
    if (hours < 24) return `${hours}h ago`;
    return `${Math.round(hours / 24)}d ago`;
}

/** A time-range preset. `minutes` is relative to "now" and is re-evaluated on every refresh. */
export interface ITimeRangePreset {
    label: string;
    minutes: number;
}

export const TIME_RANGE_PRESETS: ITimeRangePreset[] = [
    {
        label: 'Last 15 minutes',
        minutes: 15,
    },
    {
        label: 'Last 1 hour',
        minutes: 60,
    },
    {
        label: 'Last 4 hours',
        minutes: 240,
    },
    {
        label: 'Last 24 hours',
        minutes: 1440,
    },
    {
        label: 'Last 7 days',
        minutes: 10_080,
    },
    {
        label: 'Last 30 days',
        minutes: 43_200,
    },
];

export const SORT_OPTIONS: { label: string; value: TLogSort; icon: string }[] = [
    {
        label: 'Newest first',
        value: 'newest',
        icon: 'fa-sort-amount-down',
    },
    {
        label: 'Oldest first',
        value: 'oldest',
        icon: 'fa-sort-amount-up',
    },
    {
        label: 'Slowest first',
        value: 'slowest',
        icon: 'fa-tachometer-alt',
    },
    {
        label: 'Fastest first',
        value: 'fastest',
        icon: 'fa-bolt',
    },
];

/** Every column the table can show. `always` columns cannot be switched off. */
export interface ILogColumn {
    key: string;
    label: string;
    width?: string;
    always?: boolean;
    /** Right-aligned numeric column. */
    numeric?: boolean;
}

export const LOG_COLUMNS: ILogColumn[] = [
    {
        key: 'time',
        label: 'Time',
        width: '160px',
        always: true,
    },
    {
        key: 'status',
        label: 'Status',
        width: '96px',
        always: true,
    },
    {
        key: 'method',
        label: 'Method',
        width: '80px',
    },
    {
        key: 'category',
        label: 'Category',
        width: '120px',
    },
    {
        key: 'api',
        label: 'API',
        always: true,
    },
    {
        key: 'duration',
        label: 'Duration',
        width: '96px',
        numeric: true,
    },
    {
        key: 'rows',
        label: 'Rows',
        width: '70px',
        numeric: true,
    },
    {
        key: 'size',
        label: 'Size',
        width: '90px',
        numeric: true,
    },
    {
        key: 'apiUser',
        label: 'API user',
        width: '130px',
    },
    {
        key: 'server',
        label: 'Server',
        width: '150px',
    },
    {
        key: 'url',
        label: 'URL',
        width: '260px',
    },
];

export const DEFAULT_VISIBLE_COLUMNS = ['time', 'status', 'method', 'category', 'api', 'duration', 'rows', 'size'];

/**
 * Columns of the explorer when it shows the logs of one item (`ILogExplorerFocus`). Category and method are the
 * same on every row there, so they give their place to who called and which server answered.
 */
export const DEFAULT_FOCUS_COLUMNS = ['time', 'status', 'api', 'duration', 'rows', 'size', 'apiUser', 'server'];

/** Window the logs of one item are opened on : wide enough to find the last calls of a quiet item. */
export const FOCUS_RANGE_MINUTES = 7 * 24 * 60;

/** A search the user chose to keep, stored in this browser only. */
export interface ISavedLogSearch {
    id: string;
    name: string;
    filter: ILogSearchFilter;
    sort: TLogSort;
    /** Relative window in minutes, so a saved search stays "the last hour" rather than a frozen hour. */
    rangeMinutes: number;
    createdAt: number;
}

/**
 * The explorer opened for the logs of ONE item : a custom API, a scheduler, an event… (the log button of a grid).
 *
 * `fields` are the clauses which select the logs of the item. They are part of every query and are not listed
 * among the filters, the title says what they are. What the screen offers is narrowed to what is useful for
 * one item, and "All logs" goes back to the whole explorer.
 */
export interface ILogExplorerFocus {
    /** What the item is : "Custom API", "Scheduler", … */
    kind: string;
    /** Its name. */
    label: string;
    /** Where it lives, outermost first : instance, database, collection. */
    trail?: string[];
    fields: ILogSearchFilter['fields'];
}

/** Everything that defines what the screen is showing — the unit that gets shared through the URL. */
export interface ILogExplorerState {
    focus?: ILogExplorerFocus;
    text?: string;
    fields?: ILogSearchFilter['fields'];
    minDurationMS?: number;
    maxDurationMS?: number;
    rangeMinutes?: number;
    from?: string;
    to?: string;
    sort?: TLogSort;
}

/**
 * URL round-trip for the screen state.
 *
 * Base64 of the JSON, so one `?s=` parameter carries an arbitrary filter set without needing a
 * parameter per facet — the point is that a filtered view can be pasted to a colleague. Anything that
 * fails to decode is ignored: a mangled link opens the default view rather than an error.
 */
export function encodeState(state: ILogExplorerState): string {
    try {
        return btoa(unescape(encodeURIComponent(JSON.stringify(state))));
    } catch (e) {
        return '';
    }
}

export function decodeState(encoded: string): ILogExplorerState {
    try {
        if (!encoded) return null;
        return JSON.parse(decodeURIComponent(escape(atob(encoded))));
    } catch (e) {
        return null;
    }
}

/** CSV of whatever rows are on screen. Quoted defensively — log values contain commas and quotes. */
export function toCsv(rows: any[], columns: { key: string; label: string; value: (row: any) => any }[]): string {
    const escapeCell = (value: any) => {
        if (value === null || value === undefined) return '';
        const text = `${value}`.replace(/"/g, '""');
        return /[",\n\r]/.test(text) ? `"${text}"` : text;
    };
    const head = columns.map(c => escapeCell(c.label)).join(',');
    const body = rows.map(row => columns.map(c => escapeCell(c.value(row))).join(',')).join('\n');
    return `${head}\n${body}`;
}

export function downloadFile(content: string, filename: string, mime: string) {
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = filename;
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    // Revoking immediately can cancel the download in some browsers, so give the click a tick.
    setTimeout(() => URL.revokeObjectURL(url), 1000);
}
