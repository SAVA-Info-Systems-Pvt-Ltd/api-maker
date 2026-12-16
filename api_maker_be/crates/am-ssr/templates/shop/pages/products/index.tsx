import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { categories, listProducts, SORTS } from '@/lib/shop';
import type { Sort } from '@/lib/shop';
import ProductCard from '@/components/ProductCard';

export const config: PageConfig = {
    title: 'All products',
    description: 'Every product of the shop, by category.',
    // The parts of the query which make another page : the rest (`utm_source`...) does not.
    cache: { maxAge: 60, staleWhileRevalidate: 300, scope: 'public', tags: ['products'], query: ['category', 'q', 'sort', 'page'] },
};

/** The filters are in the query of the address : a page of results is a link a visitor can share. */
export async function loader(ctx: PageContext) {
    const category = categories().includes(String(ctx.query.category)) ? String(ctx.query.category) : '';
    const q = String(ctx.query.q ?? '').trim().slice(0, 60);
    const sort = (Object.hasOwn(SORTS, String(ctx.query.sort)) ? String(ctx.query.sort) : 'featured') as Sort;
    const { products, pages } = await listProducts(ctx, { category, q, sort, page: String(ctx.query.page ?? '1') });
    return { products, pages, category, q, sort, categories: categories() };
}

export default function Products({ data }: PageProps<typeof loader>) {
    const link = (changes: Record<string, string | number>) => {
        const query = new URLSearchParams();
        const all = { category: data.category, q: data.q, sort: data.sort === 'featured' ? '' : data.sort, ...changes };
        for (const [name, value] of Object.entries(all)) {
            const text = String(value);
            if (text !== '' && !(name === 'page' && text === '1')) query.set(name, text);
        }
        const text = query.toString();
        return '/products' + (text ? '?' + text : '');
    };
    return (
        <div class="container">
            <div class="d-flex flex-wrap justify-content-between align-items-end gap-3 mb-4">
                <div>
                    <h1 class="h2 mb-1">{data.category || (data.q ? `“${data.q}”` : 'All products')}</h1>
                    <p class="text-body-secondary mb-0">{data.pages.total} products</p>
                </div>
                <form method="get" class="d-flex gap-2">
                    {data.category && <input type="hidden" name="category" value={data.category} />}
                    {data.q && <input type="hidden" name="q" value={data.q} />}
                    <select class="form-select" name="sort" aria-label="Sort">
                        {Object.entries(SORTS).map(([value, label]) => (
                            <option value={value} selected={value === data.sort}>{label}</option>
                        ))}
                    </select>
                    <button class="btn btn-outline-secondary" type="submit">Sort</button>
                </form>
            </div>
            <ul class="nav nav-pills mb-4 gap-1">
                <li class="nav-item">
                    <a class={{ 'nav-link': true, active: !data.category }} href={link({ category: '', page: 1 })}>All</a>
                </li>
                {data.categories.map((category) => (
                    <li class="nav-item">
                        <a class={{ 'nav-link': true, active: data.category === category }} href={link({ category, page: 1 })}>{category}</a>
                    </li>
                ))}
            </ul>
            {data.products.length === 0 ? (
                <div class="text-center py-5 text-body-secondary">
                    <i class="bi bi-search fs-1" aria-hidden="true"></i>
                    <p class="mt-2">No product matches. <a href="/products">See all products</a></p>
                </div>
            ) : (
                <div class="row row-cols-1 row-cols-sm-2 row-cols-lg-3 g-4">
                    {data.products.map((product) => (
                        <ProductCard product={product} />
                    ))}
                </div>
            )}
            {data.pages.pages > 1 && (
                <nav class="mt-4" aria-label="Pages">
                    <ul class="pagination justify-content-center">
                        {data.pages.items.map((item) =>
                            item === '…' ? (
                                <li class="page-item disabled"><span class="page-link">…</span></li>
                            ) : (
                                <li class={{ 'page-item': true, active: item === data.pages.page }}>
                                    <a class="page-link" href={link({ page: item })}>{item}</a>
                                </li>
                            ),
                        )}
                    </ul>
                </nav>
            )}
        </div>
    );
}
