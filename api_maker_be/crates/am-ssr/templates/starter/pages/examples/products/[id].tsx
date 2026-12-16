import { formatCurrency, notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import products from '@/data/products.json';
import Badge from '@/components/Badge';

/** `[id]` in the name of the file takes one part of the path : `/examples/products/3` gives `ctx.params.id === '3'`. */
export async function loader(ctx: PageContext) {
    const product = products.find((item) => String(item.id) === ctx.params.id);
    // The page of `_404.tsx` answers, with the status 404.
    if (!product) notFound(`No product has the id ${ctx.params.id}.`);
    const related = products.filter((item) => item.category === product.category && item.id !== product.id).slice(0, 3);
    return { product, related };
}

export const config: PageConfig = {
    // The title and the description can be made from the data of the page.
    title: (data) => data.product.name,
    description: (data) => data.product.description,
    // A page whose path takes a value is not in /sitemap.xml unless it says so.
    sitemap: false,
};

export default function Product({ data }: PageProps<typeof loader>) {
    const { product, related } = data;
    return (
        <article class="product">
            <p>
                <a href="/examples/loader">← All products</a>
            </p>
            <h1>
                {product.name} <Badge tone={product.stock > 0 ? 'success' : 'muted'}>{product.stock > 0 ? 'In stock' : 'Sold out'}</Badge>
            </h1>
            <p class="price">{formatCurrency(product.price, 'USD')}</p>
            <p>{product.description}</p>
            {related.length > 0 && (
                <>
                    <h2>Also in {product.category}</h2>
                    <ul>
                        {related.map((item) => (
                            <li>
                                <a href={`/examples/products/${item.id}`}>{item.name}</a>
                            </li>
                        ))}
                    </ul>
                </>
            )}
        </article>
    );
}
