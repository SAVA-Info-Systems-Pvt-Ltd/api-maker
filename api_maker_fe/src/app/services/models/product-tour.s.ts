import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../assets/schema-types/types';
import { IUser } from '../../interfaces/shared/models/IUser';
import {
    ITourCleanStart,
    ITourDataAdded,
    ITourDataPlan,
    ITourDataRemoved,
    ITourFacts,
    ITourSampleList,
    ITourState,
} from '../../shared/c/product-tour/tour-types';

/** The answer of a route of the tour which gives the state. */
export interface ITourAnswer {
    productTour: ITourState;
    facts?: ITourFacts;
}

/**
 * The product tour (`/api/sites/product-tour/:apiPath/…`) : the state of the person, what is true of its account, and
 * the sample data. The root user has no path : the server goes by the token, so the word in the path means nothing.
 */
@Injectable({ providedIn: 'root' })
export class ProductTourS {
    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    private page(name: string) {
        return environment.BE_HOST_PORT_SITES + `/product-tour/${this.authCS.getUserPath() || 'root'}/${name}`;
    }

    private ask<T>(name: string, body: any = {}) {
        return this.http.post<IAPIResponse<T>>(this.page(name), body).toPromise();
    }

    /** The state of the person, with the facts of its account when asked. */
    state(facts = false) {
        return this.ask<ITourAnswer>('state', facts ? { facts: true } : {});
    }

    /** Saves the keys given, each on its own : two tabs do not take back what the other wrote. */
    save(changes: ITourState) {
        return this.ask<ITourAnswer>('save', changes);
    }

    /** The sample items of the account, what the person edited first. */
    sampleData() {
        return this.ask<ITourSampleList>('sample-data');
    }

    /** Removes the sample items : says what went and what stayed. */
    cleanStart() {
        return this.ask<ITourCleanStart>('clean-start');
    }

    /** What tour data would be on an instance (the first of the person's own when none is named), and the tour data of the account. */
    tourData(instance?: string) {
        return this.ask<ITourDataPlan>('tour-data', instance ? { instance } : {});
    }

    /** Makes the tour data : in a new database of its name, or in a database the server has when `existing` says so. */
    addTourData(body: { instance: string; database?: string; existing?: boolean }) {
        return this.ask<ITourDataAdded>('add-tour-data', body);
    }

    /** Removes tour data : of one database of an instance, or all of it. */
    removeTourData(body: { instance?: string; database?: string } = {}) {
        return this.ask<ITourDataRemoved>('remove-tour-data', body);
    }
}
