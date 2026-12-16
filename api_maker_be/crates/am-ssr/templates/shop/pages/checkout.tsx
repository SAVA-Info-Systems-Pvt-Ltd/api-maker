import { formatCurrency, HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { cartOf, save } from '@/lib/cart';
import { deliveryOf, placeOrder, USE_DATABASE } from '@/lib/shop';
import type { Address } from '@/lib/shop';
import Notice from '@/components/Notice';

/**
 * For signed-in customers : the server sends the others to /login?next=/checkout before any code of the page runs.
 */
export const config: PageConfig = { title: 'Checkout', access: 'authenticated', index: false };

export async function loader(ctx: PageContext) {
    const cart = await cartOf(ctx);
    if (cart.lines.length === 0) redirect('/cart');
    return { ...cart, delivery: deliveryOf(cart.total), ready: USE_DATABASE };
}

const FIELDS: (keyof Address)[] = ['fullName', 'line1', 'city', 'postcode', 'country'];

export async function action(ctx: PageContext) {
    const address = Object.fromEntries(FIELDS.map((name) => [name, String(ctx.form[name] ?? '').trim().slice(0, 120)])) as unknown as Address;
    const missing = FIELDS.filter((name) => !address[name]);
    if (missing.length > 0) {
        ctx.status(422);
        return { address, error: 'Please fill in every field of the address.' };
    }
    const cart = await cartOf(ctx);
    if (cart.lines.length === 0) redirect('/cart', 303);
    const short = cart.lines.find((line) => line.quantity > line.stock);
    if (short) {
        ctx.status(409);
        return { address, error: `Only ${short.stock} of ${short.name} are left : change the cart first.` };
    }
    try {
        const order = await placeOrder(
            ctx,
            cart.lines.map(({ slug, name, price, quantity }) => ({ slug, name, price, quantity })),
            address,
        );
        save(ctx, []);
        ctx.flash('success', 'Thank you ! Your order is placed.');
        redirect(`/account/orders/${order._id}`, 303);
    } catch (error) {
        // What the server refused (a product gone, the database not connected) is said on the page.
        if (error instanceof HttpError && (error.status < 500 || error.status === 503)) {
            ctx.status(error.status);
            return { address, error: error.message };
        }
        throw error;
    }
}

export default function Checkout({ data, actionData, ctx }: PageProps<typeof loader, { address: Address; error: string }>) {
    const address = actionData?.address ?? { fullName: String(ctx.user?.fullName ?? ''), line1: '', city: '', postcode: '', country: '' };
    return (
        <div class="container">
            <h1 class="h2 mb-4">Checkout</h1>
            {!data.ready && (
                <Notice title="Orders are not saved yet">
                    Connect the tables of the shop (see README.md) and set <code>USE_DATABASE</code> in <code>lib/shop.ts</code>.
                </Notice>
            )}
            {actionData?.error && <div class="alert alert-danger" role="alert">{actionData.error}</div>}
            <div class="row g-4">
                <div class="col-lg-7">
                    <form method="post" class="card card-body">
                        <h2 class="h5 mb-3">Delivery address</h2>
                        <div class="row g-3">
                            <div class="col-12">
                                <label class="form-label" for="fullName">Full name</label>
                                <input class="form-control" id="fullName" name="fullName" value={address.fullName} required autocomplete="name" />
                            </div>
                            <div class="col-12">
                                <label class="form-label" for="line1">Address</label>
                                <input class="form-control" id="line1" name="line1" value={address.line1} required autocomplete="address-line1" />
                            </div>
                            <div class="col-md-5">
                                <label class="form-label" for="city">City</label>
                                <input class="form-control" id="city" name="city" value={address.city} required autocomplete="address-level2" />
                            </div>
                            <div class="col-md-3">
                                <label class="form-label" for="postcode">Postcode</label>
                                <input class="form-control" id="postcode" name="postcode" value={address.postcode} required autocomplete="postal-code" />
                            </div>
                            <div class="col-md-4">
                                <label class="form-label" for="country">Country</label>
                                <input class="form-control" id="country" name="country" value={address.country} required autocomplete="country-name" />
                            </div>
                        </div>
                        <button class="btn btn-primary btn-lg mt-4" type="submit">
                            Place order · {formatCurrency(data.total + data.delivery, 'USD')}
                        </button>
                    </form>
                </div>
                <div class="col-lg-5">
                    <div class="card">
                        <ul class="list-group list-group-flush">
                            {data.lines.map((line) => (
                                <li class="list-group-item d-flex justify-content-between">
                                    <span>{line.quantity} × {line.name}</span>
                                    <span>{formatCurrency(line.price * line.quantity, 'USD')}</span>
                                </li>
                            ))}
                            <li class="list-group-item d-flex justify-content-between text-body-secondary">
                                <span>Delivery</span>
                                <span>{data.delivery === 0 ? 'Free' : formatCurrency(data.delivery, 'USD')}</span>
                            </li>
                            <li class="list-group-item d-flex justify-content-between fw-semibold">
                                <span>Total</span>
                                <span>{formatCurrency(data.total + data.delivery, 'USD')}</span>
                            </li>
                        </ul>
                    </div>
                </div>
            </div>
        </div>
    );
}
