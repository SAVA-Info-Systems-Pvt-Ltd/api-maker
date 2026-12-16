import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { categories, featured } from '@/lib/shop';
import ProductCard from '@/components/ProductCard';

export const config: PageConfig = {
    title: 'Things for a calm home',
    description: 'Lamps, mugs, throws and notebooks, made to last.',
    // One page for every anonymous visitor, kept a minute ; a signed-in customer gets a page of its own.
    cache: { maxAge: 60, staleWhileRevalidate: 300, scope: 'public', tags: ['products'] },
};

export async function loader(ctx: PageContext) {
    return { featured: await featured(ctx), categories: categories() };
}

export default function Home({ data }: PageProps<typeof loader>) {
    return (
        <>
            <section class="hero mb-5">
                <div class="container py-5">
                    <div class="row align-items-center g-4">
                        <div class="col-lg-7">
                            <span class="badge text-bg-light border mb-3">Free delivery over $75</span>
                            <h1 class="display-5 fw-bold">Things for a calm home.</h1>
                            <p class="lead text-body-secondary">Lamps, mugs, throws and notebooks, made by small workshops to last for years.</p>
                            <a class="btn btn-primary btn-lg me-2" href="/products">Shop all</a>
                            <a class="btn btn-outline-secondary btn-lg" href="/products?sort=rating">Best rated</a>
                        </div>
                        <div class="col-lg-5 d-none d-lg-block">
                            <div class="hero-art">
                                <i class="bi bi-lamp" aria-hidden="true"></i>
                                <i class="bi bi-cup-hot" aria-hidden="true"></i>
                                <i class="bi bi-cloud" aria-hidden="true"></i>
                            </div>
                        </div>
                    </div>
                </div>
            </section>
            <div class="container">
                <div class="d-flex justify-content-between align-items-end mb-3">
                    <h2 class="h4 mb-0">Featured</h2>
                    <a href="/products">See all <i class="bi bi-arrow-right" aria-hidden="true"></i></a>
                </div>
                <div class="row row-cols-1 row-cols-sm-2 row-cols-lg-4 g-4 mb-5">
                    {data.featured.map((product) => (
                        <ProductCard product={product} />
                    ))}
                </div>
                <h2 class="h4 mb-3">Categories</h2>
                <div class="row row-cols-2 row-cols-md-4 g-3">
                    {data.categories.map((category) => (
                        <div class="col">
                            <a class={`category-tile art-${category.toLowerCase()}`} href={'/products?category=' + encodeURIComponent(category)}>
                                {category}
                            </a>
                        </div>
                    ))}
                </div>
            </div>
        </>
    );
}
