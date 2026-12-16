import { Injectable } from '@angular/core';
import * as _ from 'lodash';
import { ELocalStorage } from '../../../../common/app/enums/ELocalStorage';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { ISupportedAPIParam } from '../../../assets/schema-types/types';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import {
    buildApiTestingResponseExcerpt,
    EApiTestingStateKind,
    EApiTestingStateScope,
    getApiTestingTargetKey,
    IApiTestingStateTarget,
} from '../../enums/shared/EApiTestingState';
import { IApiTestingState, IApiTestingState_P } from '../../interfaces/shared/models/IApiTestingState';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { ApiTestingStateS } from '../models/api-testing-state.s';

/** What "applyRequestToApi" could not put back, so the dialog can say what the user is looking at. */
export interface IApiTestingApplyReport {
    /** Human readable sentences, e.g. 'Header "x-tenant" is not part of this API any more.'. */
    skipped: string[];
    /** Nothing of the request could be restored, so the state is of no use here. */
    isEmpty: boolean;
}

/**
 * Turns a tab of the API Testing page into a stored state and back.
 *
 * Both directions live here rather than in the page, because "what makes up a request" has to be answered exactly
 * the same way when a state is recorded and when it is applied — a field captured but never applied would silently
 * do nothing, and the page is far too big to keep the two ends in step by hand.
 *
 * Applying never throws and never refuses: the whole point of a state is that it outlives the API it was taken
 * from, so anything which is no longer there is reported and skipped, and whatever still fits is applied.
 */
@Injectable({ providedIn: 'root' })
export class ApiTestingStateUtilsS {
    /**
     * Whether the page records what it sends. Kept in the browser rather than on the account, because it says how
     * this person wants this browser to behave and is not a property of the project.
     */
    private readonly recordingStorageKey = ELocalStorage.API_TESTING_HISTORY_RECORDING;

    constructor(private authCS: AuthCS<IUser>,
                private apiTestingStateS: ApiTestingStateS) {
    }

    public isRecordingEnabled(): boolean {
        return localStorage.getItem(this.recordingStorageKey) !== 'false';
    }

    public setRecordingEnabled(enabled: boolean) {
        localStorage.setItem(this.recordingStorageKey, enabled ? 'true' : 'false');
    }

    /**
     * Writes down what was just sent.
     *
     * Deliberately silent about its own failures: recording is a side effect of testing an API, and a page which
     * started reporting errors because its history could not be written would be worse than a page without one.
     * It is also not awaited by the send, so a slow write never delays the response the user is waiting for.
     */
    public async recordSentRequest(tab: IAPIListTab): Promise<void> {
        try {
            if (!tab?.api || !tab?.apiCategory || !this.isRecordingEnabled()) return;

            const state = this.captureFromTab(tab, EApiTestingStateKind.AUTO, false);
            if (!state.targetKey) return; // Nothing identifiable was selected, so it could never be listed again.

            state.user = this.authCS.getUserId();
            await this.apiTestingStateS.post<IApiTestingState>(<any>state).toPromise();
        } catch (e) {
            console.log('Unable to record this request in the API testing history.', e);
        }
    }

    /**
     * The response body of a state as one piece of text, with the cut of a truncated one spelled out.
     *
     * The marker is part of the text rather than a separate element of the dialog so that copying the preview
     * copies the fact that something is missing as well.
     */
    public getResponseBodyOfState(state: IApiTestingState): string {
        const response = state?.response;
        if (!response) return '';
        if (!response.truncated) return response.head || '';

        const omitted = response.omittedLines || 0;
        return [
            response.head || '',
            '',
            `/* ${omitted} line${omitted === 1 ? '' : 's'} of this response were not recorded. Save a state to keep the whole body. */`,
            '',
            response.tail || '',
        ].join('\n');
    }

    // <editor-fold desc="Capture">

