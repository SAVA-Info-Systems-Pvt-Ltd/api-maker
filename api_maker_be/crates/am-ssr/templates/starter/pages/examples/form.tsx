import { redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { check, type Errors } from '@/lib/validate';

export const config: PageConfig = {
    title: 'Form',
    description: 'A form, the action which takes it, its checks and the message after it.',
};

/**
 * What a `<form method="post">` of this page sends : `ctx.form` holds its fields. The server checked its CSRF token
 * before this runs (the form got the token by itself). Return what the page shows again (the errors, what was
 * written), or redirect : after a post which worked, a redirect (303) keeps a reload from sending it twice.
 */
export async function action(ctx: PageContext) {
    const form = { name: String(ctx.form.name ?? '').trim(), email: String(ctx.form.email ?? '').trim(), topic: String(ctx.form.topic ?? ''), message: String(ctx.form.message ?? '').trim() };
    const errors = check(form, {
        name: { required: true, max: 80 },
        email: { required: true, email: true },
        topic: { oneOf: ['question', 'feedback', 'bug'] },
        message: { required: true, min: 10, max: 2000 },
    });
    if (Object.keys(errors).length > 0) {
        ctx.status(422);
        return { form, errors };
    }
    // Here the message would be saved : `await ctx.db.saveSingleOrMultiple({ ..., saveData: form })` for a table
    // `data.write` of site.config.ts lists (/examples/database/new saves its rows so), or sent to a custom API with
    // `ctx.api.customApi('/contact', ...)`.
    ctx.log('A message from', form.email, 'about', form.topic);
    // Shown once, on the next page the visitor opens.
    ctx.flash('success', `Thanks ${form.name}, your message was sent.`);
    redirect('/examples/form', 303);
}

export default function FormExample({ actionData }: PageProps<undefined, { form: Record<string, string>; errors: Errors }>) {
    const form = actionData?.form ?? { name: '', email: '', topic: 'question', message: '' };
    const errors = actionData?.errors ?? {};
    const field = (name: string) => (errors[name] ? { 'aria-invalid': 'true', 'aria-describedby': name + '-error' } : {});
    return (
        <>
            <h1>Contact us</h1>
            <p class="lead">A form which posts to its own page : the page exports an <code>action</code>.</p>
            <form method="post" class="form" novalidate>
                <label>
                    Name
                    <input name="name" value={form.name} required maxlength={80} autocomplete="name" {...field('name')} />
                    {errors.name && <small id="name-error" class="error">{errors.name}</small>}
                </label>
                <label>
                    Email
                    <input type="email" name="email" value={form.email} required autocomplete="email" {...field('email')} />
                    {errors.email && <small id="email-error" class="error">{errors.email}</small>}
                </label>
                <label>
                    Topic
                    <select name="topic">
                        <option value="question" selected={form.topic === 'question'}>A question</option>
                        <option value="feedback" selected={form.topic === 'feedback'}>Feedback</option>
                        <option value="bug" selected={form.topic === 'bug'}>A bug</option>
                    </select>
                </label>
                <label>
                    Message
                    <textarea name="message" rows={5} value={form.message} required {...field('message')}></textarea>
                    {errors.message && <small id="message-error" class="error">{errors.message}</small>}
                </label>
                <button type="submit">Send</button>
            </form>
        </>
    );
}
