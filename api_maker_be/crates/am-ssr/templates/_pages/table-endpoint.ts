import { json } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/**
 * The records of a table, for the scripts of the website. List the table in site.config.ts : `data.read` for GET,
 * `data.write` for POST, with the rule of the rows of each visitor :
 *   write: [{ table: 'mongodb/shop/notes', where: { owner: '$user._id' }, requireUser: true }]
 * The rule is added to every query and every saved row : a visitor reaches its own notes, whatever it sends.
 */
const TABLE = { instance: 'mongodb', database: 'shop', table: 'notes' };

export const config: PageConfig = { access: 'authenticated' };

export async function GET(ctx: PageContext) {
    const limit = Math.min(Math.max(Number(ctx.query.limit ?? 20) || 20, 1), 100);
    return ctx.db.query({ ...TABLE, find: {}, sort: { createdAt: -1 }, limit });
}

export async function POST(ctx: PageContext) {
    const text = typeof ctx.body?.text === 'string' ? ctx.body.text.trim() : '';
    if (!text || text.length > 2000) return json({ message: '`text` is 1 to 2000 characters.' }, { status: 400 });
    // Only the fields the endpoint names are saved : never a body as it came.
    const saved = await ctx.db.saveSingleOrMultiple({ ...TABLE, saveData: { text, createdAt: new Date() } });
    return json(saved, { status: 201 });
}
