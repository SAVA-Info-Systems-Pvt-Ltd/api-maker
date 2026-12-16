import { formatCurrency } from 'am-ssr';
import type { Product } from '@/lib/shop';
import Rating from '@/components/Rating';

/** A product in a grid : its picture (an icon), its name, its rating and its price. */
export default function ProductCard({ product }: { product: Product }) {
    return (
        <div class="col">
            <a class="card h-100 product-card text-reset text-decoration-none" href={`/products/${product.slug}`}>
                <div class={`product-art art-${product.category.toLowerCase()}`}>
                    <i class={`bi bi-${product.icon}`} aria-hidden="true"></i>
                </div>
                <div class="card-body">
                    <div class="d-flex justify-content-between align-items-start gap-2">
                        <h3 class="h6 card-title mb-1">{product.name}</h3>
                        <span class="fw-semibold">{formatCurrency(product.price, 'USD')}</span>
                    </div>
                    <div class="small text-body-secondary d-flex justify-content-between">
                        <span>{product.category}</span>
                        <Rating value={product.rating} />
                    </div>
                    {product.stock === 0 && <span class="badge text-bg-secondary mt-2">Sold out</span>}
                    {product.stock > 0 && product.stock <= 5 && <span class="badge text-bg-warning mt-2">Only {product.stock} left</span>}
                </div>
            </a>
        </div>
    );
}
