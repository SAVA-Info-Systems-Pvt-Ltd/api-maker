import type { PageConfig, PageContext } from 'am-ssr';
import { listProducts } from '@/lib/shop';

/** `GET /api/products?category=Home&page=2` : the products as JSON, for scripts and other sites. */
export const config: PageConfig = { cache: { maxAge: 60, scope: 'public', tags: ['products'], query: ['category', 'q', 'page'] } };

export async function GET(ctx: PageContext) {
    const { products, pages } = await listProducts(ctx, {
        category: typeof ctx.query.category === 'string' ? ctx.query.category : undefined,
        q: typeof ctx.query.q === 'string' ? ctx.query.q.slice(0, 60) : undefined,
        page: String(ctx.query.page ?? '1'),
        perPage: 20,
    });
    return { products, page: pages.page, pages: pages.pages, total: pages.total };
}
