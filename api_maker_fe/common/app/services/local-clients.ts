/**
 * The local clients which sync the account (the ones of every developer who runs `npm run start` or `npm run test` in a
 * clone with its sync token), as the server lists them to the tabs of the panel (`BROWSER_LOCAL_CLIENTS`) : what each
 * said of itself, and what the server knows of it. The bar of the panel shows them.
 */
export interface ILocalClientPresence {
    /** Its id among the clients of the servers (`wsClientId`). */
    id: string;
    /** The name the config of the local client gives it (optional). */
    name?: string;
    /** Its machine, and the user of its system. */
    host?: string;
    user?: string;
    /** The name of its folder. */
    folder?: string;
    /** `darwin`, `win32`, `linux`. */
    platform?: string;
    /** `sync` (npm run start), `test` (npm run test) or `security` (npm run security). */
    mode?: string;
    version?: string;
    /** The address it came from. */
    address?: string;
    /** It came inside the encrypted channel and proved the sync token without sending it. */
    encrypted?: boolean;
    /** When it registered (milliseconds since 1970). */
    since?: number;
}

/** The local clients a message of the server lists ; what is no local client is left out. */
export function localClientsOf(eventData: any): ILocalClientPresence[] {
    const clients = Array.isArray(eventData?.clients) ? eventData.clients : [];
    return clients.filter((client: any) => client && typeof client === 'object' && typeof client.id === 'string' && client.id);
}

/** The command of a client which runs once and ends : `npm run test`. Nothing for the one which goes on syncing. */
export function runOfClient(client: ILocalClientPresence): string {
    return client.mode === 'test' || client.mode === 'security' ? `npm run ${client.mode}` : '';
}

/** A machine as people name it : `MacBook-Pro`, not `MacBook-Pro.local`. */
function shortHost(host?: string): string {
    return (host || '').replace(/\.(local|lan|home|localdomain)$/i, '');
}

/** The user and the machine of a local client : `jane@ThinkPad`. */
export function machineOf(client: ILocalClientPresence): string {
    const host = shortHost(client.host);
    if (client.user && host) return `${client.user}@${host}`;
    return host || client.user || '';
}

/** What a local client is called : the name it was given, else its user and machine. */
export function nameOf(client: ILocalClientPresence): string {
    return client.name || machineOf(client) || 'A local client';
}

/** The letters of its avatar : the first letters of the first two words of its name, else of its user. */
export function initialsOf(client: ILocalClientPresence): string {
    const words = (client.name || client.user || shortHost(client.host) || '?').trim().split(/[\s._@-]+/).filter(Boolean);
    return words.slice(0, 2).map((word) => word[0]).join('').toUpperCase() || '?';
}

/** The system, as people name it. */
export function platformOf(platform?: string): string {
    switch (platform) {
    case 'darwin':
        return 'macOS';
    case 'win32':
        return 'Windows';
    case 'linux':
        return 'Linux';
    default:
        return platform || '';
    }
}

/** What else is known of it : its machine (when it has a name), its folder, its system. */
export function detailOf(client: ILocalClientPresence): string {
    return [client.name ? machineOf(client) : '', client.folder, platformOf(client.platform)].filter(Boolean).join(' · ');
}

/** Since when it is connected, from `now`. */
export function sinceOf(client: ILocalClientPresence, now: number): string {
    if (typeof client.since !== 'number' || !client.since) return '';
    const seconds = Math.max(0, Math.round((now - client.since) / 1000));
    if (seconds < 60) return 'connected just now';
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `connected ${minutes} min ago`;
    const hours = Math.round(minutes / 60);
    if (hours < 48) return `connected ${hours} h ago`;
    return `connected ${Math.round(hours / 24)} days ago`;
}

/** One line of who syncs the account : `2 local clients are connected : Alice, jane@ThinkPad`. */
export function summaryOf(clients: ILocalClientPresence[]): string {
    if (!clients.length) return 'No local client is connected';
    const count = clients.length === 1 ? '1 local client is connected' : `${clients.length} local clients are connected`;
    return `${count} : ${clients.map(nameOf).join(', ')}`;
}

/** The local clients of `now` which `before` did not have. */
export function newcomers(before: ILocalClientPresence[], now: ILocalClientPresence[]): ILocalClientPresence[] {
    const known = new Set(before.map((client) => client.id));
    return now.filter((client) => !known.has(client.id));
}
