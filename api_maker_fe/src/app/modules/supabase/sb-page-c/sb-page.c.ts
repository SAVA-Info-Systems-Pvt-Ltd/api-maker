import { Component, OnDestroy, OnInit } from '@angular/core';
import { ActivatedRoute } from '@angular/router';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { ISbUser } from '../../../interfaces/shared/models/ISupabase';
import { SupabaseS } from '../../../services/models/supabase.s';
import { bytesText, functionState, ISbPageDef, kindText, sbPage, whenText } from '../supabase-logic';

/**
 * A page of the Supabase section which shows what the project has : Overview, Auth, Storage, Edge Functions,
 * Realtime, Secrets, Import report, Policies, Webhooks, Shadow mode. One frame (its bar, its loading, its problem), and
 * the part of each page.
 */
@Component({
    selector: 'app-sb-page',
    templateUrl: './sb-page.c.html',
    styleUrls: ['./sb-page.c.scss'],
})
export class SbPageC implements OnInit, OnDestroy {
    key = '';
    def: ISbPageDef | undefined;
    data: any;
    loading = false;
    problem = '';

    /** Auth : the search in the emails and phones, and the page of users. */
    search = '';
    userPage = 0;

    readonly bytesText = bytesText;
    readonly whenText = whenText;
    readonly functionState = functionState;
    readonly kindText = kindText;

    /** Edge Functions : the function whose lines are shown, empty for all. */
    linesOf = '';
    lineChoices: { label: string; value: string }[] = [];

    private watching: Subscription;

    constructor(
        private route: ActivatedRoute,
        private supabaseS: SupabaseS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit() {
        this.watching = this.route.paramMap.subscribe((params) => {
            this.key = params.get('page') || '';
            this.def = sbPage(this.key);
            this.data = undefined;
            this.problem = '';
            this.search = '';
            this.userPage = 0;
            this.linesOf = '';
            this.generalS.setNewTitle(this.def ? `Supabase · ${this.def.label}` : 'Supabase');
            if (this.def) this.load();
        });
    }

    ngOnDestroy() {
        this.watching?.unsubscribe();
    }

    async load() {
        if (!this.def) return;
        this.loading = true;
        try {
            const body = this.key === 'auth' ? { search: this.search, page: this.userPage } : {};
            const answer = await this.supabaseS.call<any>(this.def.route, body);
            this.data = answer?.data;
            this.problem = '';
            if (this.key === 'functions') {
                this.lineChoices = [{ label: 'All functions', value: '' }, ...(this.data?.functions || []).map((fn: any) => ({ label: fn.name, value: fn.name }))];
            }
        } catch (error: any) {
            this.problem = error?.error?.message || error?.message || 'This page could not be read.';
        } finally {
            this.loading = false;
        }
    }

    /** Copies a text, and says so. */
    async copy(text: string, what: string) {
        try {
            await navigator.clipboard.writeText(text);
            this.notificationS.showSuccess(`${what} copied.`);
        } catch {
            this.notificationS.showError(`${what} could not be copied.`);
        }
    }

    // ---- Auth ----

    findUsers() {
        this.userPage = 0;
        this.load();
    }

    get lastUserPage(): number {
        const total = Number(this.data?.total) || 0;
        const size = Number(this.data?.pageSize) || 100;
        return Math.max(0, Math.ceil(total / size) - 1);
    }

    turnUserPage(step: number) {
        this.userPage = Math.min(this.lastUserPage, Math.max(0, this.userPage + step));
        this.load();
    }

    removeUser(user: ISbUser) {
        this.confirmationService.confirm({
            header: 'Remove this user ?',
            message: `${user.email || user.phone || user.id} goes, with their sessions, factors and passkeys. This cannot be undone.`,
            icon: 'fas fa-user-times text-danger',
            accept: async () => {
                try {
                    await this.supabaseS.call('auth-user-delete', { id: user.id });
                    this.notificationS.showSuccess('The user was removed.');
                    this.load();
                } catch (error: any) {
                    this.notificationS.showError(error?.error?.message || 'The user could not be removed.');
                }
            },
        });
    }

    // ---- Import report ----

    /** The name of an object of the report : its own, else the one of its table. */
    nameOf(object: any): string {
        return object?.name || object?.table || '';
    }

    /** The objects of the report a person should look at first. */
    get needsLook(): any[] {
        return (this.data?.report?.objects || []).filter((object: any) => object.outcome === 'needs_look');
    }

    /** How many things a person should look at : objects of the report, and settings. */
    get looks(): number {
        return this.needsLook.length + (this.data?.settings?.length || 0);
    }

    /** What is done with a setting which is not followed as on Supabase. */
    stateText(state: string): string {
        if (state === 'absent') return 'Not there';
        return state === 'unknown' ? 'Not known' : 'Another way';
    }

    clearUnmet() {
        this.confirmationService.confirm({
            header: 'Forget all of it ?',
            message: 'The list starts again from nothing. What your app asks for again comes back.',
            icon: 'fas fa-eraser text-warning',
            accept: async () => {
                try {
                    const answer = await this.supabaseS.call<any>('unmet-clear');
                    this.data = answer?.data;
                } catch (error: any) {
                    this.notificationS.showError(error?.error?.message || 'The list could not be forgotten.');
                }
            },
        });
    }

    // ---- Edge Functions ----

    /** The lines the functions wrote, the last ones first. */
    get functionLines(): any[] {
        const lines = this.data?.lines || [];
        return lines.filter((line: any) => !this.linesOf || line.function === this.linesOf).slice().reverse();
    }

    // ---- Shadow mode ----

    clearShadow() {
        this.confirmationService.confirm({
            header: 'Forget every difference ?',
            message: 'The list starts again from nothing.',
            icon: 'fas fa-eraser text-warning',
            accept: async () => {
                try {
                    const answer = await this.supabaseS.call<any>('shadow-clear');
                    this.data = answer?.data;
                } catch (error: any) {
                    this.notificationS.showError(error?.error?.message || 'The differences could not be forgotten.');
                }
            },
        });
    }

    /** A status of shadow mode as a person reads it : `200 / 200`. */
    statusText(status: any): string {
        if (!status || typeof status !== 'object') return status ? String(status) : '—';
        return `${status.supabase ?? '—'} / ${status.engine ?? '—'}`;
    }
}
