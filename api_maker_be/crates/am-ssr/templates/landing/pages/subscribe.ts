import { redirect } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';
import { subscribe } from '@/lib/newsletter';

/** What the forms of the newsletter post to. Never kept : it changes something. */
export const config: PageConfig = { cache: { scope: 'none' } };

export async function POST(ctx: PageContext) {
    const email = String(ctx.form.email ?? '').trim().toLowerCase().slice(0, 200);
    // Back to the page of the form : a path of the website only.
    const back = String(ctx.form.back ?? '/');
    const to = back.startsWith('/') && !back.startsWith('//') ? back : '/';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
        ctx.flash('warning', 'That does not look like an email address.');
        redirect(to, 303);
    }
    const outcome = await subscribe(ctx, email);
    if (outcome === 'not-connected' && ctx.dev) {
        ctx.flash('warning', 'The address was not kept : the table of the newsletter is not there yet (README.md).');
    } else {
        ctx.flash('success', outcome === 'known' ? 'You are subscribed already. Thank you !' : 'Thank you ! See you in your inbox.');
    }
    redirect(to, 303);
}
