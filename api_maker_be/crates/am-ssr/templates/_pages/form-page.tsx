import { redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

export const config: PageConfig = { title: 'Contact' };

interface Sent {
    values: { name: string; email: string; message: string };
    errors: Record<string, string>;
}

/** What the form posts : the server checked its CSRF token already. Check every field : a browser's checks are skipped easily. */
export async function action(ctx: PageContext): Promise<Sent> {
    const values = {
        name: String(ctx.form.name ?? '').trim(),
        email: String(ctx.form.email ?? '').trim(),
        message: String(ctx.form.message ?? '').trim(),
    };
    const errors: Record<string, string> = {};
    if (!values.name) errors.name = 'Your name, please.';
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(values.email)) errors.email = 'An email address, like ann@example.com.';
    if (values.message.length < 10) errors.message = 'At least 10 characters.';
    if (Object.keys(errors).length > 0) {
        ctx.status(422);
        return { values, errors };
    }
    // Save it : list the table in `data.write` of site.config.ts first.
    // await ctx.db.saveSingleOrMultiple({ instance: 'mongodb', database: 'shop', table: 'messages', saveData: { ...values, createdAt: new Date() } });
    // Shown once by the layout (`ctx.flashes`), on the page the redirect opens.
    ctx.flash('success', 'Thanks, your message was sent.');
    redirect(ctx.path, 303);
}

export default function Contact({ actionData }: PageProps<undefined, Sent>) {
    const values = actionData?.values ?? { name: '', email: '', message: '' };
    const errors = actionData?.errors ?? {};
    return (
        <section>
            <h1>Contact</h1>
            <form method="post">
                <label>
                    Name <input name="name" value={values.name} required />
                </label>
                {errors.name && <p class="error">{errors.name}</p>}
                <label>
                    Email <input type="email" name="email" value={values.email} required />
                </label>
                {errors.email && <p class="error">{errors.email}</p>}
                <label>
                    Message <textarea name="message" rows={5} value={values.message} required></textarea>
                </label>
                {errors.message && <p class="error">{errors.message}</p>}
                <button type="submit">Send</button>
            </form>
        </section>
    );
}
