/**
 * The form of the newsletter : it posts to `/subscribe`, with its CSRF token (added by itself), and says where to come
 * back. It works without any script.
 */
export default function Newsletter({ back }: { back: string }) {
    return (
        <form method="post" action="/subscribe" class="flex w-full max-w-md flex-col gap-3 sm:flex-row">
            <input type="hidden" name="back" value={back} />
            <label class="sr-only" for="newsletter-email">Email</label>
            <input
                id="newsletter-email"
                type="email"
                name="email"
                required
                placeholder="you@company.com"
                autocomplete="email"
                class="min-w-0 flex-auto rounded-full border border-slate-300 px-4 py-2.5 text-slate-900 shadow-sm focus:border-brand-500 focus:outline-none focus:ring-2 focus:ring-brand-500/30"
            />
            <button type="submit" class="rounded-full bg-brand-600 px-5 py-2.5 font-semibold text-white shadow-sm hover:bg-brand-700">Subscribe</button>
        </form>
    );
}
