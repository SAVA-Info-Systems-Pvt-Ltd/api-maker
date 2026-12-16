import { formatCurrency, formatDate, notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { orderOf } from '@/lib/shop';

/** One order : `getById` of an order of another customer finds nothing (the rule of the table), so this is a 404. */
export async function loader(ctx: PageContext) {
    const order = await orderOf(ctx, String(ctx.params.id));
    if (!order) notFound('This order is not one of yours.');
    return { order };
}

export const config: PageConfig = {
    title: (data) => `Order #${String(data.order._id).slice(-6).toUpperCase()}`,
};

export default function OrderPage({ data }: PageProps<typeof loader>) {
    const { order } = data;
    return (
        <>
            <p><a href="/account/orders">← Your orders</a></p>
            <h1 class="h3">Order #{String(order._id).slice(-6).toUpperCase()}</h1>
            <p class="text-body-secondary">Placed {formatDate(order.createdAt, 'D MMMM YYYY [at] HH:mm')} · {order.status}</p>
            <ul class="list-group mb-4">
                {order.items.map((item) => (
                    <li class="list-group-item d-flex justify-content-between">
                        <span>{item.quantity} × {item.name}</span>
                        <span>{formatCurrency(item.price * item.quantity, 'USD')}</span>
                    </li>
                ))}
                <li class="list-group-item d-flex justify-content-between fw-semibold">
                    <span>Total</span>
                    <span>{formatCurrency(order.total, 'USD')}</span>
                </li>
            </ul>
            <h2 class="h5">Delivered to</h2>
            <address>
                {order.address.fullName}<br />
                {order.address.line1}<br />
                {order.address.postcode} {order.address.city}<br />
                {order.address.country}
            </address>
        </>
    );
}
