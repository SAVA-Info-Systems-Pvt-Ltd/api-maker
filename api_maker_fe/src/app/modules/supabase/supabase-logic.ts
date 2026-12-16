import { ISbFunction, ISbMailPage, ISbSms, TSbRoute } from '../../interfaces/shared/models/ISupabase';

/**
 * The Supabase section of a project's account : one tile on the dashboard opens its home, a page of tiles, one per page
 * below. Kept free of Angular so the tests read it in Node.js.
 */
export interface ISbPageDef {
    /** Its key : the last part of its address (`/supabase/<key>`). */
    key: string;
    label: string;
    /** Font Awesome 5 glyph. */
    faIcon: string;
    /** One short sentence : what the page is for. */
    description: string;
    /** The route of the server it reads. */
    route: TSbRoute;
}

export const SB_PAGES: ISbPageDef[] = [
    { key: 'overview', label: 'Overview', faIcon: 'fas fa-tachometer-alt', description: 'Addresses, keys and how the project runs.', route: 'overview' },
    { key: 'auth', label: 'Auth', faIcon: 'fas fa-user-shield', description: 'How people sign in. Your users.', route: 'auth' },
    { key: 'storage', label: 'Storage', faIcon: 'fas fa-archive', description: 'Buckets, files and the S3 protocol.', route: 'storage' },
    { key: 'functions', label: 'Edge Functions', faIcon: 'fas fa-bolt', description: 'Your functions and their addresses.', route: 'functions' },
    { key: 'realtime', label: 'Realtime', faIcon: 'fas fa-broadcast-tower', description: 'Tables that send changes. Live channels.', route: 'realtime' },
    { key: 'secrets', label: 'Secrets', faIcon: 'fas fa-key', description: 'The secrets your code reads. Read only.', route: 'secrets' },
    { key: 'mail', label: 'Mail and SMS', faIcon: 'fas fa-envelope', description: 'Mails and SMS of Auth. Mailpit or your own provider.', route: 'mail' },
    { key: 'import-report', label: 'Import report', faIcon: 'fas fa-file-import', description: 'What the move from Supabase did.', route: 'import-report' },
    { key: 'policies', label: 'Policies', faIcon: 'fas fa-shield-alt', description: 'Row level security of your tables.', route: 'policies' },
    { key: 'webhooks', label: 'Webhooks', faIcon: 'fas fa-link', description: 'Database webhooks and their deliveries.', route: 'webhooks' },
    { key: 'shadow', label: 'Shadow mode', faIcon: 'fas fa-clone', description: 'What differs while Supabase still runs.', route: 'shadow' },
    { key: 'graphql', label: 'GraphQL', faIcon: 'fas fa-project-diagram', description: 'Query your tables with GraphQL.', route: 'graphql' },
    { key: 'queues', label: 'Queues', faIcon: 'fas fa-stream', description: 'Messages for your jobs, kept in the database.', route: 'queues' },
];

/** The page of a key, `undefined` for a key the section has no page for. */
export function sbPage(key: string): ISbPageDef | undefined {
    return SB_PAGES.find((page) => page.key === key);
}

/** A number of bytes as a person reads it : `0 B`, `1.5 KB`, `12 MB`. */
export function bytesText(bytes: number | null | undefined): string {
    const value = Number(bytes) || 0;
    if (value < 1024) return `${value} B`;
    const units = ['KB', 'MB', 'GB', 'TB'];
    let size = value / 1024;
    let unit = 0;
    while (size >= 1024 && unit < units.length - 1) {
        size /= 1024;
        unit += 1;
    }
    return `${size >= 10 ? Math.round(size) : Math.round(size * 10) / 10} ${units[unit]}`;
}

