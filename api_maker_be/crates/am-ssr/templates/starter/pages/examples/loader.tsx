import { formatCurrency, formatDate, paginate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import products from '@/data/products.json';
import Pagination from '@/components/Pagination';

export const config: PageConfig = {
    title: 'Loader',
    description: 'The data of a page, read on the server before it renders.',
};

/**
 * Runs on the server before the page renders ; what it returns is `data` of the page. The loaders of the layouts and
 * of the page run at the same time. Here the data is a file of JSON ; with a table it is `await ctx.db.query(...)`
 * (see /examples/database). The query of the address is `ctx.query` : a text, or a list when a name is repeated.
 */
export async function loader(ctx: PageContext) {
    const search = String(ctx.query.q ?? '').trim().toLowerCase();
    const sort = ctx.query.sort === 'price' ? 'price' : 'name';
    const found = products
        .filter((product) => !search || product.name.toLowerCase().includes(search) || product.category.toLowerCase().includes(search))
        .sort((a, b) => (sort === 'price' ? a.price - b.price : a.name.localeCompare(b.name)));
    // The numbers of a list of pages : `skip` and `limit` for a query, the numbers to show.
    const pages = paginate({ page: String(ctx.query.page ?? '1'), perPage: 4, total: found.length });
    return {
        search,
        sort,
        pages,
        products: found.slice(pages.skip, pages.skip + pages.limit),
        renderedAt: new Date(),
    };
}

export default function LoaderExample({ data }: PageProps<typeof loader>) {
    const query = (page: number) => `?q=${encodeURIComponent(data.search)}&sort=${data.sort}&page=${page}`;
    return (
        <>
            <h1>Loader</h1>
            <p class="lead">
                {data.pages.total} products, rendered at {formatDate(data.renderedAt, 'HH:mm:ss')} UTC.
            </p>
            {/* A form which gets : its fields become the query of the address, the loader reads them. */}
            <form method="get" class="toolbar">
                <input type="search" name="q" value={data.search} placeholder="Search products" aria-label="Search" />
                <select name="sort" aria-label="Sort">
                    <option value="name" selected={data.sort === 'name'}>By name</option>
                    <option value="price" selected={data.sort === 'price'}>By price</option>
                </select>
                <button type="submit">Search</button>
            </form>
            {data.products.length === 0 ? (
                <p class="empty">Nothing matches “{data.search}”.</p>
            ) : (
                <table class="table">
                    <thead>
                        <tr>
                            <th>Product</th>
                            <th>Category</th>
                            <th class="num">Price</th>
                        </tr>
                    </thead>
                    <tbody>
                        {data.products.map((product) => (
                            <tr>
                                <td>
                                    <a href={`/examples/products/${product.id}`}>{product.name}</a>
                                </td>
                                <td>{product.category}</td>
                                <td class="num">{formatCurrency(product.price, 'USD')}</td>
                            </tr>
                        ))}
                    </tbody>
                </table>
            )}
            <Pagination pages={data.pages} href={query} />
        </>
    );
}
