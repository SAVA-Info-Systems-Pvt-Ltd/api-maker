import { formatCurrency, notFound, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { listProducts, productOf } from '@/lib/shop';
import { change, linesOf, save } from '@/lib/cart';
import ProductCard from '@/components/ProductCard';
import Rating from '@/components/Rating';

export async function loader(ctx: PageContext) {
    const product = await productOf(ctx, String(ctx.params.slug));
    if (!product) notFound('This product is not in the shop.');
    const { products } = await listProducts(ctx, { category: product.category, perPage: 4 });
    return { product, related: products.filter((other) => other.slug !== product.slug).slice(0, 3) };
}

export const config: PageConfig = {
    title: (data) => data.product.name,
    description: (data) => data.product.description,
    canonical: (data) => `/products/${data.product.slug}`,
    cache: { maxAge: 60, staleWhileRevalidate: 300, scope: 'public', tags: ['products'], query: [] },
};

/** The form « Add to cart » : the product of the page, a quantity of 1 to 20, into the cookie of the cart. */
export async function action(ctx: PageContext) {
    const product = await productOf(ctx, String(ctx.params.slug));
    if (!product) notFound();
    if (product.stock === 0) {
        ctx.flash('warning', `${product.name} is sold out.`);
        redirect(`/products/${product.slug}`, 303);
    }
    const quantity = Math.max(1, Math.min(20, Number.parseInt(String(ctx.form.quantity ?? '1'), 10) || 1));
    save(ctx, change(linesOf(ctx), product.slug, quantity));
    ctx.flash('success', `${product.name} is in your cart.`);
    redirect('/cart', 303);
}

export default function ProductPage({ data }: PageProps<typeof loader>) {
    const { product } = data;
    return (
        <div class="container">
            <nav aria-label="breadcrumb">
                <ol class="breadcrumb">
                    <li class="breadcrumb-item"><a href="/products">Products</a></li>
                    <li class="breadcrumb-item"><a href={'/products?category=' + encodeURIComponent(product.category)}>{product.category}</a></li>
                    <li class="breadcrumb-item active" aria-current="page">{product.name}</li>
                </ol>
            </nav>
            <div class="row g-5 mb-5">
                <div class="col-md-6">
                    <div class={`product-art product-art-large rounded-4 art-${product.category.toLowerCase()}`}>
                        <i class={`bi bi-${product.icon}`} aria-hidden="true"></i>
                    </div>
                </div>
                <div class="col-md-6">
                    <h1 class="h2">{product.name}</h1>
                    <div class="d-flex align-items-center gap-2 mb-3">
                        <Rating value={product.rating} />
                        <span class="text-body-secondary small">{product.rating} / 5</span>
                    </div>
                    <p class="fs-3 fw-semibold">{formatCurrency(product.price, 'USD')}</p>
                    <p class="text-body-secondary">{product.description}</p>
                    {product.stock > 0 ? (
                        <form method="post" class="d-flex gap-2 align-items-center mt-4">
                            <label class="visually-hidden" for="quantity">Quantity</label>
                            <input class="form-control" style={{ width: '6rem' }} type="number" id="quantity" name="quantity" value={1} min={1} max={Math.min(20, product.stock)} />
                            <button class="btn btn-primary btn-lg" type="submit">
                                <i class="bi bi-bag-plus me-2" aria-hidden="true"></i>Add to cart
                            </button>
                        </form>
                    ) : (
                        <p class="alert alert-secondary mt-4">Sold out — back soon.</p>
                    )}
                    <ul class="list-unstyled small text-body-secondary mt-4">
                        <li><i class="bi bi-truck me-2" aria-hidden="true"></i>Delivered in 2 to 4 days</li>
                        <li><i class="bi bi-arrow-repeat me-2" aria-hidden="true"></i>30 days to change your mind</li>
                    </ul>
                </div>
            </div>
            {data.related.length > 0 && (
                <>
                    <h2 class="h4 mb-3">More in {product.category}</h2>
                    <div class="row row-cols-1 row-cols-sm-2 row-cols-lg-3 g-4">
                        {data.related.map((other) => (
                            <ProductCard product={other} />
                        ))}
                    </div>
                </>
            )}
        </div>
    );
}