/** A time as a person reads it, in their own zone : `—` for none. */
export function whenText(time: string | null | undefined): string {
    if (!time) return '—';
    const date = new Date(time);
    if (isNaN(date.getTime())) return '—';
    return date.toLocaleString(undefined, { year: 'numeric', month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}

/** A number of seconds as a person reads it : `—` for none, `40 s`, `5 min`, `3 h`, `2 d`. */
export function ageText(seconds: number | null | undefined): string {
    if (seconds === null || seconds === undefined || isNaN(Number(seconds))) return '—';
    const value = Math.max(0, Math.round(Number(seconds)));
    if (value < 60) return `${value} s`;
    if (value < 3600) return `${Math.floor(value / 60)} min`;
    if (value < 86400) return `${Math.floor(value / 3600)} h`;
    return `${Math.floor(value / 86400)} d`;
}

/** What is wrong with a text which should be JSON, empty when nothing is : `object` asks for an object (or nothing). */
export function jsonProblem(text: string, kind: 'any' | 'object' = 'any'): string {
    const trimmed = (text || '').trim();
    if (!trimmed) return '';
    try {
        const value = JSON.parse(trimmed);
        if (kind === 'object' && (value === null || typeof value !== 'object' || Array.isArray(value))) return 'Write a JSON object, like {"id": 1}.';
        return '';
    } catch (error: any) {
        return `This is no JSON : ${error?.message || 'it can not be read'}.`;
    }
}

/** Whether a name is one of a queue : small letters, digits and _, fewer than 48 (as pgmq takes it). */
export function queueNameOk(name: string): boolean {
    return /^[a-z0-9_]{1,47}$/.test(name || '');
}

/** A message of a queue in one line. */
export function messageText(message: any): string {
    return typeof message === 'string' ? message : JSON.stringify(message ?? null);
}

/** The command which writes the function of a provider into the project. */
export function hookCommand(kind: 'mail' | 'sms', provider?: string | null): string {
    const known = ['twilio', 'messagebird', 'vonage', 'textlocal'];
    const named = (provider || '').replace(/_verify$/, '');
    return kind === 'mail'
        ? 'npx api-maker hook new send-email --provider=resend'
        : `npx api-maker hook new send-sms --provider=${known.includes(named) ? named : 'twilio'}`;
}

/** Whether mails go out now, in one sentence. */
export function mailStateSaid(page: ISbMailPage): { ok: boolean; text: string } {
    if (page.sending === 'none') {
        return { ok: false, text: 'Nothing sends the mails of this project. Nobody can confirm an email or reset a password.' };
    }
    if (page.sending === 'catcher') {
        return { ok: true, text: 'Mails stay in Mailpit, below. Nobody receives them.' };
    }
    if (!page.hook || page.hook.problem) return { ok: false, text: page.hook?.problem || 'No function is set yet. Run the command below in your app.' };
    return { ok: true, text: 'Your function sends the mails.' + (page.keepCopy ? ' Mailpit keeps a copy.' : '') };
}

/** Whether the codes of SMS go out now, in one sentence. */
export function smsStateSaid(sms: ISbSms): { ok: boolean; text: string } {
    if (sms.sending === 'hook') {
        return sms.hook?.problem ? { ok: false, text: sms.hook.problem } : { ok: true, text: 'Your function sends the SMS.' };
    }
    if (sms.sending === 'catcher') {
        return { ok: true, text: 'SMS stay in Mailpit, below. Any number signs in. Nobody receives them.' };
    }
    return sms.phoneSignIn
        ? { ok: false, text: 'Nothing sends the SMS of this project. Nobody can sign in by phone.' }
        : { ok: true, text: 'People do not sign in by phone here. Nothing to set.' };
}

/** Whether a function runs, as a person reads it. */
export function functionState(fn: ISbFunction): { label: string; chip: string; tip: string } {
    if (fn.problem) return { label: 'Broken', chip: 'g-chip--warn', tip: 'It did not start the last time.' };
    return fn.running
        ? { label: 'Running', chip: 'g-chip--info', tip: 'It ends by itself after 5 minutes without a call.' }
        : { label: 'Ready', chip: '', tip: 'It starts at its next call.' };
}

/** The kind of an object of the import report as a person reads it : `row_level_security` is `Row level security`. */
export function kindText(object: any): string {
    const kind = String((object && object.kind) || '').replace(/_/g, ' ');
    return kind ? kind[0].toUpperCase() + kind.slice(1) : '';
}
