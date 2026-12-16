import type { PageConfig, PageContext, PageProps } from 'am-ssr';

export const config: PageConfig = {
    title: 'Cookies',
    description: 'A preference of the visitor kept in a cookie.',
};

const CURRENCIES = ['USD', 'EUR', 'INR', 'GBP'];

/**
 * `ctx.cookies` : the cookies of the website. A cookie a page sets is `HttpOnly`, `SameSite=Lax` and `Secure` over
 * HTTPS unless it says otherwise, for the path of the website. Its value is a text : encode what can hold `;` or `,`.
 * The cookies of the server itself (the session, the CSRF secret) are never seen by a page.
 */
export function loader(ctx: PageContext) {
    const currency = ctx.cookies.get('currency');
    return { currency: currency && CURRENCIES.includes(currency) ? currency : 'USD', name: decoded(ctx.cookies.get('visitor_name')) };
}

/** A value a visitor's browser sent can be anything : one which does not decode is none. */
function decoded(text: string | undefined) {
    try {
        return decodeURIComponent(text ?? '');
    } catch {
        return '';
    }
}

export async function action(ctx: PageContext) {
    if (ctx.form.forget) {
        ctx.cookies.delete('currency');
        ctx.cookies.delete('visitor_name');
        ctx.flash('info', 'Forgotten.');
    } else {
        const currency = String(ctx.form.currency ?? '');
        if (CURRENCIES.includes(currency)) ctx.cookies.set('currency', currency, { maxAge: 365 * 86400 });
        const name = String(ctx.form.name ?? '').trim().slice(0, 40);
        if (name) ctx.cookies.set('visitor_name', encodeURIComponent(name), { maxAge: 365 * 86400 });
        ctx.flash('success', 'Saved in cookies of this website.');
    }
    ctx.redirect('/examples/cookies', 303);
}

export default function Cookies({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>{data.name ? `Hello again, ${data.name}` : 'Cookies'}</h1>
            <p class="lead">Prices are shown in {data.currency}.</p>
            <form method="post" class="form">
                <label>
                    Your name
                    <input name="name" value={data.name} maxlength={40} />
                </label>
                <label>
                    Currency
                    <select name="currency">
                        {CURRENCIES.map((currency) => (
                            <option value={currency} selected={currency === data.currency}>{currency}</option>
                        ))}
                    </select>
                </label>
                <div class="actions">
                    <button type="submit">Save</button>
                    <button type="submit" name="forget" value="1" class="button-ghost">Forget me</button>
                </div>
            </form>
        </>
    );
}
