import { timeAgo } from 'am-ssr';
import type { Ticket } from '@/lib/tickets';
import StatusBadge from '@/components/StatusBadge';

/**
 * The rows of the table of tickets : rendered in the page, and alone by `/tickets/rows` for the search as you type
 * (htmx puts them in place of the old ones).
 */
export default function TicketRows({ tickets, now }: { tickets: Ticket[]; now?: string }) {
    if (tickets.length === 0) {
        return (
            <tr>
                <td colspan={5} class="text-center text-body-secondary py-4">No ticket matches.</td>
            </tr>
        );
    }
    return (
        <>
            {tickets.map((ticket) => (
                <tr>
                    <td>
                        <a class="fw-semibold" href={`/tickets/${ticket._id}`}>{ticket.subject}</a>
                        <div class="small text-body-secondary">{ticket.requester}</div>
                    </td>
                    <td><StatusBadge value={ticket.status} /></td>
                    <td><StatusBadge value={ticket.priority} /></td>
                    <td class="small">{ticket.assignee}</td>
                    <td class="small text-body-secondary text-nowrap">{timeAgo(ticket.createdAt, now)}</td>
                </tr>
            ))}
        </>
    );
}
