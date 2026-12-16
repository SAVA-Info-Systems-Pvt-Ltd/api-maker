import type { PageConfig, PageContext } from 'am-ssr';
import { stats } from '@/lib/tickets';

/**
 * `GET /api/stats` : the numbers as JSON, for a person of the team (the sign-in of the app : its session cookie).
 * For another server, an endpoint would check a secret of its own and say `access: 'public'`, `csrf: false`.
 */
export const config: PageConfig = { cache: { maxAge: 30, scope: 'user', tags: ['tickets'] } };

export async function GET(ctx: PageContext) {
    return stats(ctx);
}
