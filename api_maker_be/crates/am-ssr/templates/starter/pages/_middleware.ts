import type { PageContext } from 'am-ssr';

/**
 * Runs before every page and endpoint of its folder and of the folders below it (a `_middleware.ts` of a folder runs
 * after the ones of the folders above it). Return an answer (`ctx.redirect`, `ctx.json`...) to stop there ; return
 * nothing to go on to the page.
 */
export default async function middleware(ctx: PageContext) {
    // A header on every answer.
    ctx.setHeader('x-site', ctx.site.name);

    // An old address, sent to its new place (the redirects of `site.config.ts` do the same without code).
    if (ctx.path === '/start') {
        ctx.redirect('/examples', 301);
    }
}
