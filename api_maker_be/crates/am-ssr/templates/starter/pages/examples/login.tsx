import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

/**
 * The auth provider the visitors sign in with : a token generator of the account, on a table of users. `auth.providers`
 * of `site.config.ts` names it too : `ctx.auth.login` takes no provider the website does not list.
 */
const PROVIDER = 'customers';

/** `auth.loginPath` of `site.config.ts` : a page which asks for a signed-in visitor sends the others here. */
export const config: PageConfig = { title: 'Sign in', access: 'public', index: false };

/** Where to go after : a path of the website only, never another site (`?next=//evil.example` goes to the private page). */
function nextOf(ctx: PageContext): string {
    const next = String(ctx.form.next ?? ctx.query.next ?? '/examples/private');
    return next.startsWith('/') && !next.startsWith('//') && !next.startsWith('/\\') ? next : '/examples/private';
}

export function loader(ctx: PageContext) {
    // A visitor who is signed in already goes on.
    if (ctx.user) redirect(nextOf(ctx));
    return { next: nextOf(ctx) };
}

/**
 * Signs the visitor in : the server checks the user name and the password as the APIs of the account check them, and
 * keeps the token in the session of the visitor (a sealed cookie, `HttpOnly`). The token never reaches the browser.
 */
export async function action(ctx: PageContext) {
    const email = String(ctx.form.email ?? '').trim().toLowerCase();
    const password = String(ctx.form.password ?? '');
    if (!email || !password) {
        ctx.status(422);
        return { email, error: 'Your email and your password, please.' };
    }
    try {
        await ctx.auth.login({ provider: PROVIDER, username: email, password });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) {
            ctx.status(error.status === 401 ? 401 : 400);
            // The same words for an unknown email and a wrong password : the page does not tell which emails exist.
            return { email, error: error.status === 401 ? 'The email or the password is wrong.' : error.message };
        }
        throw error;
    }
    ctx.flash('success', 'You are signed in.');
    redirect(nextOf(ctx), 303);
}

export default function Login({ data, actionData }: PageProps<typeof loader, { email: string; error: string }>) {
    return (
        <div class="narrow">
            <h1>Sign in</h1>
            <p class="lead">
                With the auth provider <code>{PROVIDER}</code> of the account. Then open <a href="/examples/private">the private page</a> or{' '}
                <a href="/examples/database/new">add a contact</a>.
            </p>
            {actionData?.error && (
                <div class="flash flash-error" role="alert">
                    {actionData.error}
                </div>
            )}
            <form method="post" class="form" novalidate>
                <input type="hidden" name="next" value={data?.next ?? '/examples/private'} />
                <label>
                    Email
                    <input type="email" name="email" value={actionData?.email ?? ''} autocomplete="username" required autofocus />
                </label>
                <label>
                    Password
                    <input type="password" name="password" autocomplete="current-password" required />
                </label>
                <div class="actions">
                    <button type="submit">Sign in</button>
                </div>
            </form>
            <p class="note">
                No auth provider yet ? Make a token generator named <code>{PROVIDER}</code> on a table of users (an email and a password
                column), and add a user to that table : <code>README.md</code> says how.
            </p>
        </div>
    );
}
