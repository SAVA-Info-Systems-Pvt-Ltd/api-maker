import { IUserSession, IUserSessionPerson, IUserSessionsPage, TUserSessionNetwork } from '../../../interfaces/shared/models/IUserSession';

/**
 * What the page Active Sessions says of a session, in words and icons : kept apart from the component, so tests read it
 * without Angular.
 */

/** A small mark next to a session : something worth a look. */
export interface ISessionMark {
    text: string;
    tone: 'warn' | 'info' | 'muted' | 'bad';
    tip: string;
    /** A hook for the tests and the specs. */
    id: string;
}

/** The numbers at the top of the page. */
export interface ISessionsSummary {
    /** The sessions with a tab of the panel open. */
    active: number;
    /** The people with an active session. */
    people: number;
    /** Active sessions from a new device or a new address. */
    attention: number;
    inactive: number;
    /** The inactive sessions which still stand : no tab is open, but their tokens work. */
    idle: number;
}

/** The icon of the kind of device. */
export function deviceIcon(session: Pick<IUserSession, 'device'>): string {
    switch (session.device) {
        case 'Mobile':
            return 'fas fa-mobile-alt';
        case 'Tablet':
            return 'fas fa-tablet-alt';
        case 'Program':
            return 'fas fa-terminal';
        default:
            return 'fas fa-desktop';
    }
}

/** The icon of the browser, by its name. */
export function browserIcon(browser: string): string {
    const name = (browser || '').toLowerCase();
    if (name.startsWith('edge')) return 'fab fa-edge';
    if (name.startsWith('opera')) return 'fab fa-opera';
    if (name.startsWith('firefox')) return 'fab fa-firefox-browser';
    if (name.startsWith('safari') || name.startsWith('webkit')) return 'fab fa-safari';
    if (name.startsWith('internet explorer')) return 'fab fa-internet-explorer';
    if (name.includes('chrome')) return 'fab fa-chrome';
    return 'fas fa-globe';
}

/** `Chrome 131 on macOS`, or the program alone. */
export function deviceText(session: Pick<IUserSession, 'browser' | 'os'>): string {
    const browser = session.browser || 'Unknown browser';
    return session.os ? `${browser} on ${session.os}` : browser;
}

/** How the person proved who they are. */
export function methodText(method: string): string {
    switch (method) {
        case 'PASSWORD':
            return 'Password';
        case 'TOTP':
            return 'Password and authenticator app';
        case 'EMAIL_OTP':
            return 'Password and code by email';
        case 'RECOVERY_CODE':
            return 'Password and recovery code';
        case 'RENEWED':
            return 'Signed in before sessions were kept';
        default:
            return method || 'Unknown';
    }
}

/** The role of a person. */
export function roleText(userType: string): string {
    switch (userType) {
        case 'ROOT':
            return 'Root';
        case 'ADMIN':
            return 'Admin';
        case 'DEVELOPER':
            return 'Developer';
        default:
            return userType || '';
    }
}

/** The kind of network of an address, in words. Empty when it says nothing. */
export function networkText(network: TUserSessionNetwork | string): string {
    switch (network) {
        case 'local':
            return 'This server';
        case 'private':
            return 'Private network';
        case 'public':
            return 'Internet';
        default:
            return '';
    }
}

/** Why a session is inactive, in words. `me` : the id of the person who reads the page. */
export function reasonText(session: Pick<IUserSession, 'reason' | 'endedBy' | 'user'> & Partial<Pick<IUserSession, 'state'>>, me: string): string {
    if (session.state === 'idle') return 'No tab open';
    switch (session.reason) {
        case 'signedOut':
            return 'Signed out';
        case 'ended': {
            const by = session.endedBy;
            if (!by) return 'Ended';
            if (by.userType === 'PROCESS') return 'Ended by the access token of the server';
            if (by.id && by.id === me) return 'Ended by you';
            if (by.id && by.id === session.user) return 'Ended by the person, from another session';
            return `Ended by ${by.name || 'someone'}${by.userType ? ` (${roleText(by.userType)})` : ''}`;
        }
        case 'passwordChanged':
            return 'Password changed';
        case 'deactivated':
            return 'Person deactivated';
        case 'removed':
            return 'Person removed';
        case 'expired':
            return 'Ran out';
        default:
            return '';
    }
}

/** When something happened, in words. */
export function agoText(at: number, now: number): string {
    if (!at) return 'never';
    const seconds = Math.max(0, Math.round((now - at) / 1000));
    if (seconds < 45) return 'just now';
    const minutes = Math.round(seconds / 60);
    if (minutes < 60) return `${minutes} min ago`;
    const hours = Math.round(minutes / 60);
    if (hours < 24) return `${hours} h ago`;
    const days = Math.round(hours / 24);
    return days === 1 ? 'yesterday' : `${days} days ago`;
}

/** When something comes, in words. */
export function inText(at: number, now: number): string {
    if (!at) return '';
    const left = at - now;
    if (left <= 0) return 'now';
    const minutes = Math.ceil(left / 60_000);
    if (minutes < 60) return `in ${minutes} min`;
    const hours = Math.round(minutes / 60);
    if (hours < 48) return `in ${hours} h`;
    return `in ${Math.round(hours / 24)} days`;
}

