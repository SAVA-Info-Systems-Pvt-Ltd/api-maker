import { Injectable, NgZone } from '@angular/core';
import { Subject } from 'rxjs';
import { EventCenterCS } from './event-center-c.s';

/** Something the types of the editors of code are made of changed. */
export interface IEditorTypesChange {
    /** When it changed (Date.now() of the panel) : an editor takes the files asked after it, not the ones before. */
    at: number;
    /** The type files to ask again : `utility`, the utility classes of the account. */
    sources: string[];
    /**
     * Where it was heard : a save of a page of this tab (`panel`), which the server tells the other tabs only ; or the
     * server (`live`) : another tab, another person, the local client, an IDE of any tab.
     */
    from: 'panel' | 'live';
}

/** The folder of the utility classes in the repository the server writes the items into (`/repo/src/utility_classes/…`). */
const UTILITY_FOLDER = /^\/?(?:repo\/)?src\/utility_classes\//;

/** Whether files the server sent (`BROWSER_DATA_MODIFIED_IN_DATABASE`, by their paths) are files of utility classes. */
export function touchesUtilityClasses(folder: any): boolean {
    if (!folder || typeof folder !== 'object') return false;
    return Object.keys(folder).some(path => UTILITY_FOLDER.test(path));
}

/**
 * What the editors of code of the panel hear when the account saves what their types are made of : a utility class
 * saved (made, changed, removed) gives every editor of every page its new declarations and the names it holds, in
 * every language — not only the editor of the page which saved it, nor only the next editor to open.
 *
 * A save of a page of this tab says it here (FEStoreCS) ; the saves the server tells of (the other tabs, the local
 * client, an IDE, which the server tells every tab of) come with their files. MonacoEditorC asks its page for the files
 * again (REFRESH_TYPES), IdeCS reads the files of the repository again for a save of this tab.
 */
@Injectable({ providedIn: 'root' })
export class EditorTypesCS {
    readonly changed$ = new Subject<IEditorTypesChange>();

    constructor(eventCenterCS: EventCenterCS, ngZone: NgZone) {
        eventCenterCS.dataChangedInDatabase.subscribe((folder: any) => {
            if (touchesUtilityClasses(folder)) ngZone.run(() => this.utilityClassesChanged('live'));
        });
    }

    /** A utility class was saved, made or removed : every editor asks its types of the utility classes again. */
    utilityClassesChanged(from: IEditorTypesChange['from'] = 'panel') {
        this.changed$.next({
            at: Date.now(),
            sources: ['utility'],
            from,
        });
    }
}
