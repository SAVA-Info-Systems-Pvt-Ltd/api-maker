import { redirect } from 'am-ssr';
import type { PageContext } from 'am-ssr';

/** Signs the customer out : a POST (with its CSRF token), so a link of another site can not do it. */
export async function POST(ctx: PageContext) {
    await ctx.auth.logout();
    ctx.flash('info', 'You are signed out.');
    redirect('/', 303);
}
