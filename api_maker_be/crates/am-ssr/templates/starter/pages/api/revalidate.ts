import { redirect } from 'am-ssr';
import type { PageContext } from 'am-ssr';

const TAGS = ['clock'];

/**
 * Drops the kept pages of a tag (`config.cache.tags`), then goes back. A `POST` : the server checked the CSRF token of
 * the form before this runs. Only the tags this endpoint knows are taken : a visitor never names what it drops.
 */
export async function POST(ctx: PageContext) {
    const tag = String(ctx.form.tag ?? '');
    if (!TAGS.includes(tag)) ctx.error(400, 'No such tag.');
    await ctx.revalidate(tag);
    ctx.flash('success', `The pages of the tag “${tag}” were dropped.`);
    // `back` is a path of the website : a redirect never sends a visitor to another site unless it says `external`.
    const back = String(ctx.form.back ?? '/');
    redirect(back.startsWith('/') ? back : '/', 303);
}
