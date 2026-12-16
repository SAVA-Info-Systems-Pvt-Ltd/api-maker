import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { listTickets, STATUSES } from '@/lib/tickets';
import TicketRows from '@/components/TicketRows';

export const config: PageConfig = { title: 'Tickets' };

export async function loader(ctx: PageContext) {
    const q = String(ctx.query.q ?? '');
    const status = String(ctx.query.status ?? '');
    const { tickets, pages } = await listTickets(ctx, { q, status, page: String(ctx.query.page ?? '1') });
    return { tickets, pages, q, status };
}

/**
 * The search works without a script (the form gets the page again), and better with htmx : as a person types,
 * `hx-get` asks `/tickets/rows` for the rows alone and puts them in the table. `hx-get` gets the base path of the
 * website by itself, as `href` does.
 */
export default function Tickets({ data }: PageProps<typeof loader>) {
    const pageLink = (page: number) => `/tickets?q=${encodeURIComponent(data.q)}&status=${encodeURIComponent(data.status)}&page=${page}`;
    return (
        <>
            <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-3">
                <h1 class="h3 mb-0">Tickets</h1>
                <a class="btn btn-primary" href="/tickets/new"><i class="bi bi-plus-lg me-1" aria-hidden="true"></i>New ticket</a>
            </div>
            <form method="get" class="row g-2 mb-3" hx-get="/tickets/rows" hx-target="#rows" hx-trigger="input changed delay:300ms from:#q, change from:#status" hx-push-url="false">
                <div class="col-md-6">
                    <input class="form-control" type="search" id="q" name="q" value={data.q} placeholder="Search a subject or a requester" aria-label="Search" />
                </div>
                <div class="col-md-3">
                    <select class="form-select" id="status" name="status" aria-label="Status">
                        <option value="">Every status</option>
                        {STATUSES.map((status) => (
                            <option value={status} selected={status === data.status}>{status}</option>
                        ))}
                    </select>
                </div>
                <div class="col-md-3 d-grid">
                    <button class="btn btn-outline-secondary" type="submit">Search</button>
                </div>
            </form>
            <div class="card">
                <div class="table-responsive">
                    <table class="table table-hover align-middle mb-0">
                        <thead>
                            <tr>
                                <th>Subject</th>
                                <th>Status</th>
                                <th>Priority</th>
                                <th>Assignee</th>
                                <th>Created</th>
                            </tr>
                        </thead>
                        <tbody id="rows">
                            <TicketRows tickets={data.tickets} />
                        </tbody>
                    </table>
                </div>
            </div>
            {data.pages.pages > 1 && (
                <nav class="mt-3" aria-label="Pages">
                    <ul class="pagination">
                        {data.pages.items.map((item) =>
                            item === '…' ? (
                                <li class="page-item disabled"><span class="page-link">…</span></li>
                            ) : (
                                <li class={{ 'page-item': true, active: item === data.pages.page }}>
                                    <a class="page-link" href={pageLink(item)}>{item}</a>
                                </li>
                            ),
                        )}
                    </ul>
                </nav>
            )}
        </>
    );
}
