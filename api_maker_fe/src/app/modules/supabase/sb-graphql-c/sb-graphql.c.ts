import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { ISbGraphqlPage, ISbGraphqlRun } from '../../../interfaces/shared/models/ISupabase';
import { SupabaseS } from '../../../services/models/supabase.s';
import { jsonProblem } from '../supabase-logic';

/**
 * The page GraphQL of the Supabase section : whether pg_graphql is on (and a button which turns it on), the address
 * of `/graphql/v1`, and a query run as the anon key or the secret key would run it : the policies of the tables decide
 * what it reads, as for an app.
 */
@Component({
    selector: 'app-sb-graphql',
    templateUrl: './sb-graphql.c.html',
    styleUrls: ['./sb-graphql.c.scss'],
})
export class SbGraphqlC implements OnInit {
    page: ISbGraphqlPage;
    loading = false;
    problem = '';
    turningOn = false;

    query = '';
    variables = '';
    role: 'anon' | 'service_role' = 'anon';
    running = false;
    result: ISbGraphqlRun;

    readonly roles: { key: 'anon' | 'service_role'; label: string; hint: string }[] = [
        { key: 'anon', label: 'Anon key', hint: 'As a visitor who did not sign in : the policies decide what is read.' },
        { key: 'service_role', label: 'Secret key', hint: 'As your server : every row, whatever the policies.' },
    ];

    constructor(private supabaseS: SupabaseS, private generalS: GeneralCS, private notificationS: NotificationCS) {
    }

    ngOnInit() {
        this.generalS.setNewTitle('Supabase · GraphQL');
        this.load();
    }

    async load() {
        this.loading = true;
        try {
            const answer = await this.supabaseS.call<ISbGraphqlPage>('graphql');
            this.page = answer?.data;
            if (!this.query && this.page?.example) this.query = this.page.example;
            this.problem = '';
        } catch (error: any) {
            this.problem = error?.error?.message || error?.message || 'The page could not be read.';
        } finally {
            this.loading = false;
        }
    }

    /** What is wrong with the form, empty when nothing is. */
    get formProblem(): string {
        if (!(this.query || '').trim()) return 'Write a query.';
        return jsonProblem(this.variables, 'object');
    }

    get roleHint(): string {
        return this.roles.find((role) => role.key === this.role)?.hint || '';
    }

    async turnOn() {
        this.turningOn = true;
        try {
            const answer = await this.supabaseS.call<ISbGraphqlPage>('graphql-on', {});
            this.page = answer?.data;
            this.notificationS.showSuccess('pg_graphql is on.');
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'pg_graphql could not be turned on.');
        } finally {
            this.turningOn = false;
        }
    }

    async run() {
        if (this.formProblem) return;
        this.running = true;
        try {
            const answer = await this.supabaseS.call<ISbGraphqlRun>('graphql-run', { query: this.query, variables: this.variables, role: this.role });
            this.result = answer?.data;
        } catch (error: any) {
            this.notificationS.showError(error?.error?.message || 'The query could not be run.');
        } finally {
            this.running = false;
        }
    }

    /** The answer, as indented JSON. */
    get resultText(): string {
        return this.result ? JSON.stringify(this.result.body, null, 2) : '';
    }

    /** Whether the answer holds errors of GraphQL (pg_graphql answers them with a 200). */
    get resultFailed(): boolean {
        return !!this.result && (this.result.status >= 400 || Array.isArray(this.result.body?.errors));
    }

    async copy(text: string, what: string) {
        try {
            await navigator.clipboard.writeText(text);
            this.notificationS.showSuccess(`${what} is copied.`);
        } catch {
            this.notificationS.showError('It could not be copied.');
        }
    }
}
