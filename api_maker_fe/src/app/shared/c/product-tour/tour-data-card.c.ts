import { NgFor, NgIf } from '@angular/common';
import { Component, OnInit } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { DropdownModule } from 'primeng/dropdown';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ProductTourS } from '../../../services/models/product-tour.s';
import { TourEngineS } from './tour-engine.s';
import { ITourDataAdded, ITourDataFound, ITourDataPlan, ITourDataRemoved } from './tour-types';

/** A choice of a dropdown of the card. */
interface ITourChoice {
    label: string;
    value: string;
}

/** What the steps can do with the tour data, in a line each : shown before it is made. */
const TRIES = [
    'Find, select and sort 24 products. Page through 30 orders.',
    'Read an order with its customer, its lines and their products, in one call.',
    'Filter orders by a field of their customer. Save an order with its lines.',
    'An encrypted phone, a counter, a check, relations for the ER Diagram.',
];

/**
 * Tour data : a small shop made in a database of an instance of the person, its way for that kind of database. The card
 * says where it goes and what it holds before the click, makes it in one click, and says what was made. When there is
 * tour data already, it says where, and removes it in one click.
 */
@Component({
    selector: 'app-tour-data-card',
    standalone: true,
    imports: [NgIf, NgFor, FormsModule, DropdownModule, ProgressSpinnerModule],
    templateUrl: './tour-data-card.c.html',
    styleUrls: ['./tour-clean-card.c.scss', './tour-data-card.c.scss'],
})
export class TourDataCardC implements OnInit {
    loading = true;
    working = false;
    plan?: ITourDataPlan;
    added?: ITourDataAdded;
    removed?: ITourDataRemoved;
    failed = '';

    /** The instance the tour data goes on. */
    instance = '';
    /** Where it goes : `new` makes a database, else the name of a database the server has. */
    into = 'new';
    /** The choices : kept, a dropdown given new objects at every drawing loses its clicks. */
    instances: ITourChoice[] = [];
    places: ITourChoice[] = [];

    tries = TRIES;

    constructor(
        private engine: TourEngineS,
        private productTourS: ProductTourS,
        private notificationCS: NotificationCS,
    ) {
    }

    async ngOnInit(): Promise<void> {
        await this.read();
    }

    /** Reads what the tour data would be on an instance : the first of the person's own when none is chosen yet. */
    async read(instance?: string): Promise<void> {
        this.loading = true;
        this.failed = '';
        try {
            this.plan = (await this.productTourS.tourData(instance)).data;
        } catch (e) {
            this.notificationCS.showErrorMessageFromErrorObject(e);
            this.failed = 'What the tour data would be could not be read.';
        }
        const plan = this.plan;
        this.instance = plan?.instance || '';
        this.instances = (plan?.instances || []).map((one) => ({
            label: `${one.name} · ${one.label}${one.sample ? ' · sample' : ''}`,
            value: one.name,
        }));
        const newOne = plan?.database && !plan.taken ? [{
            label: `A new database : ${plan.database}`,
            value: 'new',
        }] : [];
        this.places = [...newOne, ...(plan?.databases || []).map((name) => ({
            label: `A database you have : ${name}`,
            value: name,
        }))];
        this.into = this.places[0]?.value || 'new';
        this.loading = false;
    }

    /** The tour data on the account. */
    get found(): ITourDataFound[] {
        return this.plan?.found || [];
    }

    /** The account has no instance tour data can go on : the step before makes one. */
    get noInstance(): boolean {
        return !!this.plan && !this.plan.instance;
    }

    /** The only instances are the sample one of a new account : the person has no database of its own yet. */
    get sampleOnly(): boolean {
        const instances = this.plan?.instances || [];
        return instances.length > 0 && instances.every((one) => one.sample);
    }

    /** The card offers tour data : on the instance it is about, which has none yet. */
    get showAdd(): boolean {
        const instance = this.plan?.instance;
        return !!instance && !this.found.some((one) => one.instance === instance);
    }

    /** What a removal did, in a line. */
    get removedText(): string {
        const done = this.removed?.removed || [];
        if (!done.length) return '';
        const what = (tables: number) => (tables ? `${tables} table${tables === 1 ? '' : 's'}` : 'only the schemas');
        const parts = done.map((one) => `${what(one.tables)} of ${one.instance}${one.databaseRemoved ? `, and the database ${one.database}` : ''}`);
        const stays = done.map((one) => one.why).filter(Boolean);
        return `Removed : ${parts.join(' ; ')}.${stays.length ? ` ${stays.join(' ')}` : ''}`;
    }

    /** The tour data can be made : the server answers, and there is a place for it. */
    get canAdd(): boolean {
        return !!this.plan?.instance && !!this.plan.reachable && this.places.length > 0 && !this.working;
    }

    /** The database it goes in. */
    get database(): string {
        return this.into === 'new' ? this.plan?.database || '' : this.into;
    }

    get rows(): number {
        return this.plan?.rows || 0;
    }

    async instanceChanged(name: string): Promise<void> {
        await this.read(name);
    }

    async add(): Promise<void> {
        if (!this.canAdd) return;
        this.working = true;
        this.failed = '';
        try {
            this.added = (await this.productTourS.addTourData({
                instance: this.instance,
                database: this.database,
                existing: this.into !== 'new',
            })).data;
        } catch (e) {
            this.failed = this.said(e) || 'The tour data could not be made.';
        }
        this.working = false;
        if (this.added) {
            const where = this.added.made ? `a new database ${this.added.database}` : this.added.database;
            await this.engine.tourDataChanged(`Tour data is on ${this.added.instance}, in ${where} : ${this.added.rows} rows in ${this.added.tables.length} tables.`);
        }
    }

    /** Removes the tour data : the tables, and the database when the tour made it. */
    async remove(found?: ITourDataFound): Promise<void> {
        this.working = true;
        this.failed = '';
        try {
            this.removed = (await this.productTourS.removeTourData(found ? {
                instance: found.instance,
                database: found.database,
            } : {})).data;
        } catch (e) {
            this.failed = this.said(e) || 'The tour data could not be removed.';
        }
        this.working = false;
        if (this.removed) {
            await this.engine.tourDataChanged();
            await this.read(found?.instance);
        }
    }

    /** The person keeps the tour data as it is : the step is answered. */
    keep(): void {
        this.engine.finish('You keep the tour data. Remove it later from this step.').then();
    }

    /** No tour data for now : the step is skipped, and the tour goes on. */
    notNow(): void {
        this.engine.skipRun().then();
    }

    /** What the server said of a refusal, in its words. */
    private said(e: any): string {
        const errors = e?.error?.errors || e?.errors;
        return Array.isArray(errors) && errors[0]?.message ? errors[0].message : '';
    }

    trackByValue(_: number, item: { value?: string; name?: string; instance?: string; database?: string }): string {
        return item.value || item.name || `${item.instance}/${item.database}`;
    }

    trackByIndex(at: number): number {
        return at;
    }
}
