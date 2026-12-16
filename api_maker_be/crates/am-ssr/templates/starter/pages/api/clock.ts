import type { PageContext } from 'am-ssr';
import Clock from '@/components/Clock';

/** The HTML of a component, without the layout : what `/examples/partials` swaps in. */
export async function GET(ctx: PageContext) {
    ctx.setHeader('cache-control', 'no-store');
    return ctx.html(await Clock({ now: new Date() }));
}