    /**
     * The identity part of a state: which item of which category the tab is pointed at.
     *
     * "apiOverride" asks the same question about an API which is in the list but is not the selected one, which is
     * how a state is matched back to its API when one is applied.
     */
    public getTargetOfTab(tab: IAPIListTab, apiOverride?: ISupportedAPI): IApiTestingStateTarget {
        const api: ISupportedAPI = apiOverride || tab?.api;
        return {
            apiCategory: tab?.apiCategory?.id,
            apiGuid: api?.guid,
            apiIdentifier: api?.id ? `${api.id}` : undefined,
            apiName: api?.name,
            instanceName: tab?.instance?.name,
            databaseName: tab?.database?.db,
            collectionName: tab?.collection?.name,
            eventName: tab?.amEvent?.name,
            eventListenerName: api?.eventListenerName,
        };
    }

    /** The key the states of the currently selected item are listed under. Empty when nothing is selected. */
    public getTargetKeyOfTab(tab: IAPIListTab): string {
        if (!tab?.api || !tab?.apiCategory) return '';
        return getApiTestingTargetKey(this.getTargetOfTab(tab));
    }

    /**
     * Everything needed to send this request again.
     *
     * "keepWholeResponse" is what tells the two kinds of state apart: a state the user saves on purpose keeps the
     * whole response body, the recorder keeps only the two ends of it.
     */
    public captureFromTab(tab: IAPIListTab, kind: EApiTestingStateKind, keepWholeResponse: boolean): IApiTestingState_P {
        const api: ISupportedAPI = tab?.api;
        const target = this.getTargetOfTab(tab);

        const state: IApiTestingState_P = {
            ...target,
            kind,
            scope: EApiTestingStateScope.PERSONAL,
            targetKey: getApiTestingTargetKey(target),
            name: this.getGeneratedName(tab),
            savedByName: this.authCS.gUser?.name || this.authCS.gUser?.email,

            apiUrl: api?.url,
            requestMethod: <any>api?.requestMethod,

            testHook: !!tab?.testHook,
            insDbColHookType: tab?.insDbColHookType,
            selectedVersionName: api?.selectedVersionHookTesting?.name || api?.selectedVersion?.name,
            selectedHookName: api?.selectedVersionHook?.name,

            headers: this.cloneParams(api?.headers),
            params: this.cloneParams(api?.params),
            queryParams: this.cloneParams(api?.queryParams),
            reqBodyFormData: this.cloneParams(api?.reqBodyFormData),
            reqBody: this.getRequestBodyOfTab(tab),
            requestBodyType: <any>api?.requestBodyType,
            code: this.getCodeOfTab(tab),

            response: this.captureResponse(tab, keepWholeResponse),
        };

        return state;
    }

    /**
     * The body of the request as it is on screen.
     *
     * The body editor is the source of truth while the tab is open — "api.reqBody" is only what the API was loaded
     * with — so what the user typed is preferred and the loaded value is the fallback for the tabs which have no
     * body editor at all.
     */
    private getRequestBodyOfTab(tab: IAPIListTab): string {
        try {
            const fromEditor = tab?.editorBody?.getValue();
            if (fromEditor !== undefined && fromEditor !== null && fromEditor !== '') return fromEditor;
        } catch (e) {
            // A disposed editor throws rather than answering, and a missing body is not worth failing a send over.
        }
        return tab?.api?.reqBody;
    }

    private getCodeOfTab(tab: IAPIListTab): string {
        try {
            return tab?.editorCode?.getValue() || tab?.api?.code || '';
        } catch (e) {
            return tab?.api?.code || '';
        }
    }

    /**
     * What came back, cut down to what is stored.
     *
     * The status comes from the axios response the page kept, which is there for a failed request just as much as
     * for a successful one — a state which recorded a 500 is often the interesting one.
     */
    private captureResponse(tab: IAPIListTab, keepWholeResponse: boolean) {
        const axiosResponse: any = tab?.axiosResponse;
        const excerpt = buildApiTestingResponseExcerpt(tab?.response || '', keepWholeResponse);

        return {
            status: axiosResponse?.status,
            statusText: axiosResponse?.statusText,
            contentType: tab?.responseContentType,
            duration: tab?.duration,
            ...excerpt,
        };
    }

