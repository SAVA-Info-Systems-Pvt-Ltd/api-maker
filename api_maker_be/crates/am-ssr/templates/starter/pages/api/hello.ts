import { json } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/**
 * An endpoint : a `.ts` file of `pages/` whose functions are named after the methods they answer. What a function
 * returns is the answer : an object is JSON, a text is text, `json(data, { status })` says the status.
 */
export const config: PageConfig = {
    // An endpoint which browsers of the website call : the CSRF token is asked for a POST (`x-csrf-token`). Say
    // `csrf: false` for an API other servers call (a webhook), and check its own secret instead.
    csrf: true,
};

export function GET(ctx: PageContext) {
    const name = String(ctx.query.name ?? 'world').slice(0, 50);
    return { message: `Hello, ${name}!`, site: ctx.site.name, at: new Date().toISOString() };
}

export async function POST(ctx: PageContext) {
    const body = ctx.body && typeof ctx.body === 'object' ? ctx.body : {};
    if (typeof body.text !== 'string' || body.text.length === 0) {
        return json({ success: false, message: '`text` is a text.' }, { status: 400 });
    }
    return json({ success: true, echo: body.text.slice(0, 500), length: body.text.length }, { status: 201 });
}
