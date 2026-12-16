import { Component, OnInit } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { ISbOverview } from '../../../interfaces/shared/models/ISupabase';
import { SupabaseS } from '../../../services/models/supabase.s';
import { SB_PAGES } from '../supabase-logic';

/** The home of the Supabase section : one tile per page, and the project in one line. */
@Component({
    selector: 'app-sb-home',
    templateUrl: './sb-home.c.html',
    styleUrls: ['./sb-home.c.scss'],
})
export class SbHomeC implements OnInit {
    readonly pages = SB_PAGES;
    overview: ISbOverview;
    problem = '';

    constructor(private supabaseS: SupabaseS, private generalS: GeneralCS) {
    }

    ngOnInit() {
        this.generalS.setNewTitle('Supabase');
        this.load();
    }

    async load() {
        try {
            const answer = await this.supabaseS.call<ISbOverview>('overview');
            this.overview = answer?.data;
            this.problem = '';
        } catch (error: any) {
            this.problem = error?.error?.message || error?.message || 'The section could not be read.';
        }
    }
}
