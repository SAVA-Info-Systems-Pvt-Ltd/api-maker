import { redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import TableSetup from '@/components/TableSetup';
import { CONTACTS, CONTACTS_NAME, checked, refusalOf, type ContactInput, type Refusal } from '@/lib/contacts';
import type { Errors } from '@/lib/validate';

/**
 * For signed-in visitors : the server sends any other to `auth.loginPath` of `site.config.ts` (`/examples/login`), with
 * `?next=` this page, before any code of the page runs. After the sign-in, the visitor comes back here.
 */
export const config: PageConfig = {
    title: 'Add a contact',
    description: 'A form which inserts a row into a table : ctx.db.saveSingleOrMultiple, under the rule of data.write.',
    access: 'authenticated',
};

/**
 * Takes the form : its fields checked on the server, then one row saved with `ctx.db`. The rule of the table in
 * `data.write` of `site.config.ts` decides the rest, whatever this code asks : `allow: ['create']` adds rows and never
 * changes nor removes one, `requireUser` refuses an anonymous visitor, and `set` gives every row the id of the visitor
 * (`createdBy`), whatever the form sent.
 */
export async function action(ctx: PageContext) {
    const { input, errors } = checked(ctx.form);
    if (Object.keys(errors).length > 0) {
        ctx.status(422);
        return { input, errors, refused: null };
    }
    try {
        // The checked fields only : a field a visitor adds to the form never reaches the table.
        await ctx.db.saveSingleOrMultiple({ ...CONTACTS, saveData: { ...input, createdAt: new Date().toISOString() } });
    } catch (error) {
        const refused = refusalOf(error);
        ctx.status(refused.status);
        return { input, errors: {}, refused };
    }
    // Shown once, on the next page the visitor opens.
    ctx.flash('success', `${input.name} is added to the contacts.`);
    // After a post which worked, a redirect (303) : a reload of the grid does not send the form again.
    redirect('/examples/database', 303);
}

export default function NewContact({ actionData, ctx }: PageProps<undefined, { input: ContactInput; errors: Errors; refused: Refusal | null }>) {
    const input = actionData?.input ?? { name: '', email: '', company: '', city: '' };
    const errors = actionData?.errors ?? {};
    const field = (name: string) => (errors[name] ? { 'aria-invalid': 'true', 'aria-describedby': name + '-error' } : {});
    return (
        <>
            <p>
                <a href="/examples/database">← Contacts</a>
            </p>
            <h1>Add a contact</h1>
            <p class="lead">
                Signed in as {ctx.user?.name || ctx.user?.email || ctx.user?.username || ctx.user?.id}. The form posts to its own page : its{' '}
                <code>action</code> saves the row into <code>{CONTACTS_NAME}</code>, and the grid shows it.
            </p>
            {actionData?.refused && <TableSetup refused={actionData.refused} />}
            <form method="post" class="form" novalidate>
                <label>
                    Name
                    <input name="name" value={input.name} required maxlength={80} autocomplete="name" {...field('name')} />
                    {errors.name && <small id="name-error" class="error">{errors.name}</small>}
                </label>
                <label>
                    Email
                    <input type="email" name="email" value={input.email} required maxlength={120} autocomplete="email" {...field('email')} />
                    {errors.email && <small id="email-error" class="error">{errors.email}</small>}
                </label>
                <label>
                    Company
                    <input name="company" value={input.company} maxlength={80} autocomplete="organization" {...field('company')} />
                    {errors.company && <small id="company-error" class="error">{errors.company}</small>}
                </label>
                <label>
                    City
                    <input name="city" value={input.city} maxlength={60} autocomplete="address-level2" {...field('city')} />
                    {errors.city && <small id="city-error" class="error">{errors.city}</small>}
                </label>
                <div class="actions">
                    <button type="submit">Save</button>
                    <a class="button button-ghost" href="/examples/database">
                        Cancel
                    </a>
                </div>
            </form>
        </>
    );
}
