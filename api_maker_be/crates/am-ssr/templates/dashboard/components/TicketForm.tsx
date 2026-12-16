import { PRIORITIES, STATUSES } from '@/lib/tickets';
import type { TicketInput } from '@/lib/tickets';

/** The form of a ticket : the same for a new one and for a change. The values are written back after an error. */
export default function TicketForm({ input, errors, submit, intent }: { input: TicketInput; errors: Record<string, string>; submit: string; intent?: string }) {
    const control = (name: string) => ({ 'form-control': true, 'is-invalid': Boolean(errors[name]) });
    return (
        <form method="post" class="card card-body" novalidate>
            {intent && <input type="hidden" name="intent" value={intent} />}
            {errors.form && <div class="alert alert-warning">{errors.form}</div>}
            <div class="row g-3">
                <div class="col-12">
                    <label class="form-label" for="subject">Subject</label>
                    <input class={control('subject')} id="subject" name="subject" value={input.subject} maxlength={140} required />
                    {errors.subject && <div class="invalid-feedback">{errors.subject}</div>}
                </div>
                <div class="col-md-4">
                    <label class="form-label" for="status">Status</label>
                    <select class="form-select" id="status" name="status">
                        {STATUSES.map((status) => <option value={status} selected={status === input.status}>{status}</option>)}
                    </select>
                </div>
                <div class="col-md-4">
                    <label class="form-label" for="priority">Priority</label>
                    <select class="form-select" id="priority" name="priority">
                        {PRIORITIES.map((priority) => <option value={priority} selected={priority === input.priority}>{priority}</option>)}
                    </select>
                </div>
                <div class="col-md-4">
                    <label class="form-label" for="assignee">Assignee</label>
                    <input class="form-control" type="email" id="assignee" name="assignee" value={input.assignee} />
                </div>
                <div class="col-12">
                    <label class="form-label" for="requester">Requester</label>
                    <input class={control('requester')} type="email" id="requester" name="requester" value={input.requester} required />
                    {errors.requester && <div class="invalid-feedback">{errors.requester}</div>}
                </div>
                <div class="col-12">
                    <label class="form-label" for="body">Message</label>
                    <textarea class="form-control" id="body" name="body" rows={5} value={input.body}></textarea>
                </div>
            </div>
            <div class="mt-3">
                <button class="btn btn-primary" type="submit">{submit}</button>
            </div>
        </form>
    );
}
