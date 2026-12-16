import { formatCurrency, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { cartOf, change, linesOf, save } from '@/lib/cart';
import { deliveryOf } from '@/lib/shop';

export const config: PageConfig = { title: 'Your cart', index: false };

export async function loader(ctx: PageContext) {
    return cartOf(ctx);
}

/** The forms of the page : a new quantity for a line (0 takes it away). */
export async function action(ctx: PageContext) {
    const slug = String(ctx.form.slug ?? '');
    const quantity = Number.parseInt(String(ctx.form.quantity ?? '0'), 10) || 0;
    save(ctx, change(linesOf(ctx), slug, quantity, true));
    redirect('/cart', 303);
}

export default function Cart({ data }: PageProps<typeof loader>) {
    if (data.lines.length === 0) {
        return (
            <div class="container text-center py-5">
                <i class="bi bi-bag fs-1 text-body-secondary" aria-hidden="true"></i>
                <h1 class="h3 mt-3">Your cart is empty</h1>
                <a class="btn btn-primary mt-2" href="/products">Find something</a>
            </div>
        );
    }
    return (
        <div class="container">
            <h1 class="h2 mb-4">Your cart</h1>
            <div class="row g-4">
                <div class="col-lg-8">
                    <ul class="list-group">
                        {data.lines.map((line) => (
                            <li class="list-group-item d-flex align-items-center gap-3 py-3">
                                <span class="cart-icon"><i class={`bi bi-${line.icon}`} aria-hidden="true"></i></span>
                                <div class="flex-grow-1">
                                    <a class="fw-semibold text-reset" href={`/products/${line.slug}`}>{line.name}</a>
                                    <div class="small text-body-secondary">{formatCurrency(line.price, 'USD')} each</div>
                                </div>
                                <form method="post" class="d-flex gap-2 align-items-center">
                                    <input type="hidden" name="slug" value={line.slug} />
                                    <input class="form-control form-control-sm" style={{ width: '4.5rem' }} type="number" name="quantity" value={line.quantity} min={0} max={20} aria-label={`Quantity of ${line.name}`} />
                                    <button class="btn btn-sm btn-outline-secondary" type="submit">Update</button>
                                </form>
                                <form method="post">
                                    <input type="hidden" name="slug" value={line.slug} />
                                    <input type="hidden" name="quantity" value={0} />
                                    <button class="btn btn-sm btn-link text-danger" type="submit" aria-label={`Remove ${line.name}`}>
                                        <i class="bi bi-trash" aria-hidden="true"></i>
                                    </button>
                                </form>
                                <span class="fw-semibold text-end" style={{ minWidth: '5rem' }}>{formatCurrency(line.price * line.quantity, 'USD')}</span>
                            </li>
                        ))}
                    </ul>
                </div>
                <div class="col-lg-4">
                    <div class="card">
                        <div class="card-body">
                            <h2 class="h5">Summary</h2>
                            <div class="d-flex justify-content-between"><span>Items</span><span>{data.count}</span></div>
                            <div class="d-flex justify-content-between">
                                <span>Delivery</span>
                                <span>{deliveryOf(data.total) === 0 ? 'Free' : formatCurrency(deliveryOf(data.total), 'USD')}</span>
                            </div>
                            <hr />
                            <div class="d-flex justify-content-between fs-5 fw-semibold">
                                <span>Total</span>
                                <span>{formatCurrency(data.total + deliveryOf(data.total), 'USD')}</span>
                            </div>
                            <a class="btn btn-primary w-100 mt-3" href="/checkout">Checkout</a>
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}
