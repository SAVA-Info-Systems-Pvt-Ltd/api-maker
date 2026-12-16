import { Component, EventEmitter, Input, Output, ViewChild } from '@angular/core';
import { EGitSyncType } from '../../../../src/app/enums/shared/git/EGitSyncType';
import { IGitFileHistory } from '../../../../src/app/interfaces/shared/git/IGitFileHistory';
import { GitItemHistoryC } from './git-item-history.c';

/**
 * The git history icon, along with the dialog it opens.
 *
 * This exists so that putting the history on a screen is one tag in its header instead of an import, a ViewChild, a
 * method & a dialog element:
 *
 *     <app-git-history-btn [gitSyncType]="EGitSyncType.CUSTOM_APIS" [itemId]="api._id" [name]="api.name"
 *                          [preferredFile]="'.config.ts'" (reverted)="reload()"></app-git-history-btn>
 *
 * The button hides itself until there is an "itemId", because an item which was never saved has no history.
 */
@Component({
    selector: 'app-git-history-btn',
    template: `
        <!-- The screens which lay their header icons out with "float-right" put that class on this very tag, so the
             icon takes part in that layout instead of being wrapped in another box. -->
        <span *ngIf="itemId || guid" (click)="showHistory()" class="cursor-pointer" [class.mr-1]="!noMargin"
              [style.font-size]="fontSize" [pTooltip]="tooltip" [tooltipPosition]="tooltipPosition" sava-no-dbl-click>
            <i class="fab fa-git-square text-success fa-fw"></i>
        </span>
        <app-git-item-history #gitItemHistoryC></app-git-item-history>
    `,
    styles: [`
        /* The icon is bigger than the 1em glyphs it sits next to in a header, and header actions are laid out as
           floats, which align on their TOP edge. On the inherited line-height of 1.5 that made the box of this icon
           ~1.5 times taller than its neighbours', so it hung visibly below them. Pin the box to the line box of the
           header (1.5em of the INHERITED font size, since the size of the glyph is set on the span inside) and centre
           the glyph in it, so the icon lines up whatever it is placed next to. */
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
export class GitHistoryBtnC {
    @Input() gitSyncType: EGitSyncType;
    @Input() itemId: string;
    /** Screens which build their own descriptors of a row know its guid rather than its "_id". */
    @Input() guid: string;
    /** One hook of a row of hooks : its own history (a hook is a folder of its own in git). */
    @Input() hookId: string;
    /** Shown in the header of the dialog. Falls back to the name the backend derived from the row. */
    @Input() name: string;
    /** File the dialog opens on, matched on the end of its path, e.g. ".config.ts". */
    @Input() preferredFile: string;
    @Input() tooltip: string = 'History';
    @Input() tooltipPosition: string = 'bottom';
    /**
     * Sits on the icon & never on the host: the host also carries the dialog, so a font size there would cascade
     * into the whole modal instead of only sizing the icon.
     */
    @Input() fontSize: string = '1.4em';
    @Input() noMargin: boolean = false;
    /** Left false on the screens which are read only, which hides "load into the editor". */
    @Input() canRestore: boolean = false;

    /** A version was loaded into the editor of the screen. Only fires when "canRestore" is on. */
    @Output() restore = new EventEmitter<{ content: string; filePath: string }>();
    /** A version was written back into the database, so the screen should reload its row. */
    @Output() reverted = new EventEmitter<IGitFileHistory>();

    @ViewChild('gitItemHistoryC') gitItemHistoryC: GitItemHistoryC;

    async showHistory() {
        await this.gitItemHistoryC.showModal({
            gitSyncType: this.gitSyncType,
            itemId: this.itemId,
            guid: this.guid,
            hookId: this.hookId,
            name: this.name,
            preferredFile: this.preferredFile,
            onRestore: !this.canRestore
                ? null
                : (content: string, filePath: string) => this.restore.emit({
                    content,
                    filePath,
                }),
            onReverted: (history: IGitFileHistory) => this.reverted.emit(history),
        });
    }
}
