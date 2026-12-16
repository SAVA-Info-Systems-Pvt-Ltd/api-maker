import { NgIf } from '@angular/common';
import { ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { Subscription } from 'rxjs';
import { ITourHost } from '../../../services/utils/product-tour.s';
import { TourAskC } from './tour-ask.c';
import { TourCoachC } from './tour-coach.c';
import { TourDialogC } from './tour-dialog.c';
import { TourEngineS } from './tour-engine.s';
import { TourExplainC } from './tour-explain.c';
import { TourFinishC } from './tour-finish.c';

/**
 * Every part of the tour, kept on the page : a step goes on across pages. Made once, on first use, by `TourStateS`.
 */
@Component({
    selector: 'app-tour-host',
    standalone: true,
    imports: [NgIf, TourAskC, TourDialogC, TourCoachC, TourExplainC, TourFinishC],
    providers: [TourEngineS],
    template: `
        <app-tour-ask *ngIf="engine.asking"></app-tour-ask>
        <app-tour-dialog *ngIf="engine.dialogOpen"></app-tour-dialog>
        <app-tour-coach *ngIf="engine.run && !engine.explaining"></app-tour-coach>
        <app-tour-explain *ngIf="engine.explaining"></app-tour-explain>
        <app-tour-finish *ngIf="engine.finished"></app-tour-finish>
    `,
})
export class TourHostC implements ITourHost, OnInit, OnDestroy {
    private changes?: Subscription;

    constructor(public engine: TourEngineS, private cd: ChangeDetectorRef) {
    }

    ngOnInit(): void {
        this.changes = this.engine.changed.subscribe(() => this.cd.markForCheck());
    }

    ngOnDestroy(): void {
        this.changes?.unsubscribe();
    }

    ask(): void {
        this.engine.ask().then();
    }

    open(stepId?: string): void {
        this.engine.openDialog(stepId).then();
    }

    resume(stepId: string): void {
        this.engine.resume(stepId).then();
    }

    /** Explain mode, on or off : the top bar listens for its key, as this code loads on first use. */
    explain(): void {
        this.engine.explain(!this.engine.explaining);
    }
}
