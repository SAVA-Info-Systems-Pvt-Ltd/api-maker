import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { register } from '@/lib/shop';

export const config: PageConfig = { title: 'Create an account', index: false };

interface Sent {
    values: { fullName: string; email: string };
    errors: Record<string, string>;
}

function nextOf(ctx: PageContext): string {
    const next = String(ctx.form.next ?? ctx.query.next ?? '/account');
    return next.startsWith('/') && !next.startsWith('//') && !next.startsWith('/\\') ? next : '/account';
}

export function loader(ctx: PageContext) {
    if (ctx.user) redirect(nextOf(ctx));
    return { next: nextOf(ctx) };
}

/**
 * A new customer : a row of `customers`, which the website may create and never change (`allow: ['create']` in
 * site.config.ts), in the group `customer` whatever was sent (`set`). The column `password` hashes it.
 */
export async function action(ctx: PageContext): Promise<Sent> {
    const values = { fullName: String(ctx.form.fullName ?? '').trim().slice(0, 80), email: String(ctx.form.email ?? '').trim().toLowerCase().slice(0, 120) };
    const password = String(ctx.form.password ?? '');
    const errors: Record<string, string> = {};
    if (!values.fullName) errors.fullName = 'Your name, please.';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(values.email)) errors.email = 'An email address, like ann@example.com.';
    if (password.length < 10) errors.password = 'At least 10 characters.';
    if (Object.keys(errors).length === 0) {
        try {
            await register(ctx, { ...values, password });
            ctx.flash('success', `Welcome, ${values.fullName}.`);
            redirect(nextOf(ctx), 303);
        } catch (error) {
            if (!(error instanceof HttpError) || (error.status >= 500 && error.status !== 503)) throw error;
            // A unique index on `email` refuses a second account of the same address.
            errors.form = error.status === 400 && /duplicate|unique|exists/i.test(error.message) ? 'An account of this email exists : sign in.' : error.message;
        }
    }
    ctx.status(422);
    return { values, errors };
}

export default function Register({ data, actionData }: PageProps<typeof loader, Sent>) {
    const values = actionData?.values ?? { fullName: '', email: '' };
    const errors = actionData?.errors ?? {};
    const invalid = (name: string) => ({ 'form-control': true, 'is-invalid': Boolean(errors[name]) });
    return (
        <div class="container" style={{ maxWidth: '28rem' }}>
            <h1 class="h3 mb-4 text-center">Create an account</h1>
            {errors.form && <div class="alert alert-danger" role="alert">{errors.form}</div>}
            <form method="post" class="card card-body gap-3" novalidate>
                <input type="hidden" name="next" value={data?.next ?? '/account'} />
                <div>
                    <label class="form-label" for="fullName">Full name</label>
                    <input class={invalid('fullName')} id="fullName" name="fullName" value={values.fullName} autocomplete="name" required />
                    {errors.fullName && <div class="invalid-feedback">{errors.fullName}</div>}
                </div>
                <div>
                    <label class="form-label" for="email">Email</label>
                    <input class={invalid('email')} type="email" id="email" name="email" value={values.email} autocomplete="email" required />
                    {errors.email && <div class="invalid-feedback">{errors.email}</div>}
                </div>
                <div>
                    <label class="form-label" for="password">Password</label>
                    <input class={invalid('password')} type="password" id="password" name="password" autocomplete="new-password" minlength={10} required />
                    {errors.password && <div class="invalid-feedback">{errors.password}</div>}
                </div>
                <button class="btn btn-primary" type="submit">Create the account</button>
            </form>
            <p class="text-center mt-3">
                Have an account ? <a href="/login">Sign in</a>
            </p>
        </div>
    );
}
