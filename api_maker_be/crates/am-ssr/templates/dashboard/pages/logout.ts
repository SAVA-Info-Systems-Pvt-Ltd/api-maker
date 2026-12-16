import { redirect } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/** Anyone may sign out, signed in or not anymore. */
export const config: PageConfig = { access: 'public' };

export async function POST(ctx: PageContext) {
    await ctx.auth.logout();
    redirect('/login', 303);
}
