import { Component, EventEmitter, Input, Output, ViewChild } from '@angular/core';
import { IApiTestingState } from '../../../../../interfaces/shared/models/IApiTestingState';
import { IAPIListTab } from '../../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { ApiTestingStatesC } from './api-testing-states.c';

/**
 * The header icon of the API Testing page which opens the recorded states, along with the dialog it opens.
 *
 * Built the same way as "app-git-history-btn" which it sits next to: one tag in the header of the page instead of
 * an import, a ViewChild, a method & a dialog element, and the same sizing rules so the two icons line up.
 */
@Component({
    selector: 'app-api-testing-states-btn',
    template: `
        <!-- The header lays its icons out with "float-right", and the screens put that class on this very tag, so
             the icon takes part in that layout instead of being wrapped in another box. -->
        <span (click)="showStates()" class="cursor-pointer" [class.mr-1]="!noMargin"
              [style.font-size]="fontSize" [pTooltip]="tooltip" [tooltipPosition]="tooltipPosition" sava-no-dbl-click>
            <i class="fas fa-history text-warning fa-fw"></i>
        </span>
        <app-api-testing-states #apiTestingStatesC></app-api-testing-states>
    `,
    styles: [`
        /* Same box as the git history icon next to it: pin the host to the line box of the header and centre the
           glyph in it, so both icons sit on one line whatever size they are given. */
        :host {
            display: inline-flex;
            align-items: center;
            vertical-align: middle;
            min-height: 1.5em;
            line-height: 1;
        }

        :host > span {
            display: inline-flex;
            align-items: center;
            line-height: 1;
        }
    `],
})
export class ApiTestingStatesBtnC {
    /** The tab whose request is recorded & onto which a state is applied. */
    @Input() tab: IAPIListTab;
    @Input() tooltip: string = 'Request history & saved states';
    @Input() tooltipPosition: string = 'bottom';
    /**
     * Sits on the icon & never on the host: the host also carries the dialog, so a font size there would cascade
     * into the whole modal instead of only sizing the icon.
     */
    @Input() fontSize: string = '1em';
    @Input() noMargin: boolean = false;

    /**
     * Asks the page to put a state back. The page owns the category / instance / database / collection / API
     * dropdowns, so it is the only place which can select what a state was recorded against.
     *
     * It answers with the list of things which could not be restored, which the dialog then shows.
     */
    @Output() applyState = new EventEmitter<{ state: IApiTestingState; done:(skipped: string[]) => void }>();

    @ViewChild('apiTestingStatesC') apiTestingStatesC: ApiTestingStatesC;

    async showStates() {
        await this.apiTestingStatesC.showModal({
            tab: this.tab,
            onApply: (state: IApiTestingState) => new Promise<string[]>((resolve) => {
                this.applyState.emit({
                    state,
                    done: (skipped: string[]) => resolve(skipped || []),
                });
            }),
        });
    }
}
