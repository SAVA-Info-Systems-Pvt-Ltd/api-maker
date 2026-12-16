import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { PRIORITIES, stats, STATUSES } from '@/lib/tickets';
import Chart from '@/components/Chart';

export const config: PageConfig = { title: 'Reports', cache: { maxAge: 60, scope: 'user', tags: ['tickets'] } };

export async function loader(ctx: PageContext) {
    return stats(ctx);
}

export default function Reports({ data }: PageProps<typeof loader>) {
    const people = Object.keys(data.byPerson);
    return (
        <>
            <h1 class="h3 mb-4">Reports</h1>
            <div class="row g-3">
                <div class="col-lg-6">
                    <div class="card h-100">
                        <div class="card-header bg-body">By status</div>
                        <div class="card-body">
                            <Chart id="by-status" type="doughnut" labels={[...STATUSES]} series={[{ label: 'Tickets', data: STATUSES.map((status) => data.byStatus[status]) }]} />
                        </div>
                    </div>
                </div>
                <div class="col-lg-6">
                    <div class="card h-100">
                        <div class="card-header bg-body">By priority</div>
                        <div class="card-body">
                            <Chart id="by-priority" type="bar" labels={[...PRIORITIES]} series={[{ label: 'Tickets', data: PRIORITIES.map((priority) => data.byPriority[priority]) }]} />
                        </div>
                    </div>
                </div>
                <div class="col-12">
                    <div class="card">
                        <div class="card-header bg-body">Tickets not closed, by person</div>
                        <div class="card-body">
                            <Chart id="by-person" type="bar" labels={people} series={[{ label: 'Tickets', data: people.map((person) => data.byPerson[person]), color: '#10b981' }]} height={220} />
                        </div>
                    </div>
                </div>
                <div class="col-12">
                    <div class="card">
                        <div class="card-header bg-body">The last 14 days</div>
                        <div class="card-body">
                            <Chart id="per-day" type="line" labels={data.days.map((day) => day.day.slice(5))} series={[{ label: 'New tickets', data: data.days.map((day) => day.count) }]} height={220} />
                        </div>
                    </div>
                </div>
            </div>
        </>
    );
}
