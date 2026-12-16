import { Injectable } from '@angular/core';
import { Subject } from 'rxjs';
import { IGitItemHistoryConfig } from '../../../src/app/interfaces/pages/git/IGitItemHistory';

/**
 * The history dialog of the whole panel (one `app-git-item-history` in the root of the app, AppC) : what has no dialog
 * of its own opens it, the IDE of the code editors (which is in no module of the dialog) for the history of a file.
 */
@Injectable({ providedIn: 'root' })
export class GitHistoryDialogCS {
    readonly open$ = new Subject<IGitItemHistoryConfig>();

    show(config: IGitItemHistoryConfig) {
        this.open$.next(config);
    }
}
