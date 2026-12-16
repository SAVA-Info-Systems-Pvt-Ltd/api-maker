import { HttpError, redirect } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { checked, createTicket } from '@/lib/tickets';
import type { TicketInput } from '@/lib/tickets';
import TicketForm from '@/components/TicketForm';

export const config: PageConfig = { title: 'New ticket' };

export async function action(ctx: PageContext) {
    const { input, errors } = checked(ctx.form);
    if (Object.keys(errors).length === 0) {
        try {
            const ticket = await createTicket(ctx, input);
            await ctx.revalidate('tickets');
            ctx.flash('success', 'The ticket is created.');
            redirect(`/tickets/${ticket._id}`, 303);
        } catch (error) {
            if (!(error instanceof HttpError) || (error.status >= 500 && error.status !== 503)) throw error;
            errors.form = error.message;
        }
    }
    ctx.status(422);
    return { input, errors };
}

export default function NewTicket({ ctx, actionData }: PageProps<undefined, { input: TicketInput; errors: Record<string, string> }>) {
    const input = actionData?.input ?? { subject: '', status: 'open', priority: 'normal', assignee: String(ctx.user?.email ?? ''), requester: '', body: '' };
    return (
        <>
            <p><a href="/tickets">← Tickets</a></p>
            <h1 class="h3 mb-3">New ticket</h1>
            <TicketForm input={input} errors={actionData?.errors ?? {}} submit="Create the ticket" />
        </>
    );
}
