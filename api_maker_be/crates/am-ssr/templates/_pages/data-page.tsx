import { formatDate, paginate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

/** The table : list it in `data.read` of site.config.ts as 'mongodb/shop/items', else ctx.db refuses it. */
const TABLE = { instance: 'mongodb', database: 'shop', table: 'items' };

export const config: PageConfig = { title: 'Items' };

export async function loader(ctx: PageContext) {
    const search = String(ctx.query.q ?? '').trim();
    // Find what a visitor typed as text only : never hand a query of the address to the database as it is.
    const find = search ? { name: { $regex: search.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), $options: 'i' } } : {};
    const total = await ctx.db.count({ ...TABLE, find });
    const pages = paginate({ page: String(ctx.query.page ?? '1'), perPage: 20, total });
    const items = await ctx.db.query({ ...TABLE, find, sort: { createdAt: -1 }, skip: pages.skip, limit: pages.limit });
    return { items, pages, search };
}

export default function Items({ data }: PageProps<typeof loader>) {
    return (
        <section>
            <h1>Items</h1>
            <form method="get">
                <input type="search" name="q" value={data.search} placeholder="Search" />
                <button type="submit">Search</button>
            </form>
            {data.items.length === 0 ? (
                <p>No items.</p>
            ) : (
                <ul>
                    {data.items.map((item: any) => (
                        <li>
                            <a href={`/items/${item._id}`}>{item.name}</a> {item.createdAt && <small>{formatDate(item.createdAt, 'D MMM YYYY')}</small>}
                        </li>
                    ))}
                </ul>
            )}
            <p>
                Page {data.pages.page} of {Math.max(data.pages.pages, 1)}
                {data.pages.hasPrevious && <a href={`?q=${encodeURIComponent(data.search)}&page=${data.pages.previous}`}> Previous</a>}
                {data.pages.hasNext && <a href={`?q=${encodeURIComponent(data.search)}&page=${data.pages.next}`}> Next</a>}
            </p>
        </section>
    );
}