    /**
     * Name of an automatically recorded state.
     *
     * It is what the list shows when the user has not named it, so it says what was run rather than when: the time
     * is a column of its own, and a list of timestamps is unreadable.
     */
    public getGeneratedName(tab: IAPIListTab): string {
        const api: ISupportedAPI = tab?.api;
        const method = api?.requestMethod ? `${api.requestMethod} ` : '';
        const name = api?.name || api?.url || 'Request';
        return `${method}${name}${tab?.testHook ? ' (hook)' : ''}`;
    }

    /**
     * Params are stored as they are, minus the fields the page computes for its own grid.
     *
     * "valueTemp" is kept: for the authorization headers that is the readable label the user picked (an API user, a
     * secret), and dropping it would make a restored state show a token with no clue which one it is.
     */
    private cloneParams(params: ISupportedAPIParam[]): ISupportedAPIParam[] {
        return (params || []).map((param) => {
            const clone: ISupportedAPIParam = { ...param };
            delete clone.isChecked;
            delete clone.id;
            return clone;
        });
    }

    // </editor-fold>

    // <editor-fold desc="Apply">

    /**
     * The API of the loaded list which a state was recorded against.
     *
     * Matched on the very key the state was filed under, so a state can never land on a neighbouring API of the
     * same collection. The name is the fallback, which covers the API that was deleted and created again: it has a
     * new guid, so its key changed, but to the user it is still the same API.
     */
    public findApiOfState(tab: IAPIListTab, state: IApiTestingState): ISupportedAPI {
        const apiList: ISupportedAPI[] = tab?.apiList || [];
        if (!state || !apiList.length) return undefined;

        const byKey = apiList.find(api => getApiTestingTargetKey(this.getTargetOfTab(tab, api)) === state.targetKey);
        if (byKey) return byKey;

        return _.find(apiList, o => !!state.apiName && o.name === state.apiName);
    }

    /**
     * Puts the request of a state back onto the API which is selected right now.
     *
     * Values are matched by the name of the param, never by position: an API gains and loses headers over time, so
     * the third header of a state is not the third header of the API any more. A param of the state which the API
     * does not have is added when the API accepts free params ("autoAdd..."), and reported as skipped when it does
     * not — that is the case which the user has to know about, because the request will behave differently.
     */
    public applyRequestToApi(state: IApiTestingState, api: ISupportedAPI, tab: IAPIListTab): IApiTestingApplyReport {
        const report: IApiTestingApplyReport = {
            skipped: [],
            isEmpty: true,
        };
        if (!state || !api) {
            report.skipped.push('There is no API selected to apply this state to.');
            return report;
        }

        // An API freshly picked by the state has no grids yet : applyParams skips a missing array without a word,
        // and the request looked applied while the page showed empty grids.
        api.headers = api.headers || [];
        api.params = api.params || [];
        api.queryParams = api.queryParams || [];
        api.reqBodyFormData = api.reqBodyFormData || [];

        const applied = {
            header: this.applyParams(state.headers, api.headers, api.autoAddHeaders, 'Header', report),
            param: this.applyParams(state.params, api.params, api.autoAddParams, 'Param', report),
            query: this.applyParams(state.queryParams, api.queryParams, api.autoAddQueryParams, 'Query param', report),
            form: this.applyParams(state.reqBodyFormData, api.reqBodyFormData, api.autoAddReqBodyFormData, 'Form field', report),
        };

        let appliedAnything = applied.header || applied.param || applied.query || applied.form;

        // Body
        if (state.reqBody !== undefined && state.reqBody !== null) {
            if (api.isHavingBody) {
                api.reqBody = state.reqBody;
                this.setEditorValue(tab?.editorBody, state.reqBody);
                appliedAnything = true;
            } else if (state.reqBody !== '') {
                report.skipped.push('This API does not take a request body any more, so the saved body was left out.');
            }
        }

        // Body type — only when the API still offers the one which was recorded.
        if (state.requestBodyType) {
            if ((api.requestBodyTypeSupported || []).indexOf(<any>state.requestBodyType) >= 0) {
                api.requestBodyType = <any>state.requestBodyType;
            } else {
                report.skipped.push(`This API does not support a "${state.requestBodyType}" body any more.`);
            }
        }

        // Code of the editor. Only for the categories whose code is part of the request; for the rest the editor
        // shows the code which is live in the database and overwriting it would look like an unsaved change.
        if (state.code && this.isCodePartOfRequest(state.apiCategory)) {
            this.setEditorValue(tab?.editorCode, state.code);
            appliedAnything = true;
        }

        report.isEmpty = !appliedAnything;
        return report;
    }

