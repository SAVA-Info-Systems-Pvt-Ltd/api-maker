import { NgFor, NgIf } from '@angular/common';
import { Component, OnInit } from '@angular/core';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ProductTourS } from '../../../services/models/product-tour.s';
import { TourEngineS } from './tour-engine.s';
import { ITourCleanStart, ITourSampleItem, ITourSampleList } from './tour-types';

/** Items of one kind on the card. */
interface ITourKind {
    kind: string;
    count: number;
}

/**
 * Clean start : the sample items of the account, what was edited first. One click on Remove sample data does the work :
 * the card is the question, so nothing is asked twice.
 */
@Component({
    selector: 'app-tour-clean-card',
    standalone: true,
    imports: [NgIf, NgFor, ProgressSpinnerModule],
    templateUrl: './tour-clean-card.c.html',
    styleUrls: ['./tour-clean-card.c.scss'],
})
export class TourCleanCardC implements OnInit {
    loading = true;
    removing = false;
    list?: ITourSampleList;
    done?: ITourCleanStart;
    failed = '';

    constructor(
        private engine: TourEngineS,
        private productTourS: ProductTourS,
        private notificationCS: NotificationCS,
    ) {
    }

    async ngOnInit(): Promise<void> {
        try {
            this.list = (await this.productTourS.sampleData()).data;
        } catch (e) {
            this.notificationCS.showErrorMessageFromErrorObject(e);
            this.failed = 'The list could not be read.';
        }
        this.loading = false;
    }

    /** The items which are removed. */
    get going(): ITourSampleItem[] {
        return (this.list?.items || []).filter((item) => item.state !== 'kept');
    }

    get changed(): ITourSampleItem[] {
        return (this.list?.items || []).filter((item) => item.state === 'changed');
    }

    get kept(): ITourSampleItem[] {
        return (this.list?.items || []).filter((item) => item.state === 'kept');
    }

    /** The items by kind : "18 Custom APIs" reads better than a list of 33. */
    get kinds(): ITourKind[] {
        const kinds: ITourKind[] = [];
        for (const item of this.going) {
            const kind = kinds.find((one) => one.kind === item.kind);
            if (kind) kind.count++;
            else {
                kinds.push({
                    kind: item.kind,
                    count: 1,
                });
            }
        }
        return kinds;
    }

    async remove(): Promise<void> {
        this.removing = true;
        try {
            this.done = (await this.productTourS.cleanStart()).data;
        } catch (e) {
            this.notificationCS.showErrorMessageFromErrorObject(e);
        }
        this.removing = false;
        if (this.done) await this.engine.sampleChanged();
    }

    /** The person keeps the sample : the step is answered. */
    keep(): void {
        this.engine.finish('You keep the sample. Remove it later from this step.').then();
    }

    trackByName(_: number, item: { name?: string; kind: string }): string {
        return item.name || item.kind;
    }
}
