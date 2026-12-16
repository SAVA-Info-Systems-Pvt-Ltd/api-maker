import type { PageContext } from 'am-ssr';

/**
 * Runs before every page and endpoint of this folder and of the folders below it. Return an answer to stop there
 * (`ctx.redirect(...)`, `ctx.json(...)`), nothing to go on.
 */
export default async function middleware(ctx: PageContext) {
    // A header on every answer of the folder.
    ctx.setHeader('x-frame-options', 'DENY');
    // Only the group admin past this point : the same as `access: { groups: ['admin'] }` in a layout, with code.
    // if (!ctx.auth.hasGroup('admin')) ctx.forbidden();
}
