import { formatDate, paginate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import Pagination from '@/components/Pagination';
import TableSetup from '@/components/TableSetup';
import { COLUMNS, CONTACTS, CONTACTS_NAME, literal, refusalOf, type Column, type Contact } from '@/lib/contacts';

export const config: PageConfig = {
    title: 'Database',
    description: 'The rows of a table in a grid : ctx.db with a search, a sort by column and pages, read on the server.',
};

const PER_PAGE = 10;

/**
 * Reads one page of the table on the server : the browser gets HTML, no API of the account is called from it. The
 * address says what to show (`?q=ann&sort=name&dir=asc&page=2`) and every value of it is checked : the column is one
 * of `COLUMNS`, the search a text inside the query, never a query (`{ $ne: null }` typed in the box is a text).
 *
 * `ctx.db` takes the words of `g.sys.db` (find, sort, skip, limit, select, deep...) and reaches only the tables
 * `site.config.ts` lists : here `data.read` lists the contacts for every visitor.
 */
export async function loader(ctx: PageContext) {
    const q = String(ctx.query.q ?? '').trim().slice(0, 80);
    const sort: Column = COLUMNS.find((column) => column.key === ctx.query.sort)?.key ?? 'createdAt';
    const dir = ctx.query.dir === 'asc' ? 'asc' : 'desc';
    const find = q ? { $or: ['name', 'email', 'company', 'city'].map((key) => ({ [key]: { $regex: literal(q), $options: 'i' } })) } : {};
    try {
        const total = await ctx.db.count({ ...CONTACTS, find });
        // The numbers of the pages : `skip` and `limit` for the query, the links to show.
        const pages = paginate({ page: String(ctx.query.page ?? '1'), perPage: PER_PAGE, total });
        const rows = await ctx.db.query<Contact>({ ...CONTACTS, find, sort: { [sort]: dir === 'asc' ? 1 : -1 }, skip: pages.skip, limit: pages.limit });
        return { q, sort, dir, pages, rows, refused: null };
    } catch (error) {
        // What the server refused : a table the website does not list (403), one which does not exist (400)...
        return { q, sort, dir, pages: paginate({ page: 1, perPage: PER_PAGE, total: 0 }), rows: [] as Contact[], refused: refusalOf(error) };
    }
}

export default function Database({ data }: PageProps<typeof loader>) {
    // The address of the grid with some values changed : the others stay as they are.
    const href = (change: Record<string, string | number>) => {
        const values: Record<string, string | number> = { q: data.q, sort: data.sort, dir: data.dir, page: data.pages.page, ...change };
        const query = new URLSearchParams();
        for (const [name, value] of Object.entries(values)) if (value !== '') query.set(name, String(value));
        return '/examples/database?' + query.toString();
    };
    return (
        <>
            <div class="page-head">
                <h1>Contacts</h1>
                <a class="button" href="/examples/database/new">+ Add a contact</a>
            </div>
            <p class="lead">
                The rows of <code>{CONTACTS_NAME}</code>, read by the loader of this page with <code>ctx.db</code> : a search, a sort by column and
                pages, all on the server.
            </p>
            {data.refused ? (
                <TableSetup refused={data.refused} />
            ) : (
                <>
                    {/* A form which gets : its fields become the query of the address, the loader reads them. */}
                    <form method="get" class="toolbar" role="search">
                        <input type="search" name="q" value={data.q} placeholder="A name, an email, a company, a city" aria-label="Search" />
                        <input type="hidden" name="sort" value={data.sort} />
                        <input type="hidden" name="dir" value={data.dir} />
                        <button type="submit">Search</button>
                        {data.q && (
                            <a class="button button-ghost" href={href({ q: '', page: 1 })}>
                                Clear
                            </a>
                        )}
                    </form>
                    {data.rows.length === 0 ? (
                        <p class="empty">{data.q ? `Nothing matches “${data.q}”.` : 'The table has no contact yet : add the first one.'}</p>
                    ) : (
                        <div class="table-scroll">
                            <table class="table">
                                <thead>
                                    <tr>
                                        {COLUMNS.map((column) => {
                                            const sorted = data.sort === column.key;
                                            // A click on the column sorts by it ; a click on the sorted column turns the order.
                                            const dir = sorted && data.dir === 'asc' ? 'desc' : 'asc';
                                            return (
                                                <th aria-sort={sorted ? (data.dir === 'asc' ? 'ascending' : 'descending') : undefined}>
                                                    <a class="sort" href={href({ sort: column.key, dir, page: 1 })}>
                                                        {column.label}
                                                        {sorted && <span aria-hidden="true">{data.dir === 'asc' ? ' ↑' : ' ↓'}</span>}
                                                    </a>
                                                </th>
                                            );
                                        })}
                                    </tr>
                                </thead>
                                <tbody>
                                    {data.rows.map((row) => (
                                        <tr>
                                            <td>{row.name}</td>
                                            <td>{row.email}</td>
                                            <td>{row.company}</td>
                                            <td>{row.city}</td>
                                            <td class="muted">{row.createdAt ? formatDate(row.createdAt, 'D MMM YYYY, HH:mm') : ''}</td>
                                        </tr>
                                    ))}
                                </tbody>
                            </table>
                        </div>
                    )}
                    <p class="muted">
                        {data.pages.total} {data.pages.total === 1 ? 'contact' : 'contacts'}
                        {data.q ? ` match “${data.q}”` : ''}.
                    </p>
                    <Pagination pages={data.pages} href={(page) => href({ page })} />
                </>
            )}
        </>
    );
}
