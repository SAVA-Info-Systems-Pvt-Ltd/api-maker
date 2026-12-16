import { formatDate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import TableSetup from '@/components/TableSetup';
import { CONTACTS, refusalOf, type Contact } from '@/lib/contacts';

/**
 * `access` says who may open the page : `'public'`, `'authenticated'`, `{ groups: ['admin'] }`,
 * `{ providers: ['customers'] }`, or `{ check: (ctx) => ... }` for code which decides. The server reads it when the file
 * is saved and refuses a visitor before any code of the page runs : a visitor who is not signed in goes to
 * `auth.loginPath` of `site.config.ts` (`/examples/login`, with `?next=`), or gets the page of the error 401 when the
 * website has none.
 */
export const config: PageConfig = {
    title: 'Private',
    access: 'authenticated',
};

/** The contacts the visitor added : `createdBy` is the id the rule of `data.write` gave each row. */
export async function loader(ctx: PageContext) {
    try {
        // A filter of this page : every visitor reads every contact in the grid. Rows nobody else may read take a rule
        // with `where` in `data.read` instead (`{ table, where: { owner_id: '$user._id' }, requireUser: true }`).
        const mine = await ctx.db.query<Contact>({ ...CONTACTS, find: { createdBy: String(ctx.user?.id ?? '') }, sort: { createdAt: -1 }, limit: 5 });
        return { mine, refused: null };
    } catch (error) {
        return { mine: [] as Contact[], refused: refusalOf(error) };
    }
}

export default function Private({ data, ctx }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Hello {ctx.user?.name || ctx.user?.email || ctx.user?.username}</h1>
            <p class="lead">Only a signed-in visitor sees this page.</p>
            <dl class="facts">
                <dt>Signed in with</dt>
                <dd>
                    <code>{ctx.user?.provider ?? ctx.user?.kind}</code>
                </dd>
                <dt>Your id</dt>
                <dd>
                    <code>{ctx.user?.id}</code>
                </dd>
                <dt>Your groups</dt>
                <dd>{ctx.auth.groups.join(', ') || 'none'}</dd>
            </dl>

            <h2>The contacts you added</h2>
            {data.refused ? (
                <TableSetup refused={data.refused} />
            ) : data.mine.length === 0 ? (
                <p class="empty">
                    None yet : <a href="/examples/database/new">add a contact</a>.
                </p>
            ) : (
                <ul>
                    {data.mine.map((contact) => (
                        <li>
                            {contact.name} · {contact.email} <span class="muted">· {contact.createdAt ? formatDate(contact.createdAt, 'D MMM YYYY') : ''}</span>
                        </li>
                    ))}
                </ul>
            )}

            {/* A form which posts to an endpoint : it gets its CSRF token by itself. */}
            <form method="post" action="/examples/logout" class="actions">
                <button type="submit" class="button-ghost">Sign out</button>
            </form>
        </>
    );
}
