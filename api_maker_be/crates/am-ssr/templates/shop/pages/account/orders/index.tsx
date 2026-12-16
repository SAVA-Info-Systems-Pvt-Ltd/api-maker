import { formatCurrency, formatDate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { ordersOf, USE_DATABASE } from '@/lib/shop';
import Notice from '@/components/Notice';

export const config: PageConfig = { title: 'Your orders' };

/**
 * `find: {}` asks for every order : the rule of the table (`customer_id: '$user._id'`) is added to the query by the
 * server, so the customer gets its own orders and no one else's.
 */
export async function loader(ctx: PageContext) {
    return { orders: await ordersOf(ctx), ready: USE_DATABASE };
}

export default function Orders({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1 class="h3 mb-4">Your orders</h1>
            {!data.ready && <Notice title="No orders yet">Orders are saved once the database is connected : see README.md.</Notice>}
            {data.ready && data.orders.length === 0 && <p class="text-body-secondary">You have not ordered anything yet.</p>}
            {data.orders.length > 0 && (
                <div class="table-responsive">
                    <table class="table align-middle">
                        <thead>
                            <tr>
                                <th>Order</th>
                                <th>Date</th>
                                <th>Status</th>
                                <th class="text-end">Total</th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.orders.map((order) => (
                                <tr>
                                    <td><a href={`/account/orders/${order._id}`}>#{String(order._id).slice(-6).toUpperCase()}</a></td>
                                    <td>{formatDate(order.createdAt, 'D MMM YYYY')}</td>
                                    <td><span class="badge text-bg-success">{order.status}</span></td>
                                    <td class="text-end">{formatCurrency(order.total, 'USD')}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            )}
        </>
    );
}