/** A moment, written in full for a tooltip. */
export function dateText(at: number): string {
    if (!at) return '';
    return new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

/** Whether the last use came from another address than the sign in. */
export function addressChanged(session: Pick<IUserSession, 'ip' | 'lastIp'>): boolean {
    return !!session.lastIp && !!session.ip && session.lastIp !== session.ip;
}

/** What is worth a look in a session : a new device, a new address, an address which changed, a sign in of a program. */
export function marks(session: IUserSession, keptDays: number): ISessionMark[] {
    const days = keptDays || 30;
    const found: ISessionMark[] = [];
    if (session.newDevice) {
        found.push({ id: 'new-device', text: 'New device', tone: 'warn', tip: `No sign in of the last ${days} days came from this browser and system.` });
    }
    if (session.newIp) {
        found.push({ id: 'new-ip', text: 'New IP', tone: 'warn', tip: `No sign in of the last ${days} days came from ${session.ip}.` });
    }
    if (addressChanged(session)) {
        found.push({ id: 'ip-changed', text: 'IP changed', tone: 'info', tip: `Signed in from ${session.ip}. Used last from ${session.lastIp}.` });
    }
    if (session.method === 'RECOVERY_CODE') {
        found.push({ id: 'recovery-code', text: 'Recovery code', tone: 'warn', tip: 'Signed in with a recovery code, in place of the authenticator app or the email code.' });
    }
    if (session.trusted) {
        found.push({ id: 'server-token', text: 'Server token', tone: 'info', tip: 'Signed in with the access token of the server, in place of the captcha. Programs and test suites do this.' });
    }
    if (session.legacy) {
        found.push({ id: 'legacy', text: 'Older sign in', tone: 'muted', tip: 'Signed in before this server kept sessions. It got a session when its tokens were renewed.' });
    }
    return found;
}

/** The numbers at the top of the page. */
export function summary(page: IUserSessionsPage | null): ISessionsSummary {
    const active = page?.active || [];
    const inactive = page?.inactive || [];
    return {
        active: active.length,
        people: new Set(active.map(session => session.user)).size,
        attention: active.filter(session => session.newDevice || session.newIp).length,
        inactive: inactive.length,
        idle: inactive.filter(session => session.state === 'idle').length,
    };
}

/** Whether a session still stands : a tab is open with it, or none is but its tokens still work. It can be signed out. */
export function stands(session: Pick<IUserSession, 'state'>): boolean {
    return session.state === 'active' || session.state === 'idle';
}

/** The sessions of the page which still stand : the active ones, then the idle ones. */
export function standing(page: IUserSessionsPage | null): IUserSession[] {
    if (!page) return [];
    return [...(page.active || []), ...(page.inactive || []).filter(stands)];
}

/** How many tabs are open, in words. */
export function tabsText(tabs: number): string {
    const count = tabs || 0;
    return `${count} tab${count === 1 ? '' : 's'}`;
}

/** A session with the texts the column filters of the table look in (PrimeNG filters by a field of the row). */
export type ISessionRow = IUserSession & {
    /** The device column : browser, system, kind of device and the user agent. */
    findDevice: string;
    /** The addresses : where it signed in, where it was last used, and their networks. */
    findIp: string;
};

/** The rows of a tab : the same objects as the page holds (a click is not lost), with the texts of the filters. */
export function rowsOf(sessions: IUserSession[] | null | undefined): ISessionRow[] {
    return (sessions || []).map(session => {
        const row = session as ISessionRow;
        row.findDevice = [deviceText(session), session.device, session.userAgent].filter(Boolean).join(' ');
        row.findIp = [session.ip, session.lastIp, networkText(session.ipNetwork), networkText(session.lastIpNetwork)].filter(Boolean).join(' ');
        return row;
    });
}

/** Whether a filter of the table holds a value : the empty row then says nothing matches. */
export function filtering(filters: Record<string, any> | null | undefined): boolean {
    return Object.values(filters || {}).some(constraint => {
        const list = Array.isArray(constraint) ? constraint : [constraint];
        return list.some(one => one && one.value !== null && one.value !== undefined && String(one.value).trim() !== '');
    });
}

/** Whether the page shows whose sessions they are : the root user and an admin see the ones of other people. */
export function showsPeople(page: IUserSessionsPage | null): boolean {
    return !!page && page.scope !== 'own';
}

/** The people of the filter : the reader first, as the server sends them. */
export function peopleOptions(page: IUserSessionsPage | null): { label: string; value: string }[] {
    const people: IUserSessionPerson[] = page?.people || [];
    return people.map(person => ({
        value: person.id,
        label: `${person.id === page?.me ? 'You' : person.name}${person.userType ? ` · ${roleText(person.userType)}` : ''}${person.sessions ? ` (${person.sessions})` : ''}`,
    }));
}

/** The person of the filter. */
export function personOf(page: IUserSessionsPage | null, id: string): IUserSessionPerson | undefined {
    return (page?.people || []).find(person => person.id === id);
}

/** Whether the reader may end every session of a person : the root user anybody, an admin itself and its developers. */
export function mayEndEveryOne(page: IUserSessionsPage | null, person: IUserSessionPerson | undefined): boolean {
    if (!page || !person) return false;
    return page.scope === 'own' ? person.id === page.me : true;
}

/** The other sessions of the reader which still stand, idle ones too : what « Sign out other sessions » ends. */
export function othersOfMine(page: IUserSessionsPage | null): number {
    if (!page) return 0;
    return standing(page).filter(session => session.user === page.me && !session.current).length;
}
