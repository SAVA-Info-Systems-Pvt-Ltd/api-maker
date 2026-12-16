import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnChanges, OnDestroy, OnInit } from '@angular/core';
import { Subscription } from 'rxjs';
import { ELogItemKind, LogAccessS } from '../../../services/utils/log-access.s';

/**
 * The "View logs" button of a grid row (or of a tree node).
 *
 * It shows only when the log profile writes logs for the item, and it is a real link : it opens the Log
 * Explorer on the logs of that item in a new tab, most recent first, and a middle click or "copy link" works
 * like on any link. The row under it is neither selected nor opened by the click.
 *
 * With `label` it is a text link instead of an icon button, for places which are not a grid row.
 *
 *     <app-log-link kind="CUSTOM_API" [name]="dataItem.name"></app-log-link>
 */
@Component({
    selector: 'app-log-link',
    template: `
        <a *ngIf="url" [href]="url" target="_blank" rel="noopener"
           [ngClass]="label ? 'g-log-link' : 'g-action g-action--teal'"
           (click)="onClick($event)" (dblclick)="$event.stopPropagation()"
           [pTooltip]="tooltip" [tooltipPosition]="tooltipPosition">
            <i class="fas fa-file-alt"></i><ng-container *ngIf="label">{{ label }}</ng-container>
        </a>
    `,
    // The host takes no box of its own : the button is laid out by the row of actions it sits in, and a row
    // without logs has no gap where the button would be.
    styles: [':host { display: contents; }'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class LogLinkC implements OnInit, OnChanges, OnDestroy {
    @Input() kind: ELogItemKind | keyof typeof ELogItemKind;
    /** Name of the item as the log profile knows it, see ILogItem. */
    @Input() name: string;
    /** EAPIId of a system API or of an instance API. */
    @Input() apiId: string;
    @Input() instanceName: string;
    @Input() databaseName: string;
    @Input() collectionName: string;

    @Input() label: string;
    @Input() tooltip = 'View logs';
    @Input() tooltipPosition = 'left';

    /** Set while logging is on for the item, `null` otherwise. */
    url: string = null;

    private subscription: Subscription;

    constructor(
        private logAccessS: LogAccessS,
        private cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit(): void {
        this.subscription = this.logAccessS.state.subscribe(() => {
            this.update();
            this.cd.markForCheck();
        });
        this.logAccessS.ensureFresh();
    }

    ngOnChanges(): void {
        this.update();
    }

    ngOnDestroy(): void {
        this.subscription?.unsubscribe();
    }

    /** The click is for the link only : the row is not selected, and a double click opens one tab, not two. */
    onClick(event: MouseEvent) {
        event.stopPropagation();
        if (event.detail > 1) event.preventDefault();
    }

    private update() {
        const item = {
            kind: <ELogItemKind> this.kind,
            name: this.name,
            apiId: this.apiId,
            instanceName: this.instanceName,
            databaseName: this.databaseName,
            collectionName: this.collectionName,
        };
        this.url = this.logAccessS.isEnabled(item) ? this.logAccessS.urlOf(item) : null;
    }
}
