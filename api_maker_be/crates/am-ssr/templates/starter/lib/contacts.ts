import { HttpError } from 'am-ssr';
import { check, type Errors } from '@/lib/validate';

/**
 * The table of the examples of the database : `/examples/database` reads it in a grid, `/examples/database/new` adds
 * rows to it, `/examples/private` reads the rows the visitor added. `ctx.db` reaches it because `site.config.ts` lists
 * it as `'mongodb/starter/contacts'` (`data.read`, `data.write`) : a table of another name is changed in both places.
 */
export const CONTACTS = { instance: 'mongodb', database: 'starter', table: 'contacts' };

/** The table as `site.config.ts` names it. */
export const CONTACTS_NAME = `${CONTACTS.instance}/${CONTACTS.database}/${CONTACTS.table}`;

export interface Contact {
    _id: string;
    name: string;
    email: string;
    company: string;
    city: string;
    /** The id of the visitor who added it : the rule of `data.write` writes it, whatever the form sent. */
    createdBy?: string;
    createdAt: string;
}

/** What the form may write of a contact : these fields, checked, and nothing else a visitor sends. */
export type ContactInput = Pick<Contact, 'name' | 'email' | 'company' | 'city'>;

/** The columns of the grid, which a visitor may sort by : a value of the address is one of them, never a column as it came. */
export const COLUMNS = [
    { key: 'name', label: 'Name' },
    { key: 'email', label: 'Email' },
    { key: 'company', label: 'Company' },
    { key: 'city', label: 'City' },
    { key: 'createdAt', label: 'Added' },
] as const;

export type Column = (typeof COLUMNS)[number]['key'];

/** A text of a visitor inside a regular expression, as letters : `a.b` finds `a.b`, not `axb`. */
export function literal(text: string): string {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** The fields of the form, checked on the server : the values, and what is wrong with them. */
export function checked(form: Record<string, unknown>): { input: ContactInput; errors: Errors } {
    const text = (name: string) => String(form[name] ?? '').trim();
    const input: ContactInput = { name: text('name'), email: text('email').toLowerCase(), company: text('company'), city: text('city') };
    const errors = check(input, {
        name: { required: true, min: 2, max: 80 },
        email: { required: true, max: 120, email: true },
        company: { max: 80 },
        city: { max: 60 },
    });
    return { input, errors };
}

/** What the server refused, for the page to say : a table the website does not list (403), one which is not there... */
export interface Refusal {
    status: number;
    message: string;
}

export function refusalOf(error: unknown): Refusal {
    return { status: error instanceof HttpError ? error.status : 500, message: String((error as Error)?.message ?? error) };
}
