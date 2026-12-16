import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

/**
 * Signs a visitor in with an auth provider of the account (a token generator) : its token is kept in the session of
 * the visitor, a cookie sealed by the server (`HttpOnly`). The provider is listed in `auth.providers` of
 * site.config.ts, and `auth.loginPath: '/login'` sends here the visitors a private page refuses.
 */
const PROVIDER = 'customers';

export const config: PageConfig = { title: 'Sign in', index: false };

/** Where to go after : a path of the website only (`?next=/account`), never another site. */
function nextOf(ctx: PageContext) {
    const next = String(ctx.query.next ?? ctx.form.next ?? '/');
    return next.startsWith('/') && !next.startsWith('//') ? next : '/';
}

export function loader(ctx: PageContext) {
    if (ctx.user) redirect(nextOf(ctx));
    return { next: nextOf(ctx) };
}

export async function action(ctx: PageContext) {
    const email = String(ctx.form.email ?? '').trim();
    try {
        await ctx.auth.login({ provider: PROVIDER, username: email, password: String(ctx.form.password ?? '') });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) {
            ctx.status(401);
            return { email, error: 'The email or the password is wrong.' };
        }
        throw error;
    }
    redirect(nextOf(ctx), 303);
}

export default function Login({ data, actionData }: PageProps<typeof loader, { email: string; error: string }>) {
    return (
        <section>
            <h1>Sign in</h1>
            {actionData?.error && <p class="error" role="alert">{actionData.error}</p>}
            <form method="post">
                <input type="hidden" name="next" value={data?.next ?? '/'} />
                <label>
                    Email <input type="email" name="email" value={actionData?.email ?? ''} autocomplete="username" required />
                </label>
                <label>
                    Password <input type="password" name="password" autocomplete="current-password" required />
                </label>
                <button type="submit">Sign in</button>
            </form>
        </section>
    );
}
