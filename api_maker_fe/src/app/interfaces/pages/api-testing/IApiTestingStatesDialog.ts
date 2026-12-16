import { IApiTestingState } from '../../shared/models/IApiTestingState';
import { IAPIListTab } from '../../shared/pages/api-list/IAPIListTab';

/** What the API Testing page hands to the states dialog when it opens it. */
export interface IApiTestingStatesConfig {
    /** The tab the dialog reads the current request from & applies a state back onto. */
    tab: IAPIListTab;

    /**
     * Puts a state back on the page.
     *
     * The dialog does not do this itself: restoring a state can mean switching the category, the instance, the
     * database, the collection and the API before the request can be filled in at all, and only the page owns
     * those dropdowns. It answers with what it could not restore, which the dialog then shows.
     */
    onApply: (state: IApiTestingState) => Promise<string[]>;
}

/** Which rows of the list are on screen. */
export enum EApiTestingStatesFilter {
    ALL = 'ALL',
    /** Automatically recorded requests. */
    HISTORY = 'HISTORY',
    /** Saved under a name, whoever they belong to. */
    SAVED = 'SAVED',
    /** Saved and shared with everybody — the ones which travel with the repository. */
    SHARED = 'SHARED',
    FAVORITES = 'FAVORITES',
}

/** Which part of the selected state the right hand pane is showing. */
export enum EApiTestingStateView {
    REQUEST = 'REQUEST',
    RESPONSE = 'RESPONSE',
    CODE = 'CODE',
}
