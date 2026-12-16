import { formatDate, HttpError, notFound, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { checked, removeTicket, ticketOf, updateTicket } from '@/lib/tickets';
import type { TicketInput } from '@/lib/tickets';
import StatusBadge from '@/components/StatusBadge';
import TicketForm from '@/components/TicketForm';

export async function loader(ctx: PageContext) {
    const ticket = await ticketOf(ctx, String(ctx.params.id));
    if (!ticket) notFound('No ticket has this id.');
    return { ticket };
}

export const config: PageConfig = { title: (data) => data.ticket.subject };

/**
 * Two forms post here : `intent=update` saves the fields, `intent=remove` removes the ticket (for the group admin :
 * `removeTicket` checks it on the server, the button is only hidden for the others).
 */
export async function action(ctx: PageContext) {
    const id = String(ctx.params.id);
    try {
        if (ctx.form.intent === 'remove') {
            await removeTicket(ctx, id);
            await ctx.revalidate('tickets');
            ctx.flash('success', 'The ticket is removed.');
            redirect('/tickets', 303);
        }
        const { input, errors } = checked(ctx.form);
        if (Object.keys(errors).length > 0) {
            ctx.status(422);
            return { input, errors };
        }
        await updateTicket(ctx, id, input);
        await ctx.revalidate('tickets');
        ctx.flash('success', 'Saved.');
        redirect(`/tickets/${id}`, 303);
    } catch (error) {
        if (!(error instanceof HttpError) || error.status === 403 || (error.status >= 500 && error.status !== 503)) throw error;
        ctx.status(error.status);
        return { input: checked(ctx.form).input, errors: { form: error.message } };
    }
}

export default function TicketPage({ data, actionData, ctx }: PageProps<typeof loader, { input: TicketInput; errors: Record<string, string> }>) {
    const { ticket } = data;
    return (
        <>
            <p><a href="/tickets">← Tickets</a></p>
            <div class="d-flex flex-wrap justify-content-between align-items-start gap-2 mb-3">
                <div>
                    <h1 class="h3 mb-1">{ticket.subject}</h1>
                    <div class="small text-body-secondary">
                        From {ticket.requester} · {formatDate(ticket.createdAt, 'D MMM YYYY, HH:mm')} · <StatusBadge value={ticket.status} /> <StatusBadge value={ticket.priority} />
                    </div>
                </div>
                {ctx.auth.hasGroup('admin') && (
                    <form method="post">
                        <input type="hidden" name="intent" value="remove" />
                        <button class="btn btn-outline-danger" type="submit"><i class="bi bi-trash me-1" aria-hidden="true"></i>Remove</button>
                    </form>
                )}
            </div>
            <div class="card card-body mb-3">
                <p class="mb-0" style={{ whiteSpace: 'pre-line' }}>{ticket.body}</p>
            </div>
            <TicketForm input={actionData?.input ?? ticket} errors={actionData?.errors ?? {}} submit="Save" intent="update" />
        </>
    );
}
