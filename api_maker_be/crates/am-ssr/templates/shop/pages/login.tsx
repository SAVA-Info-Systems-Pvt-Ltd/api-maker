import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

export const config: PageConfig = { title: 'Sign in', index: false };

/** Where to go after : a path of the website only, never another site (`?next=//evil.example` goes home). */
function nextOf(ctx: PageContext): string {
    const next = String(ctx.form.next ?? ctx.query.next ?? '/account');
    return next.startsWith('/') && !next.startsWith('//') && !next.startsWith('/\\') ? next : '/account';
}

export function loader(ctx: PageContext) {
    // A customer who is signed in already goes on.
    if (ctx.user) redirect(nextOf(ctx));
    return { next: nextOf(ctx) };
}

/**
 * Signs the customer in with the auth provider `customers` : the server checks the email and the password as the
 * APIs check them, and keeps the token in the session of the visitor (a sealed cookie, `HttpOnly`).
 */
export async function action(ctx: PageContext) {
    const email = String(ctx.form.email ?? '').trim().toLowerCase();
    const password = String(ctx.form.password ?? '');
    if (!email || !password) {
        ctx.status(422);
        return { email, error: 'Your email and your password, please.' };
    }
    try {
        await ctx.auth.login({ provider: 'customers', username: email, password });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) {
            ctx.status(error.status === 401 ? 401 : 400);
            // The same words for an unknown email and a wrong password : the page does not tell which emails exist.
            return { email, error: error.status === 401 ? 'The email or the password is wrong.' : error.message };
        }
        throw error;
    }
    ctx.flash('success', 'Welcome back.');
    redirect(nextOf(ctx), 303);
}

export default function Login({ data, actionData }: PageProps<typeof loader, { email: string; error: string }>) {
    return (
        <div class="container" style={{ maxWidth: '28rem' }}>
            <h1 class="h3 mb-4 text-center">Sign in</h1>
            {actionData?.error && <div class="alert alert-danger" role="alert">{actionData.error}</div>}
            <form method="post" class="card card-body gap-3">
                <input type="hidden" name="next" value={data?.next ?? '/account'} />
                <div>
                    <label class="form-label" for="email">Email</label>
                    <input class="form-control" type="email" id="email" name="email" value={actionData?.email ?? ''} autocomplete="username" required autofocus />
                </div>
                <div>
                    <label class="form-label" for="password">Password</label>
                    <input class="form-control" type="password" id="password" name="password" autocomplete="current-password" required />
                </div>
                <button class="btn btn-primary" type="submit">Sign in</button>
            </form>
            <p class="text-center mt-3">
                New here ? <a href={'/register?next=' + encodeURIComponent(data?.next ?? '/account')}>Create an account</a>
            </p>
        </div>
    );
}
