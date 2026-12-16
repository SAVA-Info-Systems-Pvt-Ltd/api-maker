import type { PageContext } from 'am-ssr';
import { formatDate } from 'am-ssr';

/**
 * The HTML of a piece of a page, without the layout : for htmx (`<div hx-get="/partials/item" hx-trigger="every 5s">`)
 * or a script. `ctx.html()` sends HTML : the values in it are escaped by the JSX of a component, or by `escape()`.
 * Import a component (`import Item from '@/components/Item'`) and send `ctx.html(await Item({ ... }))`.
 */
export async function GET(ctx: PageContext) {
    ctx.setHeader('cache-control', 'no-store');
    return ctx.html(`<p>Updated at ${formatDate(new Date(), 'HH:mm:ss')} UTC</p>`);
}
