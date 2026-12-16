import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

/** The one page open to everyone : `defaultAccess` of site.config.ts is 'authenticated'. */
export const config: PageConfig = { title: 'Sign in', access: 'public' };

function nextOf(ctx: PageContext): string {
    const next = String(ctx.form.next ?? ctx.query.next ?? '/');
    return next.startsWith('/') && !next.startsWith('//') && !next.startsWith('/\\') ? next : '/';
}

export function loader(ctx: PageContext) {
    if (ctx.user) redirect(nextOf(ctx));
    return { next: nextOf(ctx) };
}

export async function action(ctx: PageContext) {
    const email = String(ctx.form.email ?? '').trim().toLowerCase();
    try {
        await ctx.auth.login({ provider: 'staff', username: email, password: String(ctx.form.password ?? '') });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) {
            ctx.status(error.status === 401 ? 401 : 400);
            return { email, error: error.status === 401 ? 'The email or the password is wrong.' : `The auth provider "staff" answered : ${error.message}` };
        }
        throw error;
    }
    redirect(nextOf(ctx), 303);
}

export default function Login({ data, actionData, ctx }: PageProps<typeof loader, { email: string; error: string }>) {
    return (
        <div class="card shadow-sm" style={{ width: '100%', maxWidth: '24rem' }}>
            <div class="card-body p-4">
                <div class="text-center mb-4">
                    <i class="bi bi-life-preserver text-primary fs-1" aria-hidden="true"></i>
                    <h1 class="h4 mt-2">{ctx.site.title}</h1>
                    <p class="text-body-secondary small mb-0">Sign in with your team account</p>
                </div>
                {actionData?.error && <div class="alert alert-danger small" role="alert">{actionData.error}</div>}
                <form method="post" class="d-grid gap-3">
                    <input type="hidden" name="next" value={data?.next ?? '/'} />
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
            </div>
        </div>
    );
}
