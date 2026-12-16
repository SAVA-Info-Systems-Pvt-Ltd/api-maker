import { redirect } from 'am-ssr';
import type { PageContext } from 'am-ssr';

/** Signs the visitor out (its session is emptied), then goes home. A POST : a link can not sign someone out. */
export async function POST(ctx: PageContext) {
    await ctx.auth.logout();
    ctx.flash('info', 'You are signed out.');
    redirect('/', 303);
}
