import { Component, OnInit } from '@angular/core';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { AuthCS } from 'common/app/services/auth-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { ISbMail, ISbMailPage, ISbMailTest } from '../../../interfaces/shared/models/ISupabase';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { SupabaseS } from '../../../services/models/supabase.s';
import { hookCommand, mailStateSaid, smsStateSaid, whenText } from '../supabase-logic';

/**
 * The page Mail and SMS of the Supabase section : how the mails and SMS of Auth go out (the project's own provider, a
 * function ; else Mailpit keeps them), a test of each, and what Mailpit keeps, the newest first, each one as it looks and
 * as text.
 */
@Component({
    selector: 'app-sb-mail',
    templateUrl: './sb-mail.c.html',
    styleUrls: ['./sb-mail.c.scss'],
})
export class SbMailC implements OnInit {
    page: ISbMailPage;
    loading = false;
    problem = '';

    testTo = '';
    testPhone = '';
    testing = false;
    testResult: ISbMailTest;

    /** The mail open below the list, and how it is shown. */
    open: ISbMail;
    openHtml: SafeHtml;
    view: 'html' | 'text' = 'html';

    readonly whenText = whenText;
    readonly hookCommand = hookCommand;

    constructor(
        private supabaseS: SupabaseS,
        private authCS: AuthCS<IUser>,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private sanitizer: DomSanitizer,
    ) {
    }

    ngOnInit() {
        this.generalS.setNewTitle('Supabase · Mail and SMS');
        this.testTo = this.authCS.gUser?.email || '';
        this.load();
    }

    async load() {
        this.loading = true;
        try {
            const answer = await this.supabaseS.call<ISbMailPage>('mail');
            this.page = answer?.data;
            this.problem = '';
        } catch (error: any) {
            this.problem = error?.error?.message || error?.message || 'The page could not be read.';
        } finally {
            this.loading = false;
        }
    }

    get mailState() {
        return this.page ? mailStateSaid(this.page) : undefined;
    }

    get smsState() {
        return this.page ? smsStateSaid(this.page.sms) : undefined;
    }

    /** A test mail, or a test SMS : it goes out as the ones of Auth do. */
    async test(kind: 'mail' | 'sms') {
        this.testing = true;
        this.testResult = undefined;
        try {
            const answer = await this.supabaseS.call<ISbMailTest>('mail-test', kind === 'sms' ? { phone: this.testPhone } : { to: this.testTo });
            this.testResult = answer?.data;
            if (this.testResult?.success) await this.load();
        } catch (error: any) {
            this.testResult = { success: false, message: error?.error?.message || 'The test could not be sent.' };
        } finally {
            this.testing = false;
        }
    }

    async show(mail: ISbMail) {
        try {
            const answer = await this.supabaseS.call<ISbMail>('mail-message', { id: mail.id });
            this.open = answer?.data;
            // A sandboxed frame without scripts : the mail is shown, nothing of it runs.
            this.openHtml = this.sanitizer.bypassSecurityTrustHtml(this.open?.html || '');
            this.view = this.open?.sms ? 'text' : 'html';
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'This mail is not kept any more.');
        }
    }

    clear() {
        this.confirmationService.confirm({
            header: 'Empty Mailpit ?',
            message: 'Every mail and SMS it keeps goes.',
            icon: 'fas fa-trash-alt text-danger',
            accept: async () => {
                try {
                    await this.supabaseS.call('mail-clear', {});
                    this.open = undefined;
                    await this.load();
                } catch (error: any) {
                    this.notificationS.showError(error?.error?.message || 'Mailpit could not be emptied.');
                }
            },
        });
    }

    async copy(text: string) {
        try {
            await navigator.clipboard.writeText(text);
            this.notificationS.showSuccess('Copied.');
        } catch {
            this.notificationS.showError('It could not be copied.');
        }
    }
}
