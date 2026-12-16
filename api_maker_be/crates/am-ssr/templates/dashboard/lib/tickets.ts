import { HttpError, paginate } from 'am-ssr';
import type { PageContext, Pagination } from 'am-ssr';
import sample from '@/data/tickets.json';

/**
 * Where the tickets are. Off, the pages read the sample of `data/tickets.json` and a save says what is missing ; on,
 * they read and write the table through `ctx.db`, which reaches what `site.config.ts` lists only.
 */
export const USE_DATABASE = false as boolean;
const TABLE = { instance: 'mongodb', database: 'helpdesk', table: 'tickets' };

export const STATUSES = ['open', 'pending', 'solved', 'closed'] as const;
export const PRIORITIES = ['low', 'normal', 'high', 'urgent'] as const;
export type Status = (typeof STATUSES)[number];
export type Priority = (typeof PRIORITIES)[number];

export interface Ticket {
    _id: string;
    subject: string;
    status: Status;
    priority: Priority;
    assignee: string;
    requester: string;
    body: string;
    createdAt: string;
    updatedAt: string;
}

/** What a form may change of a ticket : these fields, checked, and nothing else a visitor sends. */
export type TicketInput = Pick<Ticket, 'subject' | 'status' | 'priority' | 'assignee' | 'requester' | 'body'>;

function literal(text: string): string {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** The tickets of a page of the list : words of the subject or of the requester, a status, the latest first. */
export async function listTickets(ctx: PageContext, options: { q?: string; status?: string; page?: string; perPage?: number }): Promise<{ tickets: Ticket[]; pages: Pagination }> {
    const status = STATUSES.includes(options.status as Status) ? options.status : '';
    const q = (options.q ?? '').trim().slice(0, 80);
    const perPage = options.perPage ?? 10;
    if (USE_DATABASE) {
        const find: Record<string, unknown> = {};
        if (status) find.status = status;
        if (q) find.$or = [{ subject: { $regex: literal(q), $options: 'i' } }, { requester: { $regex: literal(q), $options: 'i' } }];
        const total = await ctx.db.count({ ...TABLE, find });
        const pages = paginate({ page: options.page ?? '1', perPage, total });
        const tickets = await ctx.db.query<Ticket>({ ...TABLE, find, sort: { createdAt: -1 }, skip: pages.skip, limit: pages.limit });
        return { tickets, pages };
    }
    const words = q.toLowerCase();
    const found = (sample as Ticket[]).filter(
        (ticket) => (!status || ticket.status === status) && (!words || ticket.subject.toLowerCase().includes(words) || ticket.requester.includes(words)),
    );
    const pages = paginate({ page: options.page ?? '1', perPage, total: found.length });
    return { tickets: found.slice(pages.skip, pages.skip + pages.limit), pages };
}

export async function ticketOf(ctx: PageContext, id: string): Promise<Ticket | undefined> {
    if (!USE_DATABASE) return (sample as Ticket[]).find((ticket) => ticket._id === id);
    try {
        return await ctx.db.getById<Ticket>({ ...TABLE, id });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) return undefined;
        throw error;
    }
}

/** Every ticket, for the numbers : the sample, or the last 1,000 of the table. */
async function allTickets(ctx: PageContext): Promise<Ticket[]> {
    if (!USE_DATABASE) return sample as Ticket[];
    return ctx.db.query<Ticket>({ ...TABLE, find: {}, sort: { createdAt: -1 }, limit: 1000, select: 'status priority assignee createdAt' });
}

/** The numbers of the dashboard : by status, by priority, by person, and by day over the last 14 days. */
export async function stats(ctx: PageContext) {
    const tickets = await allTickets(ctx);
    const count = <K extends string>(keys: readonly K[], of: (ticket: Ticket) => string) =>
        Object.fromEntries(keys.map((key) => [key, tickets.filter((ticket) => of(ticket) === key).length])) as Record<K, number>;
    const people = [...new Set(tickets.map((ticket) => ticket.assignee))].sort();
    // The 14 days which end with the latest ticket : the sample is from the past.
    const latest = tickets.reduce((max, ticket) => (ticket.createdAt > max ? ticket.createdAt : max), '');
    const end = latest ? new Date(latest) : new Date();
    const days: { day: string; count: number }[] = [];
    for (let back = 13; back >= 0; back--) {
        const day = new Date(Date.UTC(end.getUTCFullYear(), end.getUTCMonth(), end.getUTCDate() - back)).toISOString().slice(0, 10);
        days.push({ day, count: tickets.filter((ticket) => ticket.createdAt.slice(0, 10) === day).length });
    }
    return {
        total: tickets.length,
        byStatus: count(STATUSES, (ticket) => ticket.status),
        byPriority: count(PRIORITIES, (ticket) => ticket.priority),
        byPerson: Object.fromEntries(people.map((person) => [person, tickets.filter((ticket) => ticket.assignee === person && ticket.status !== 'closed').length])),
        days,
    };
}

/** The fields of a form, checked : the values, and what is wrong with them. */
export function checked(form: Record<string, unknown>): { input: TicketInput; errors: Record<string, string> } {
    const text = (name: string, most: number) => String(form[name] ?? '').trim().slice(0, most);
    const input: TicketInput = {
        subject: text('subject', 140),
        status: (STATUSES.includes(text('status', 20) as Status) ? text('status', 20) : 'open') as Status,
        priority: (PRIORITIES.includes(text('priority', 20) as Priority) ? text('priority', 20) : 'normal') as Priority,
        assignee: text('assignee', 120),
        requester: text('requester', 120),
        body: text('body', 5000),
    };
    const errors: Record<string, string> = {};
    if (input.subject.length < 4) errors.subject = 'A subject of 4 characters at least.';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(input.requester)) errors.requester = 'The email of the requester.';
    return { input, errors };
}

function needsTheDatabase() {
    if (!USE_DATABASE) throw new HttpError(503, 'The sample tickets are read only : connect the table (README.md) to save.');
}

export async function createTicket(ctx: PageContext, input: TicketInput): Promise<Ticket> {
    needsTheDatabase();
    const now = new Date().toISOString();
    const saved = await ctx.db.saveSingleOrMultiple({ ...TABLE, saveData: { ...input, createdAt: now, updatedAt: now } });
    return Array.isArray(saved) ? saved[0] : saved;
}

export async function updateTicket(ctx: PageContext, id: string, input: TicketInput): Promise<void> {
    needsTheDatabase();
    await ctx.db.updateById({ ...TABLE, id, updateData: { ...input, updatedAt: new Date().toISOString() } });
}

/** Removes a ticket : for the group admin, whatever page asks. */
export async function removeTicket(ctx: PageContext, id: string): Promise<void> {
    if (!ctx.auth.hasGroup('admin')) ctx.forbidden('Removing a ticket is for the group admin.');
    needsTheDatabase();
    await ctx.db.removeById({ ...TABLE, id });
}
