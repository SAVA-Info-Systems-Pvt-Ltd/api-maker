import { formatDate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { listTickets, stats } from '@/lib/tickets';
import Chart from '@/components/Chart';
import StatCard from '@/components/StatCard';
import TicketRows from '@/components/TicketRows';

export const config: PageConfig = {
    title: 'Overview',
    // One page per person, kept 30 seconds : the numbers are the same for everyone, the menu is not.
    cache: { maxAge: 30, scope: 'user', tags: ['tickets'] },
};

/** The loaders of a page run at once : the numbers and the latest tickets are read side by side. */
export async function loader(ctx: PageContext) {
    const [numbers, latest] = await Promise.all([stats(ctx), listTickets(ctx, { perPage: 5 })]);
    return { numbers, latest: latest.tickets };
}

export default function Overview({ data, ctx }: PageProps<typeof loader>) {
    const { numbers } = data;
    return (
        <>
            <div class="d-flex justify-content-between align-items-center mb-4">
                <div>
                    <h1 class="h3 mb-0">Hello, {ctx.user?.name ?? 'there'}</h1>
                    <span class="text-body-secondary small">{numbers.total} tickets in all</span>
                </div>
                <a class="btn btn-primary" href="/tickets/new"><i class="bi bi-plus-lg me-1" aria-hidden="true"></i>New ticket</a>
            </div>
            <div class="row row-cols-1 row-cols-sm-2 row-cols-xl-4 g-3 mb-4">
                <div class="col"><StatCard label="Open" value={numbers.byStatus.open} icon="inbox" href="/tickets?status=open" /></div>
                <div class="col"><StatCard label="Pending" value={numbers.byStatus.pending} icon="hourglass-split" tone="warning" href="/tickets?status=pending" /></div>
                <div class="col"><StatCard label="Solved" value={numbers.byStatus.solved} icon="check2-circle" tone="success" href="/tickets?status=solved" /></div>
                <div class="col"><StatCard label="Urgent" value={numbers.byPriority.urgent} icon="exclamation-octagon" tone="danger" /></div>
            </div>
            <div class="row g-3">
                <div class="col-xl-7">
                    <div class="card h-100">
                        <div class="card-header bg-body">New tickets, last 14 days</div>
                        <div class="card-body">
                            <Chart
                                id="per-day"
                                type="bar"
                                labels={numbers.days.map((day) => formatDate(day.day, 'D MMM'))}
                                series={[{ label: 'Tickets', data: numbers.days.map((day) => day.count) }]}
                            />
                        </div>
                    </div>
                </div>
                <div class="col-xl-5">
                    <div class="card h-100">
                        <div class="card-header bg-body d-flex justify-content-between">
                            <span>Latest tickets</span>
                            <a href="/tickets">All</a>
                        </div>
                        <div class="table-responsive">
                            <table class="table table-sm align-middle mb-0">
                                <tbody>
                                    <TicketRows tickets={data.latest} />
                                </tbody>
                            </table>
                        </div>
                    </div>
                </div>
            </div>
        </>
    );
}
