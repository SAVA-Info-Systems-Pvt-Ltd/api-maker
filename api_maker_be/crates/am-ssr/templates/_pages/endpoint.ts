import { json } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/**
 * An endpoint : functions named after the methods they answer (`GET`, `POST`, `PUT`, `PATCH`, `DELETE`, or `ALL`).
 * An object returned is JSON ; `json(data, { status })` says the status ; `ctx.text()` and `ctx.html()` the others.
 */
export const config: PageConfig = {
    // `false` for an API other servers call (a webhook) : no CSRF token is asked, check a secret of your own.
    csrf: true,
};

export function GET(ctx: PageContext) {
    return { hello: String(ctx.query.name ?? 'world').slice(0, 50) };
}

export async function POST(ctx: PageContext) {
    const body = ctx.body && typeof ctx.body === 'object' ? ctx.body : {};
    if (typeof body.name !== 'string') return json({ message: '`name` is a text.' }, { status: 400 });
    return json({ created: body.name }, { status: 201 });
}
