import type { PageContext } from 'am-ssr';
import { listTickets } from '@/lib/tickets';
import TicketRows from '@/components/TicketRows';

/**
 * The rows of the table alone, for htmx : an endpoint which answers the HTML of a component. It is behind the sign-in
 * as every page of the app (`defaultAccess`) : htmx sends the cookies of the session with its requests.
 */
export async function GET(ctx: PageContext) {
    const { tickets } = await listTickets(ctx, { q: String(ctx.query.q ?? ''), status: String(ctx.query.status ?? '') });
    ctx.setHeader('cache-control', 'no-store');
    return ctx.html(await TicketRows({ tickets }));
}
