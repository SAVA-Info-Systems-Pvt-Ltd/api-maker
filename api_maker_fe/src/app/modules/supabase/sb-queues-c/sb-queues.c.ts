import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ISbQueue, ISbQueueMessage, ISbQueueMessages, ISbQueuesPage } from '../../../interfaces/shared/models/ISupabase';
import { SupabaseS } from '../../../services/models/supabase.s';
import { ageText, jsonProblem, messageText, queueNameOk, whenText } from '../supabase-logic';

/**
 * The page Queues of the Supabase section (pgmq), as Supabase's dashboard has it : pgmq turned on, the queues exposed
 * to the API (`pgmq_public`, which supabase-js calls), queues made and dropped, and the messages of one : sent, read,
 * archived, deleted. It works as the owner of the database.
 */
@Component({
    selector: 'app-sb-queues',
    templateUrl: './sb-queues.c.html',
    styleUrls: ['./sb-queues.c.scss'],
})
export class SbQueuesC implements OnInit {
    page: ISbQueuesPage;
    loading = false;
    problem = '';
    busy = false;

    /** A new queue. */
    name = '';
    rls = true;
    signedIn = false;
    unlogged = false;

    /** The queue whose messages are shown, and which ones. */
    open: ISbQueue;
    view: 'queue' | 'archive' = 'queue';
    messages: ISbQueueMessages;
    message = '{\n  "hello": "world"\n}';
    delay = 0;

    readonly ageText = ageText;
    readonly whenText = whenText;
    readonly messageText = messageText;

    constructor(
        private supabaseS: SupabaseS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit() {
        this.generalS.setNewTitle('Supabase · Queues');
        this.load();
    }

    async load() {
        this.loading = true;
        try {
            const answer = await this.supabaseS.call<ISbQueuesPage>('queues');
            this.take(answer?.data);
            this.problem = '';
        } catch (error: any) {
            this.problem = error?.error?.message || error?.message || 'The page could not be read.';
        } finally {
            this.loading = false;
        }
    }

    /** The page the server answered : the open queue follows it. */
    private take(page: ISbQueuesPage) {
        this.page = page;
        if (this.open) {
            this.open = page?.queues?.find((queue) => queue.name === this.open.name);
            if (!this.open) this.messages = undefined;
        }
    }

    /** An action of the page : what it answers is the page. */
    private async act(route: 'queues-on' | 'queues-expose' | 'queue-create' | 'queue-drop' | 'queue-purge', body: any, done: string) {
        this.busy = true;
        try {
            const answer = await this.supabaseS.call<ISbQueuesPage>(route, body);
            this.take(answer?.data);
            this.notificationS.showSuccess(done);
            return true;
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'It could not be done.');
            return false;
        } finally {
            this.busy = false;
        }
    }

    turnOn() {
        return this.act('queues-on', {}, 'Queues are on.');
    }

    expose() {
        return this.act('queues-expose', {}, 'Apps reach the queues now, through pgmq_public.');
    }

    get nameProblem(): string {
        if (!this.name) return '';
        return queueNameOk(this.name) ? '' : 'Small letters, digits and _ only, fewer than 48.';
    }

    async create() {
        if (!queueNameOk(this.name)) return;
        const made = await this.act('queue-create', { name: this.name, rls: this.rls, signedIn: this.signedIn, unlogged: this.unlogged }, `The queue ${this.name} is made.`);
        if (made) this.name = '';
    }

    purge(queue: ISbQueue) {
        this.confirmationService.confirm({
            header: `Empty ${queue.name} ?`,
            message: 'Every message waiting in it goes. The archive stays.',
            icon: 'fas fa-broom text-warning',
            accept: async () => {
                if (await this.act('queue-purge', { name: queue.name }, `${queue.name} is empty.`) && this.open?.name === queue.name) {
                    await this.show(queue, this.view);
                }
            },
        });
    }

    drop(queue: ISbQueue) {
        this.confirmationService.confirm({
            header: `Drop ${queue.name} ?`,
            message: 'The queue, its messages and its archive go. It can not be undone.',
            icon: 'fas fa-trash-alt text-danger',
            accept: () => this.act('queue-drop', { name: queue.name }, `The queue ${queue.name} is dropped.`),
        });
    }

    /** The messages of a queue, or of its archive. */
    async show(queue: ISbQueue, view: 'queue' | 'archive' = 'queue') {
        this.open = queue;
        this.view = view;
        try {
            const answer = await this.supabaseS.call<ISbQueueMessages>('queue-messages', { name: queue.name, archived: view === 'archive' });
            this.messages = answer?.data;
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'The messages could not be read.');
        }
    }

    get messageProblem(): string {
        return jsonProblem(this.message) || (Number(this.delay) < 0 ? 'The delay is 0 seconds or more.' : '');
    }

    async send() {
        if (!this.open || this.messageProblem) return;
        this.busy = true;
        try {
            const answer = await this.supabaseS.call<ISbQueueMessages>('queue-send', { name: this.open.name, message: this.message, delay: Number(this.delay) || 0 });
            this.view = 'queue';
            this.messages = answer?.data;
            this.notificationS.showSuccess(`Sent : message ${answer?.data?.sent}.`);
            this.refreshNumbers();
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'The message could not be sent.');
        } finally {
            this.busy = false;
        }
    }

    async settle(message: ISbQueueMessage, archive: boolean) {
        if (!this.open) return;
        try {
            const answer = await this.supabaseS.call<ISbQueueMessages>(archive ? 'queue-message-archive' : 'queue-message-delete', { name: this.open.name, id: message.msg_id });
            this.messages = answer?.data;
            this.notificationS.showSuccess(archive ? `Message ${message.msg_id} is archived.` : `Message ${message.msg_id} is deleted.`);
            this.refreshNumbers();
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'It could not be done.');
        }
    }

    /** The numbers of the queues again, the open queue kept. */
    private async refreshNumbers() {
        try {
            const answer = await this.supabaseS.call<ISbQueuesPage>('queues');
            if (answer?.data) this.take(answer.data);
        } catch {
            // The numbers stay as they were.
        }
    }

    trackByName(_: number, queue: ISbQueue) {
        return queue.name;
    }
}
