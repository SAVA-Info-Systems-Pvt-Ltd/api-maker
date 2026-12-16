import { ChangeDetectorRef, Component, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { MonacoEditorC } from '../../../../../../../common/app/components/monaco-editor/monaco-editor.c';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../../common/app/services/notification-c.s';
import { CM_NO_UNDO, cmAction, cmStrong, confirmDelete, confirmMessage } from '../../../../../../../common/app/utils/confirm-message';
import { EMonacoLanguage } from '../../../../../enums/shared/EMonacoLanguage';
import {
    API_TESTING_STATE_RESPONSE_EXCERPT_LINES,
    EApiTestingStateKind,
    EApiTestingStateScope,
} from '../../../../../enums/shared/EApiTestingState';
import {
    EApiTestingStatesFilter,
    EApiTestingStateView,
    IApiTestingStatesConfig,
} from '../../../../../interfaces/pages/api-testing/IApiTestingStatesDialog';
import { IApiTestingState, IApiTestingState_P } from '../../../../../interfaces/shared/models/IApiTestingState';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { ApiTestingStateS } from '../../../../../services/models/api-testing-state.s';
import { ApiTestingStateUtilsS } from '../../../../../services/utils/api-testing-state-utils.s';

import { editor } from '../../../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

declare let moment: any;

/** More than one page can be alive at a time (the testing page is also embedded as a modal), so ids are unique. */
let modalCounter = 0;

/**
 * The recorded states of the API Testing page: every request which was sent, plus the ones the user kept under a
 * name, listed newest first and put back on the page in one click.
 *
 * The dialog owns the list, the preview and everything which writes a state. It does not own restoring one — that
 * means driving the category, instance, database, collection & API dropdowns of the page, which only the page can
 * do, so it calls back into it and reports what came back as "not applied".
 */
@Component({
    selector: 'app-api-testing-states',
    templateUrl: './api-testing-states.c.html',
    styleUrls: ['./api-testing-states.c.scss'],
})
export class ApiTestingStatesC {
    modalId = `idApiTestingStates${modalCounter++}`;

    EApiTestingStateKind = EApiTestingStateKind;
    EApiTestingStateScope = EApiTestingStateScope;
    EApiTestingStatesFilter = EApiTestingStatesFilter;
    EApiTestingStateView = EApiTestingStateView;
    excerptLines = API_TESTING_STATE_RESPONSE_EXCERPT_LINES;

    config: IApiTestingStatesConfig;
    loading = {
        list: false,
        detail: false,
        action: false,
    };

    items: IApiTestingState[] = [];
    visibleItems: IApiTestingState[] = [];
    selected: IApiTestingState;
    /** The selected row with its big fields, fetched on selection. */
    selectedFull: IApiTestingState;

    filterText = '';
    filter: EApiTestingStatesFilter = EApiTestingStatesFilter.ALL;
    view: EApiTestingStateView = EApiTestingStateView.REQUEST;
    /** Lists the states of every API instead of only the one which is open. */
    showAllApis = false;

    /** What the last apply could not restore. Shown until the next selection. */
    applyReport: string[] = [];

    // ==== the "save this request" form ====
    isSaveFormOpen = false;
    /** Set when the form is renaming an existing state instead of saving the request which is on screen. */
    editingState: IApiTestingState;
    form: { name: string; description: string; scope: EApiTestingStateScope } = {
        name: '',
        description: '',
        scope: EApiTestingStateScope.PERSONAL,
    };

    isEditorLoaded = false;
    isEditorReady = false;
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        contextmenu: true,
        language: EMonacoLanguage.json,
    };

    @ViewChild('editorC') editorC: MonacoEditorC;

    constructor(public generalS: GeneralCS,
                public stateUtilsS: ApiTestingStateUtilsS,
                private stateS: ApiTestingStateS,
                private authCS: AuthCS<IUser>,
                private ns: NotificationCS,
                private confirmationService: ConfirmationService,
                private cd: ChangeDetectorRef) {
    }

    // <editor-fold desc="Open / load">

    async showModal(config: IApiTestingStatesConfig) {
        this.config = config;
        this.items = [];
        this.visibleItems = [];
        this.selected = undefined;
        this.selectedFull = undefined;
        this.filterText = '';
        this.filter = EApiTestingStatesFilter.ALL;
        this.view = EApiTestingStateView.REQUEST;
        this.applyReport = [];
        this.closeSaveForm();
        this.isEditorLoaded = true;

        $(`#${this.modalId}`).modal('show');
        await this.load();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    get targetKey(): string {
        return this.stateUtilsS.getTargetKeyOfTab(this.config?.tab);
    }

    /** Headline of the dialog: what the list is about. */
    get targetLabel(): string {
        const api = this.config?.tab?.api;
        return api?.name || api?.url || '';
    }

    async toggleAllApis() {
        this.showAllApis = !this.showAllApis;
        await this.load();
    }

    async refresh() {
        await this.load();
    }

    private async load() {
        this.loading.list = true;
        const keepId = this.selected?._id;
        try {
            const res = this.showAllApis
                ? await this.stateS.listAllStates().toPromise()
                : await this.stateS.listStatesOfTarget(this.targetKey).toPromise();
            this.items = res.data || [];
        } catch (e) {
            this.items = [];
            this.ns.showErrorFromResponse(e?.error || e, 'The recorded states could not be read.');
        }
        this.applyFilter();

        // Stay on the row the user was reading, when it survived the reload.
        const same = keepId && this.visibleItems.find(o => o._id === keepId);
        await this.select(same || this.visibleItems[0]);

        this.loading.list = false;
        this.cd.detectChanges();
    }

    // </editor-fold>

    // <editor-fold desc="Filter & selection">

    setFilter(filter: EApiTestingStatesFilter) {
        this.filter = filter;
        this.applyFilter();
        if (!this.visibleItems.includes(this.selected)) this.select(this.visibleItems[0]).then();
    }

    applyFilter() {
        const text = (this.filterText || '').toLowerCase().trim();

        this.visibleItems = this.items.filter((item) => {
            if (!this.matchesFilter(item)) return false;
            if (!text) return true;

            const haystack = `${item.name} ${item.description || ''} ${item.apiName || ''} ${item.apiUrl || ''} `
                + `${item.requestMethod || ''} ${item.savedByName || ''} ${item.response?.status || ''}`;
            return haystack.toLowerCase().includes(text);
        });
    }

    private matchesFilter(item: IApiTestingState): boolean {
        if (this.filter === EApiTestingStatesFilter.ALL) return true;
        if (this.filter === EApiTestingStatesFilter.HISTORY) return item.kind === EApiTestingStateKind.AUTO;
        if (this.filter === EApiTestingStatesFilter.SAVED) return item.kind === EApiTestingStateKind.SAVED;
        if (this.filter === EApiTestingStatesFilter.SHARED) return item.scope === EApiTestingStateScope.SHARED;
        if (this.filter === EApiTestingStatesFilter.FAVORITES) return !!item.isFavorite;
        return true;
    }

    clearFilter() {
        this.filterText = '';
        this.applyFilter();
    }

    getCount(filter: EApiTestingStatesFilter): number {
        const before = this.filter;
        this.filter = filter;
        const count = this.items.filter(o => this.matchesFilter(o)).length;
        this.filter = before;
        return count;
    }

    async select(item: IApiTestingState) {
        this.selected = item;
        this.selectedFull = undefined;
        this.applyReport = [];
        if (!item) {
            this.renderInEditor();
            return;
        }

        this.loading.detail = true;
        try {
            this.selectedFull = (await this.stateS.getFullState(item._id).toPromise()).data;
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'This state could not be read.');
        }
        this.loading.detail = false;
        this.renderInEditor();
        this.cd.detectChanges();
    }

    setView(view: EApiTestingStateView) {
        this.view = view;
        this.renderInEditor();
    }

    // </editor-fold>

    // <editor-fold desc="Preview">

    editorGenerated() {
        if (this.isEditorReady) return;
        this.isEditorReady = true;
        this.renderInEditor();
    }

    private renderInEditor() {
        if (!this.isEditorReady || !this.editorC) return;

        this.editorC.editorOptions = {
            readOnly: true,
            contextmenu: true,
            language: this.getLanguage(),
        };
        this.editorC.createEditor(this.getEditorContent());
    }

    private getLanguage(): string {
        if (this.view === EApiTestingStateView.CODE) return EMonacoLanguage.typescript;
        if (this.view === EApiTestingStateView.REQUEST) {
            return this.selectedFull?.requestBodyType === 'JSON' ? EMonacoLanguage.json : EMonacoLanguage.plaintext;
        }

        const contentType = (this.selectedFull?.response?.contentType || '').toLowerCase();
        if (contentType.indexOf('json') >= 0) return EMonacoLanguage.json;
        if (contentType.indexOf('xml') >= 0) return EMonacoLanguage.xml;
        if (contentType.indexOf('html') >= 0) return EMonacoLanguage.html;
        if (contentType.indexOf('yaml') >= 0) return EMonacoLanguage.yaml;
        return EMonacoLanguage.plaintext;
    }

    private getEditorContent(): string {
        const state = this.selectedFull;
        if (!state) return '';

        if (this.view === EApiTestingStateView.CODE) return state.code || '';
        if (this.view === EApiTestingStateView.REQUEST) return state.reqBody || '';
        return this.stateUtilsS.getResponseBodyOfState(state);
    }

    get hasBodyPreview(): boolean {
        return !!this.selectedFull?.reqBody;
    }

    get hasCodePreview(): boolean {
        return !!this.selectedFull?.code;
    }

    // </editor-fold>

    // <editor-fold desc="Apply">

    async apply(event: any, item: IApiTestingState) {
        this.generalS.stopPropagation(event);
        if (!item) return;

        this.loading.action = true;
        this.applyReport = [];
        try {
            // The list rows are projected, so the state is fetched in full before it is put back.
            const full = item._id === this.selectedFull?._id
                ? this.selectedFull
                : (await this.stateS.getFullState(item._id).toPromise()).data;

            this.applyReport = await this.config.onApply(full) || [];
            if (this.applyReport.length) this.ns.showWarning('The state was applied. Some parts of it no longer fit this API.');
            else this.ns.showSuccess('The state was applied to the page.');
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'This state could not be applied.');
        }
        this.loading.action = false;
        this.cd.detectChanges();
    }

    // </editor-fold>

    // <editor-fold desc="Save / edit">

    /** Opens the form on the request which is on the page right now. */
    openSaveFormForCurrentRequest() {
        if (!this.config?.tab?.api) {
            this.ns.showInfo('Select an API first, there is no request to save yet.');
            return;
        }
        this.editingState = undefined;
        this.form = {
            name: this.stateUtilsS.getGeneratedName(this.config.tab),
            description: '',
            scope: EApiTestingStateScope.PERSONAL,
        };
        this.isSaveFormOpen = true;
    }

    /** Opens the form on a row of the list: naming a recorded request, or renaming a saved one. */
    openSaveFormForState(event: any, item: IApiTestingState) {
        this.generalS.stopPropagation(event);
        if (!item) return;

        this.editingState = item;
        this.form = {
            name: item.kind === EApiTestingStateKind.SAVED ? item.name : `${item.name}`,
            description: item.description || '',
            scope: item.scope || EApiTestingStateScope.PERSONAL,
        };
        this.isSaveFormOpen = true;
    }

    closeSaveForm() {
        this.isSaveFormOpen = false;
        this.editingState = undefined;
    }

    async submitSaveForm() {
        const name = (this.form.name || '').trim();
        if (!name) {
            this.ns.showError('Please give this state a name.');
            return;
        }

        this.loading.action = true;
        try {
            if (await this.stateS.isSavedNameTaken(name, this.editingState?._id)) {
                this.ns.showError(`You already have a saved state called "${name}".`);
                this.loading.action = false;
                return;
            }

            if (this.editingState) await this.updateStateAsSaved(name);
            else await this.saveCurrentRequest(name);

            this.closeSaveForm();
            await this.load();
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'This state could not be saved.');
        }
        this.loading.action = false;
        this.cd.detectChanges();
    }

    /** A state saved on purpose keeps the whole response, so the request is captured again from the page. */
    private async saveCurrentRequest(name: string) {
        const state: IApiTestingState_P = this.stateUtilsS.captureFromTab(this.config.tab, EApiTestingStateKind.SAVED, true);
        state.name = name;
        state.description = (this.form.description || '').trim();
        state.scope = this.form.scope;
        state.user = <any>this.authCS.getUserId();

        await this.stateS.post<IApiTestingState_P>(state).toPromise();
        this.ns.showSuccess(this.form.scope === EApiTestingStateScope.SHARED
            ? 'Saved and shared. Commit the "API testing states" to git to hand it to the other users.'
            : 'Saved.');
    }

    private async updateStateAsSaved(name: string) {
        await this.stateS.saveAsNamedState(this.editingState._id, <IApiTestingState_P>{
            name,
            description: (this.form.description || '').trim(),
            scope: this.form.scope,
            savedByName: this.authCS.gUser?.name || this.authCS.gUser?.email,
        }).toPromise();

        this.ns.showSuccess(this.editingState.kind === EApiTestingStateKind.AUTO
            ? 'Kept under that name. Its response stays the excerpt which was recorded at the time.'
            : 'Saved.');
    }

    // </editor-fold>

    // <editor-fold desc="Row actions">

    async toggleFavorite(event: any, item: IApiTestingState) {
        this.generalS.stopPropagation(event);
        const isFavorite = !item.isFavorite;
        try {
            await this.stateS.toggleFavorite(item._id, isFavorite).toPromise();
            item.isFavorite = isFavorite; // keep the row where it is until the next reload, so the click reads as done.
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'This state could not be updated.');
        }
        this.cd.detectChanges();
    }

    async toggleScope(event: any, item: IApiTestingState) {
        this.generalS.stopPropagation(event);
        if (item.kind !== EApiTestingStateKind.SAVED) {
            this.ns.showInfo('Only a state saved under a name can be shared. Give it a name first.');
            return;
        }
        if (!this.isMine(item)) {
            this.ns.showInfo('This state belongs to another user, so it cannot be re-shared from here.');
            return;
        }

        const scope = item.scope === EApiTestingStateScope.SHARED ? EApiTestingStateScope.PERSONAL : EApiTestingStateScope.SHARED;
        try {
            await this.stateS.setScope(item._id, scope).toPromise();
            item.scope = scope;
            this.ns.showSuccess(scope === EApiTestingStateScope.SHARED
                ? 'Shared with every user. Commit the "API testing states" to git to hand it over.'
                : 'This state is personal again. Commit the "API testing states" to remove it from the repository.');
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'This state could not be updated.');
        }
        this.applyFilter();
        this.cd.detectChanges();
    }

    remove(event: any, item: IApiTestingState) {
        this.generalS.stopPropagation(event);
        if (!this.isMine(item)) {
            this.ns.showInfo('This state belongs to another user, so it cannot be removed from here.');
            return;
        }

        this.confirmationService.confirm({
            message: confirmDelete('saved state', item.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    await this.stateS.removeState(item._id).toPromise();
                    this.ns.showSuccess('Removed.');
                    await this.load();
                } catch (e) {
                    this.ns.showErrorFromResponse(e?.error || e, 'This state could not be removed.');
                }
            },
        });
    }

    clearHistory() {
        const target = this.targetKey;
        if (!target) return;

        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'danger',
                question: `${cmAction('Delete')} the ${cmStrong('recorded request history')} of this API?`,
                details: ['The states you saved under a name are kept.'],
                warning: CM_NO_UNDO,
            }),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                try {
                    await this.stateS.clearAutoStatesOfTarget(target).toPromise();
                    this.ns.showSuccess('The recorded history was removed.');
                    await this.load();
                } catch (e) {
                    this.ns.showErrorFromResponse(e?.error || e, 'The history could not be removed.');
                }
            },
        });
    }

    /**
     * Turns the automatic recording off for this browser.
     *
     * Offered right where the history is read, because that is when somebody decides they do not want one — for a
     * page which is being used to hammer an API, or simply out of taste.
     */
    get isRecordingEnabled(): boolean {
        return this.stateUtilsS.isRecordingEnabled();
    }

    toggleRecording() {
        const enabled = !this.stateUtilsS.isRecordingEnabled();
        this.stateUtilsS.setRecordingEnabled(enabled);
        if (enabled) this.ns.showSuccess('Every request you send is recorded again.');
        else this.ns.showInfo('Requests are no longer recorded. The states you saved under a name are kept.');
    }

    async copyResponse() {
        const copied = await this.generalS.copyToClipboard(this.getEditorContent());
        if (copied) this.ns.showSuccess('Copied to the clipboard.');
        else this.ns.showError('Could not copy to the clipboard.');
    }

    // </editor-fold>

    // <editor-fold desc="Row rendering">

    isMine(item: IApiTestingState): boolean {
        return !!item && `${item.user}` === `${this.authCS.getUserId()}`;
    }

    /** Colours the status pill the way a browser devtools panel does, so a failure is visible without reading it. */
    getStatusClass(item: IApiTestingState): string {
        const status = item?.response?.status;
        if (!status) return 'ats-status-none';
        if (status < 300) return 'ats-status-ok';
        if (status < 400) return 'ats-status-redirect';
        if (status < 500) return 'ats-status-client';
        return 'ats-status-server';
    }

    getMethodClass(item: IApiTestingState): string {
        return `ats-method-${(item?.requestMethod || 'get').toLowerCase()}`;
    }

    getRelativeTime(date: any): string {
        if (!date) return '';
        return moment(date).fromNow();
    }

    getSize(item: IApiTestingState): string {
        const bytes = item?.response?.sizeBytes;
        if (!bytes && bytes !== 0) return '';
        if (bytes < 1024) return `${bytes} B`;
        if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
        return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    }

    /** Params are shown as a plain table, so the empty rows the page keeps at the bottom are left out. */
    getFilledParams(params: any[]): any[] {
        return (params || []).filter(o => o?.name);
    }

    trackById(index: number, item: IApiTestingState) {
        return item?._id || index;
    }

    // </editor-fold>
}
