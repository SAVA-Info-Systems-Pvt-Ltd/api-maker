import { redirect } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/** Anyone may sign out, signed in or not anymore. */
export const config: PageConfig = { access: 'public' };

/** Signs the visitor out : a POST (with its CSRF token), so a link of another site can not do it. */
export async function POST(ctx: PageContext) {
    await ctx.auth.logout();
    ctx.flash('info', 'You are signed out.');
    redirect('/examples/login', 303);
}
