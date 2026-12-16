import { HttpError } from 'am-ssr';
import type { PageContext } from 'am-ssr';

const TABLE = { instance: 'mongodb', database: 'marketing', table: 'subscribers' };

/** What happened to an address : kept, kept already, or not kept because the table is not there yet. */
export type Outcome = 'kept' | 'known' | 'not-connected';

/**
 * Keeps an address of the newsletter. The rule of the table (`allow: ['create']`) lets the website add rows only : a
 * page can not read the list of the addresses, whatever its code asks.
 */
export async function subscribe(ctx: PageContext, email: string): Promise<Outcome> {
    try {
        await ctx.db.saveSingleOrMultiple({ ...TABLE, saveData: { email, createdAt: new Date().toISOString(), source: ctx.path } });
        return 'kept';
    } catch (error) {
        if (!(error instanceof HttpError)) throw error;
        // A unique index on `email` refuses an address kept already.
        if (error.status === 400 && /duplicate|unique|exists/i.test(error.message)) return 'known';
        // The table is not there (or not listed) yet : the page says so in the preview, and thanks the visitor.
        if (error.status < 500) {
            ctx.log('The newsletter is not connected :', error.message);
            return 'not-connected';
        }
        throw error;
    }
}