    /**
     * The categories where the editor holds the code which is about to run, so restoring a state has to restore it.
     *
     * For an instance or a system API the editor shows a hook instead, which belongs to the row and not to the
     * request, so it is left alone unless the tab is explicitly testing a hook.
     */
    private isCodePartOfRequest(apiCategory: string): boolean {
        return apiCategory === EAPICategory.CUSTOM_APIS
            || apiCategory === EAPICategory.EVENTS
            || apiCategory === EAPICategory.SCHEDULERS
            || apiCategory === EAPICategory.MIGRATION_SCRIPT
            || apiCategory === EAPICategory.PROCESS_INITIALIZER
            || apiCategory === EAPICategory.WEB_SOCKET_EVENT_CAN_USER_CONNECT_CODE
            || apiCategory === EAPICategory.TOKEN_GENERATORS
            || apiCategory === EAPICategory.INSTANCE_HOOKS
            || apiCategory === EAPICategory.DATABASE_HOOKS
            || apiCategory === EAPICategory.COLLECTION_HOOKS;
    }

    /** Returns whether at least one value was put back. */
    private applyParams(saved: ISupportedAPIParam[], target: ISupportedAPIParam[], autoAddNew: boolean,
        label: string, report: IApiTestingApplyReport): boolean {
        if (!saved?.length || !target) return false;

        let appliedAny = false;
        for (const savedParam of saved) {
            if (!savedParam?.name) continue;

            const existing = _.find(target, o => o.name === savedParam.name);
            if (existing) {
                // Only the value travels. Everything else (type, whether it is required, whether the key can be
                // edited) describes the API as it is today and must keep winning over a state from last month.
                if (!existing.readonlyValue) {
                    existing.value = savedParam.value;
                    existing.valueTemp = savedParam.valueTemp;
                    appliedAny = true;
                }
                continue;
            }

            if (autoAddNew) {
                // A row added here never went through the grid's setter, which is what ticks a row : an unticked row
                // is left out of the request, so the restored param looked applied and was never sent.
                target.push({
                    ...savedParam,
                    isChecked: savedParam.isChecked ?? true,
                });
                appliedAny = true;
            } else {
                report.skipped.push(`${label} "${savedParam.name}" is not part of this API any more.`);
            }
        }

        // The page keeps one empty row at the bottom of the grids which accept free entries, and pushing saved
        // params in front of it is fine, but two empty rows would show up if the state carried one as well.
        this.removeDuplicateEmptyRows(target);
        return appliedAny;
    }

    private removeDuplicateEmptyRows(params: ISupportedAPIParam[]) {
        if (!params) return;
        const emptyIndexes: number[] = [];
        params.forEach((param, index) => {
            if (!param?.name && !param?.value) emptyIndexes.push(index);
        });
        // Keep the last one, drop the rest.
        emptyIndexes.slice(0, -1).reverse().forEach(index => params.splice(index, 1));
    }

    private setEditorValue(editor: any, value: string) {
        try {
            if (editor) editor.setValue(value || '');
        } catch (e) {
            // The editors are iframes which may not be up yet. The value is on the api object either way, so the
            // request is correct even when the editor did not take it.
        }
    }

    // </editor-fold>

    /** A one line description of what a state was pointed at, for the header of the dialog & for the list. */
    public getTargetLabel(state: IApiTestingState): string {
        if (!state) return '';
        const parts = [
            state.instanceName,
            state.databaseName,
            state.collectionName,
            state.eventName,
            state.eventListenerName,
        ].filter(o => !!o);
        parts.push(state.apiName || state.apiIdentifier || '');
        return parts.filter(o => !!o).join(' › ');
    }
}
