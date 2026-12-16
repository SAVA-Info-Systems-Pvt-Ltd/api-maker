import { ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef, EventEmitter, Input, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { EAPICategory } from 'common/app/enums/shared/EAPICategory';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { Subject } from 'rxjs';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { IModelBaseProps } from '../../../assets/schema-types/InterfaceProps';
import { ERequestMethod, IQueryFormat } from '../../../assets/schema-types/types';
import { EFormAction } from '../../enums/EFormAction';
import { EFormMode } from '../../enums/EFormMode';
import { EQueryParam } from '../../enums/EQueryParam';
import { IEventData, IFormDataInstance } from '../../enums/IFormDataInstance';
import { IUser } from '../../interfaces/shared/models/IUser';
import { IUtilityClasses, IUtilityClasses_P, IUtilityClasses_S } from '../../interfaces/shared/models/IUtilityClasses';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { IRefreshUtilityClass } from '../../interfaces/shared/pages/utility-classes/IRefreshUtilityClass';
import { AuthCS } from '../../services/auth-c.s';
import { ConstantsCS } from '../../services/constants-c.s';
import { EventCenterCS } from '../../services/event-center-c.s';
import { FEStoreCS } from '../../services/fe-store-c.s';
import { UtilityCS } from '../../services/fe-utility-c.s';
import { MonacoCS } from '../../services/monaco-c.s';
import { NavigationCS } from '../../services/navigation-c.s';
import { UtilityClassesFormC } from '../utility-classes-form/utility-classes-form.c';
import { UtilityClassesNewAddModelC } from '../utility-classes-new-add-model/utility-classes-new-add-model.c';
import { IPrimeNGTreeBaseItem } from '../../interfaces/shared/plugins/primeng/IPrimeNGTreeBaseItem';
import { CodeLanguagesS, ICodeLanguage } from '../../../../src/app/services/utils/code-languages.s';
import { EVERY_CLASS, IUtilityClassChoice, choiceOfCode, classesOf, familyOf, familyOfChoice, pruneTree, utilityClassChoices } from './utility-class-languages';

/**
 * A utility class open in a tab of the page. A click shows a class in the tab which is not kept (`pinned` false) : the
 * next class clicked takes its place. A double click keeps the tab, and so do changes which are not saved.
 */
export interface IUtilityClassTab {
    _id: string;
    pinned: boolean;
}

@Component({
    selector: 'app-utility-classes-list',
    templateUrl: './utility-classes-list.c.html',
    styleUrls: ['./utility-classes-list.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [`
        .grid-height-in-modal { height: calc(100vh - 104px); }
        .card-height-in-modal { height: calc(100vh - 74px); }
        .tree-height-without-modal { height: calc(100vh - 90px); }
    `],
})
export class UtilityClassesListC implements OnInit, OnDestroy {
    @Input() projectType: string;
    @Input('hostAndPort') hostAndPort: string;
    @Input() isFromModal: boolean;
    @Input('layout') layout: any;
    /** The page hides the panel (its « button). */
    @Output() hide = new EventEmitter<void>();

    loading = {
        grid: false,
        tree: false,
    };

    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IUtilityClasses> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    dataItem: IFormDataInstance<IUtilityClasses> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IUtilityClasses[] = [];
    rowsMap: { [_id: string]: IUtilityClasses } = {};
    showAll: boolean = false;
    selectedRows: IUtilityClasses[] = [];
    selectedRowsTree: IPrimeNGTreeBaseItem[] = [];
    loadGridDataSubject = new Subject();
    @ViewChild('utilityClassesNewAddModelC') utilityClassesNewAddModelC: UtilityClassesNewAddModelC;

    utilityClassesForm: UtilityClassesFormC; // it will be set by layout.

    gridKey = IModelBaseProps._id;
    tab: IAPIListTab;
    heightClass: string;
    treeIsEdited: boolean = false;
    // expandedNode = undefined;
    EAPICategory = EAPICategory;

    // ── The page : the tabs of the classes and the tree of the panel ──────────
    /** The classes open in tabs (the page only, the modal has none) ; [activeClassId] is the one in the editor. */
    openTabs: IUtilityClassTab[] = [];
    activeClassId: string = null;
    /** What the search of the panel filters the tree (and the grid) by : a part of the path of a class. */
    search = '';
    readonly mac = /Mac|iPhone|iPad/.test(navigator.platform);
    private shownNodesKept: { nodes: any[]; search: string; family: string; rowsMap: object; shown: IPrimeNGTreeBaseItem[] };
    private shownRowsKept: { rows: IUtilityClasses[]; search: string; family: string; shown: IUtilityClasses[] };
    private leavesKept: { map: object; leaves: { [_id: string]: IPrimeNGTreeBaseItem } };
    private pathKept: { _id: string; map: object; ids: Set<string> };

    // ── The languages : which classes the list shows ───────────────────────────
    /** The languages the backend runs, each with its runtimes : read once. None until then, and every class is shown. */
    languages: ICodeLanguage[] = [];
    /** The choice of the filter ([`IUtilityClassChoice.value`]) : every class, or the classes of a language on a runtime. */
    languageFilter = EVERY_CLASS;
    /** The code of the editor the dialog was opened for, while the languages are not read yet : its classes are shown once they are. */
    private codeShown: { codeLanguage?: string; codeRuntime?: string };
    private choicesKept: { rows: IUtilityClasses[]; languages: ICodeLanguage[]; choices: IUtilityClassChoice[] };

    constructor(
        private elementRef: ElementRef<HTMLElement>,
        private feStoreCS: FEStoreCS,
        private generalS: GeneralCS,
        private navigationCS: NavigationCS,
        private notificationS: NotificationCS,
        private authCS: AuthCS<IUser>,
        public constantsCS: ConstantsCS,
        public eventCenterCS: EventCenterCS,
        public cd: ChangeDetectorRef,
        private monacoCS: MonacoCS,
        private utilityCS: UtilityCS,
        private monacoS: MonacoCS,
        private notificationCS: NotificationCS,
        private confirmationService: ConfirmationService,
        private codeLanguagesS: CodeLanguagesS,
    ) {
    }

    ngOnInit() {
        // The languages the backend runs, for the filter : another project has TypeScript only, and no filter.
        if (this.projectType !== 'AM') return;
        this.codeLanguagesS.languages().then((languages) => {
            this.languages = languages;
            if (this.codeShown) this.showClassesOf(this.codeShown.codeLanguage, this.codeShown.codeRuntime);
            this.cd.detectChanges();
        }).catch(() => undefined);
    }

    // It will be called from layout.
    async init() {
        if (this.isFromModal) this.heightClass = 'grid-height-in-modal';
        else this.heightClass = 'h-100';
        // The class of the address (a class opened in a new tab of the browser), read before a selection changes it.
        const classOfUrl = this.isFromModal ? null : new URLSearchParams(window.location.search).get(EQueryParam.utility_class);
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            this.treeIsEdited = false;
            if (data.action === EFormAction.UPDATED) {
                await this.loadGridDataApiCall();
                await this.loadTreeData();
                await this.reopenAfterReload();
                this.cd.detectChanges();
            }
        }));
        this.subscriptions.push(this.dataItem.eventChannel.subscribe(async (data: IEventData) => {
            await this.loadTreeData();
            await this.loadGridDataApiCall(data?.data?.data);
            // A class just added opens in a tab of its own.
            const addedId = data?.action === EFormAction.SAVED && this.dataItem.mode === EFormMode.ADD ? data?.data?.data?._id : undefined;
            await this.reopenAfterReload(addedId);
            this.cd.detectChanges();
        }));
        if (this.projectType === 'AM') {
            await this.loadGridAndTreeData();
            if (classOfUrl && this.rowsMap[classOfUrl]) await this.openClass(classOfUrl, true);
            else await this.expandFirstChildOfTree(this.treeNodes);
            this.cd.detectChanges();
        }
        this.loadGridDataSubject.pipe(debounceTime(300)).subscribe(async (data) => {
            if (!data) return;
            await this.loadGridDataApiCall();
            await this.loadTreeData();
            await this.reopenAfterReload();
        });
        this.subscriptions.push(this.eventCenterCS.utilityClasses.detectChanges.pipe(debounceTime(100)).subscribe(async () => {
            this.cd.detectChanges();
        }));

        this.subscriptions.push(this.eventCenterCS.utilityClasses.refreshGrid.subscribe((data: IRefreshUtilityClass) => {
            if (data?.tab) {
                this.tab = data.tab;
                this.utilityClassesForm.tab = this.tab;
            }
            this.loadGridDataSubject.next(Math.random());
        }));

        this.subscriptions.push(this.eventCenterCS.utilityClasses.removeRevertSave.subscribe(() => {
            this.selectedRowsTree[0].isEdited = false;
        }));

        this.subscriptions.push(this.eventCenterCS.utilityClasses.detectErrors.subscribe((data: IRefreshUtilityClass) => {
            if (data?.tab) {
                this.tab = data.tab;
                this.utilityClassesForm.tab = this.tab;
            }
            this.setStackErrorFlag();
            if (this.selectedRows?.[0]) {
                const item = this.selectedRows[0];
                const selectedItem = this.allTreeItemsMap[item?.folderPath + item?.name];
                if (window.location.pathname.startsWith('/utility/utility-classes/utility-classes-internal')) {
                    if (selectedItem && selectedItem?.label) this.generalS.setNewTitle(selectedItem.label, EAPICategory.UTILITY_CLASS);
                }
            }
            const preFix = this.generalS.getPrefixFromCategoryName(data?.tab?.apiCategory?.id) || '';
            this.utilityClassesForm.callFromList = preFix + ': ' + data.tab.api.name || '';
            this.cd.detectChanges();
        }));

        this.subscriptions.push(this.eventCenterCS.utilityClasses.updateUtility.subscribe(async (data: IUtilityClasses) => {
            if (!data) return;
            for (const row of this.rows) {
                if (row._id === data._id) {
                    row.isEdited = true;
                }
            }

            const treeNodesTemp = this.treeNodes;
            const allTreeItemsMapTemp = {};
            this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);

            const updatedRow = data.folderPath + data.name;
            for (const nodeKey of Object.keys(allTreeItemsMapTemp)) {
                if (nodeKey === updatedRow) {
                    const value: IPrimeNGTreeBaseItem = allTreeItemsMapTemp[nodeKey];
                    value.isEdited = true;
                }
            }
            this.treeNodes = treeNodesTemp;

            this.rows = [...this.rows];
            this.treeNodes = [...this.treeNodes];
            this.treeIsEdited = true;
            this.cd.detectChanges();
        }));
        this.subscriptions.push(this.eventCenterCS.utilityClasses.saveUtility.subscribe(async (data: any) => {
            await this.updateDataEitherRevertOrSave(data, 'fromGrid', 'Save');
            setTimeout(() => {
                this.rows = [...this.rows];
                this.treeNodes = [...this.treeNodes];
                this.cd.detectChanges();
            }, 500);
        }));
        // Only own the browser-tab title on the standalone Utility Classes page.
        // When embedded as a modal (e.g. on the API Testing page) this init() also runs,
        // and setting the title here would clobber the selected API's name on page load.
        if (!this.isFromModal) this.generalS.setNewTitle('Utility Classes');
    }

    async expandFirstChildOfTree(array: IPrimeNGTreeBaseItem[]) {
        array = array || [];
        // eslint-disable-next-line no-unreachable-loop
        for (const row of array) {
            row.expanded = true;
            if (row.children) await this.expandFirstChildOfTree(row.children);
            else {
                row.isSelected = true;
                this.leafSelected = true;
                // this.expandedNode = row._id;
                await this.clickUtilityClassPrimeNGTree(row.data._id);
                this.selectedRowsTree = [row];
            }
            break;
        }
    }

    /**
     * First load of the list. The rows and the tree are two API calls which do not need each other, so both go out
     * together, and the loader stays until both have answered.
     */
    async loadGridAndTreeData() {
        this.loading.tree = true;
        this.cd.detectChanges();
        try {
            await Promise.all([this.loadGridDataApiCall(), this.loadTreeData()]);
        } finally {
            this.loading.tree = false;
            this.cd.detectChanges();
        }
    }

    async loadGridDataApiCall(data?: any) {
        this.loading.grid = true;

        let res;
        if (this.projectType === 'AM') {
            const queryClasses: IQueryFormat = {
                find: <IUtilityClasses_P>{
                    user: <any>this.authCS.getUserId(),
                    active: true,
                },
                select: <IUtilityClasses_S>{
                    name: 1,
                    user: 1,
                    active: 1,
                    versions: 1,
                    utilityClassCode: 1,
                    folderPath: 1,
                    guid: 1,
                    codeLanguage: 1,
                },
                sort: <IUtilityClasses_S>{
                    name: 1,
                    folderPath: 1,
                },
            };
            if (this.showAll) delete queryClasses.find.active;
            res = await this.feStoreCS.queryUtilityClasses<any>(this.hostAndPort, queryClasses).toPromise();
        }

        if (res) {
            this.selectedRows = [];
            this.rows = res.data;
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
        }

        for (const row of this.rows) for (const versionRow of row.versions) versionRow.apiCodeStrBack = versionRow.apiCodeStr;

        this.setStackErrorFlag();
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async setStackErrorFlag() {
        for (const utilityClass of this.rows) {
            const decorations = [];
            utilityClass.hasStackError = this.monacoCS.highlightErrorInMonacoEditor(null, this.tab, utilityClass.name, decorations);
        }
        await this.setStackErrorFlagInTree(this.treeNodes);
    }

    async setStackErrorFlagInTree(array: IPrimeNGTreeBaseItem[]) {
        for (const row of array) {
            if (row.children) await this.setStackErrorFlagInTree(row.children);
            else {
                const decorations = [];
                if (this.monacoCS.highlightErrorInMonacoEditor(null, this.tab, row._id, decorations)) {
                    row.hasStackError = true;
                }
            }
        }
    }

    async add() {
        this.dataItem.formData = undefined;
        await this.resetThisUrl();
        this.dataItem.mode = EFormMode.ADD;
        // A class added while the list shows the classes of a language is written in that language, unless another one is chosen.
        this.dataItem.eventChannel.emit({
            action: EFormAction.OPEN_FORM_IN_ADD_MODE,
            data: { codeLanguage: this.languageChoice?.language || undefined },
        });
        this.utilityClassesNewAddModelC.showModal();
    }

    edit(data: IUtilityClasses) {
        this.data.mode = EFormMode.EDIT;
        this.data.formData = data;
        this.utilityClassesForm.tab = this.tab;
        this.data.eventChannel.emit({
            action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
            data: this.data.formData,
            tab: this.tab,
        });
    }

    async revertChange(
        event: any,
        revertData: IPrimeNGTreeBaseItem | IUtilityClasses,
        fromWhere: 'fromTree' | 'fromGrid',
    ) {
        this.generalS.stopPropagation(event);
        await this.updateDataEitherRevertOrSave(revertData, fromWhere, 'Revert');

        // update data @ utility form page
        const item = this.selectedRows[0];
        if (
            (fromWhere === 'fromTree' && (<IPrimeNGTreeBaseItem>revertData).data._id === item?._id)
            || (fromWhere === 'fromGrid' && revertData._id === item?._id)
        ) this.eventCenterCS.utilityClasses.revertUtilityRow.next(<any>item);

        this.revertSyncBetweenGridAndTree(fromWhere, revertData);

        setTimeout(() => {
            this.rows = [...this.rows];
            this.treeNodes = [...this.treeNodes];
            this.cd.detectChanges();
        }, 500);
    }

    private revertSyncBetweenGridAndTree(fromWhere: 'fromTree' | 'fromGrid', revertData: IPrimeNGTreeBaseItem | IUtilityClasses) {
        if (fromWhere === 'fromTree') {
            const treeItem: IPrimeNGTreeBaseItem = <any>revertData;
            treeItem.isEdited = false;
            this.rowsMap[treeItem.data._id].isEdited = false;
        } else if (fromWhere === 'fromGrid') {
            (<IUtilityClasses>revertData).isEdited = false;
            const utilObj: IUtilityClasses = <any>revertData;
            const treeMapId = `${utilObj.folderPath}${utilObj.name}`;
            this.allTreeItemsMap[treeMapId].isEdited = false;
        }
    }

    async saveChange(
        event: any,
        saveData: IPrimeNGTreeBaseItem | IUtilityClasses,
        fromWhere: 'fromTree' | 'fromGrid',
    ) {
        this.generalS.stopPropagation(event);

        this.loading.grid = true;
        let data: IUtilityClasses = <any>saveData;
        await this.updateDataEitherRevertOrSave(saveData, fromWhere, 'Save');

        if (fromWhere === 'fromTree') {
            const saveRow = this.rows.filter(a => a.folderPath + a.name === saveData._id);
            data = saveRow[0];
        }

        this.revertSyncBetweenGridAndTree(fromWhere, saveData);

        await this.saveVersionCode(data);

        // update data @ utility form page
        const item = this.selectedRows[0];
        if (
            (fromWhere === 'fromTree' && (<IPrimeNGTreeBaseItem>saveData).data._id === item?._id)
            || (fromWhere === 'fromGrid' && saveData._id === item?._id)
        ) this.eventCenterCS.utilityClasses.revertUtilityRow.next(<any>item);

        setTimeout(() => {
            this.rows = [...this.rows];
            this.treeNodes = [...this.treeNodes];
            this.cd.detectChanges();
        }, 500);

        await this.reloadTypes();
        this.loading.grid = false;
    }

    async saveVersionCode(tabTemp) {
        const active = _.find(tabTemp.versions, { isActive: true });

        if (this.projectType === 'AM') {
            const utilityClass: IUtilityClasses = <any>{};
            utilityClass.utilityClassCode = active.apiCodeStr;
            utilityClass.versions = tabTemp.versions;
            utilityClass.name = tabTemp.name;
            utilityClass.active = tabTemp.active;
            utilityClass._id = tabTemp._id;
            if (tabTemp.codeLanguage) utilityClass.codeLanguage = tabTemp.codeLanguage;

            try {
                await this.feStoreCS.putUtilityClasses(this.hostAndPort, utilityClass._id, utilityClass, { select: IModelBaseProps._id }).toPromise();
                this.notificationCS.showSuccess('Changes saved.');
            } catch (e) {
                this.notificationCS.showErrorMessageFromErrorObject(e);
                this.eventCenterCS.lastUtilityClassError = e.error;
                this.eventCenterCS.utilityClasses.detectChangesForm.next(Math.random());
            }
        }
    }

    async updateDataEitherRevertOrSave(
        updateData: IPrimeNGTreeBaseItem | IUtilityClasses,
        gridOrTree: 'fromGrid' | 'fromTree',
        revertOrSave: 'Revert' | 'Save',
    ) {
        // Update @ grid rows
        for (const row of this.rows) {
            if (
                (gridOrTree === 'fromTree' && row._id === (<IPrimeNGTreeBaseItem>updateData).data._id)
                || (gridOrTree === 'fromGrid' && row._id === updateData._id)
            ) {
                row.isEdited = false;
                if (revertOrSave === 'Revert') for (const rowVersion of row.versions) rowVersion.apiCodeStr = rowVersion.apiCodeStrBack;
                if (revertOrSave === 'Save') for (const rowVersion of row.versions) rowVersion.apiCodeStrBack = rowVersion.apiCodeStr;
            }
        }

        // Update @ tree nodes
        const treeNodesTemp = this.treeNodes;
        const allTreeItemsMapTemp = {};
        this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);

        let updatedRowId = '';
        if (gridOrTree === 'fromTree') updatedRowId = (<IPrimeNGTreeBaseItem>updateData)._id;
        else if (gridOrTree === 'fromGrid') updatedRowId = updateData._id;

        for (const nodeKey of Object.keys(allTreeItemsMapTemp)) {
            if (nodeKey === updatedRowId) {
                const value: IPrimeNGTreeBaseItem = allTreeItemsMapTemp[nodeKey];
                value.isEdited = false;
            }
        }
        this.treeNodes = treeNodesTemp;
    }

    async reloadTypes() {
        await this.removeExistingAndLoadFreshTypesInMonacoEditor();
    }

    async removeExistingAndLoadFreshTypesInMonacoEditor() {
        this.loading.grid = true;
        try {
            if (!this.tab.saveVersionCode) return;
            await this.monacoS.loadTypesInMonaco(this.hostAndPort, this.authCS.getUserId(), null);
        } catch (e) {
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsCS.utilityClassesS.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        this.loading.grid = true;
        try {
            let res;
            res = await this.feStoreCS.permanentDeleteUtilityClasses<IUtilityClasses>(this.hostAndPort, this.selectedRows[0]._id).toPromise();

            if (res) {
                this.notificationS.showSuccess(this.constantsCS.utilityClassesS.removePermanent);
                this.selectedRows = [];
                this.leafSelected = false;
                this.resetSelectedRows(); // make it 0 because currently selected row might not available.
                this.loadGridDataSubject.next(Math.random());
                this.cd.detectChanges();
            }
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error, this.constantsCS.utilityClassesS.removePermanentError);
        }
        this.loading.grid = false;
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
    }

    async resetThisUrl() {
        await this.navigationCS.setQueryParam(EQueryParam.utility_class, null);
    }

    async itemSelected() {
        this.flushEditor();
        await this.resetThisUrl();
        setTimeout(this.fillData.bind(this));

        const item = this.selectedRows[0];
        const selectedItem = this.allTreeItemsMap[item?.folderPath + item?.name];
        if (!selectedItem?.children?.length) {
            this.leafSelected = true;
            if (selectedItem?.isSelected) selectedItem.isSelected = true;
            if (window.location.pathname.startsWith('/utility/utility-classes/utility-classes-internal')) {
                if (selectedItem && selectedItem?.label) this.generalS.setNewTitle(selectedItem.label, EAPICategory.UTILITY_CLASS);
                else this.generalS.setNewTitle('Utility Classes');
            }
        } else {
            this.leafSelected = false;
        }
        if (this.utilityClassesForm?.versionManWC?.tab?.api?.selectedVersion) await this.utilityClassesForm.versionManWC.codeVersionChanged();
    }

    async editModal() {
        if (this.selectedRows.length) {
            const item = this.selectedRows[0];
            this.utilityClassesNewAddModelC.showModal(item);
        }
    }

    async fillData() {
        if (!this.selectedRows.length) {
            if (!this.isFromModal && this.activeClassId) {
                this.activeClassId = null;
                this.cd.detectChanges();
            }
            await this.navigationCS.setQueryParam(EQueryParam.utility_class, '');
            return;
        }
        const item = this.selectedRows[0];
        if (item?._id) {
            // A class selected in the grid (or the first one, when the page opens) gets its tab too.
            if (!this.isFromModal && this.activeClassId !== item._id) {
                this.trackTab(item._id);
                this.cd.detectChanges();
            }
            await this.navigationCS.setQueryParam(EQueryParam.utility_class, item._id);
            this.edit(item);
        } else await this.resetThisUrl();
    }

    isTreeView: boolean = true;
    public treeNodes: any[] = [];
    public allTreeItemsMap: { [_id: string]: IPrimeNGTreeBaseItem } = {};

    async toggleTreeView() {
        this.isTreeView = !this.isTreeView;
        this.cd.detectChanges();
    }

    expandAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.treeNodes = this.generalS.setTreeExpansion(this.treeNodes, false);
        this.cd.detectChanges();
    }

    async loadTreeData() {
        let treeNodesTemp: any[];
        if (this.treeIsEdited) treeNodesTemp = this.treeNodes;
        else treeNodesTemp = (await this.utilityCS.getUtilityClassKTree(this.hostAndPort).toPromise()).data;
        const allTreeItemsMapTemp = {};
        for (const item of treeNodesTemp) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);
        this.generalS.getMapOfAllItems(allTreeItemsMapTemp, treeNodesTemp);

        for (const nodeKey of Object.keys(allTreeItemsMapTemp)) {
            const oldObj: IPrimeNGTreeBaseItem = this.allTreeItemsMap[nodeKey];
            if (oldObj) {
                const value: IPrimeNGTreeBaseItem = allTreeItemsMapTemp[nodeKey];
                value.expanded = oldObj.expanded;
            }
        }

        this.treeNodes = treeNodesTemp;
        this.allTreeItemsMap = allTreeItemsMapTemp;
        this.setStackErrorFlag();
        this.cd.detectChanges();
    }

    async clickUtilityClassPrimeNGTree(_id: string) {
        if (this.leafSelected) {
            this.selectedRows = [this.rowsMap[_id]];
            await this.resetThisUrl();
            setTimeout(this.fillData.bind(this));
        }
    }

    leafSelected: boolean = false;

    async selectedKeysChange() {
        const selectedKeyIds: string[] = _.map(this.selectedRowsTree, '_id');

        if (selectedKeyIds.length) {
            const selectedItem = this.allTreeItemsMap[selectedKeyIds[0]];
            if (!selectedItem.children?.length) {
                this.leafSelected = true;
                selectedItem.isSelected = true;
                await this.clickUtilityClassPrimeNGTree(selectedItem.data._id);

                if (window.location.pathname.startsWith('/utility/utility-classes/utility-classes-internal')) {
                    if (selectedItem && selectedItem?.label) this.generalS.setNewTitle(selectedItem.label, EAPICategory.UTILITY_CLASS);
                    else this.generalS.setNewTitle('Utility Classes');
                }
            } else {
                this.leafSelected = false;
                this.selectedRows = [];
            }
        } else {
            this.selectedRows = [];
            this.leafSelected = false;
        }
        if (this.utilityClassesForm?.versionManWC?.tab?.api?.selectedVersion) await this.utilityClassesForm.versionManWC.codeVersionChanged();
    }

    // ── The page : the tabs of the classes ────────────────────────────────────

    /**
     * Shows a class in the editor, as a click on it in the tree : its tab is the one which is not kept (a double click,
     * `pin`, keeps it), its folders open and its row comes into view.
     */
    async openClass(_id: string, pin = false) {
        const row = this.rowsMap[_id];
        if (!row) return;
        const switching = this.selectedRows[0]?._id !== _id;
        if (switching) this.flushEditor();
        this.trackTab(_id, pin);
        const leaf = this.leafOf(_id);
        this.revealClass(_id);
        this.leafSelected = true;
        this.selectedRowsTree = leaf ? [leaf] : [];
        this.cd.detectChanges();
        this.scrollToCurrent();
        if (!switching) return;

        this.selectedRows = [row];
        if (window.location.pathname.startsWith('/utility/utility-classes/utility-classes-internal')) {
            this.generalS.setNewTitle(leaf?.label || row.name, EAPICategory.UTILITY_CLASS);
        }
        this.cd.detectChanges();
        await this.resetThisUrl();
        setTimeout(this.fillData.bind(this));
        if (this.utilityClassesForm?.versionManWC?.tab?.api?.selectedVersion) await this.utilityClassesForm.versionManWC.codeVersionChanged();
    }

    /** Keeps a tab for the class shown : it takes the place of the tab which is not kept, or comes last. */
    private trackTab(_id: string, pin = false) {
        if (this.isFromModal || !_id) return;
        this.activeClassId = _id;
        const known = this.openTabs.find((tab) => tab._id === _id);
        if (known) {
            if (pin && !known.pinned) this.pinTab(_id);
            return;
        }
        const tabs = [...this.openTabs];
        const preview = tabs.findIndex((tab) => !this.isKept(tab));
        if (preview >= 0) {
            tabs.splice(preview, 1, {
                _id,
                pinned: pin,
            });
        } else {
            tabs.push({
                _id,
                pinned: pin,
            });
        }
        this.openTabs = tabs;
    }

    /** A tab stays open when it was double clicked, or while its class has changes which are not saved. */
    isKept(tab: IUtilityClassTab): boolean {
        return tab.pinned || !!this.rowsMap[tab._id]?.isEdited;
    }

    pinTab(_id: string) {
        this.openTabs = this.openTabs.map((tab) => (tab._id === _id
            ? {
                ...tab,
                pinned: true,
            }
            : tab));
        this.cd.detectChanges();
    }

    /** Closes a tab : the tab next to it takes the editor when it was the one shown. */
    async closeTab(_id: string, event?: Event) {
        if (event) this.generalS.stopPropagation(event);
        const at = this.openTabs.findIndex((tab) => tab._id === _id);
        if (at < 0) return;
        const tabs = [...this.openTabs];
        tabs.splice(at, 1);
        this.openTabs = tabs;
        if (_id === this.activeClassId) {
            const next = tabs[Math.min(at, tabs.length - 1)];
            if (next) await this.openClass(next._id);
            else await this.clearActiveClass();
        }
        this.cd.detectChanges();
    }

    /** The last tab is closed : no class is in the editor. Its changes stay, with Revert and Save in the tree. */
    private async clearActiveClass() {
        this.flushEditor();
        const row = this.rowsMap[this.activeClassId];
        if (row?.versions?.some((version) => version.apiCodeStr !== version.apiCodeStrBack)) this.eventCenterCS.utilityClasses.updateUtility.next(row);
        this.activeClassId = null;
        this.selectedRows = [];
        this.selectedRowsTree = [];
        this.leafSelected = false;
        this.generalS.setNewTitle('Utility Classes');
        this.cd.detectChanges();
        await this.resetThisUrl();
    }

    /**
     * After the classes are read again (a class added, renamed or deleted) : the tabs of the classes which are gone
     * close, and the class which was shown is shown again (a class just added instead, or the tab next to a deleted one).
     */
    private async reopenAfterReload(addedId?: string) {
        if (this.isFromModal) return;
        const before = this.openTabs;
        this.openTabs = before.filter((tab) => this.rowsMap[tab._id]);
        let next = addedId && this.rowsMap[addedId] ? addedId : this.activeClassId;
        // The class shown is gone (deleted) : the tab which was next to it.
        if (next && !this.rowsMap[next]) {
            const at = before.findIndex((tab) => tab._id === next);
            next = this.openTabs[Math.min(Math.max(at, 0), this.openTabs.length - 1)]?._id;
        }
        if (next) await this.openClass(next, next === addedId);
        else if (this.activeClassId) await this.clearActiveClass();
        this.cd.detectChanges();
    }

    /**
     * What the editor holds goes into the version of its class before another class takes the editor, as a blur of the
     * editor does : a tab closed with the middle button takes no focus away from it.
     */
    private flushEditor() {
        const form = this.utilityClassesForm;
        const tab = form?.tab;
        if (this.isFromModal || !this.activeClassId || !tab?.editorCode || !tab.api?.selectedVersion || form.loading?.form) return;
        if (tab.api.id !== this.activeClassId) return;
        form.editorBlur(tab.editorCode.getValue());
    }

    // ── The page : the tree of the panel ──────────────────────────────────────

    /** The address of a class : the page opens the class of its `utility_class` parameter. */
    classUrl(_id: string): string {
        return `${window.location.pathname}?${EQueryParam.utility_class}=${encodeURIComponent(_id || '')}`;
    }

    /** Ctrl+click (⌘+click on a Mac) opens a class in a new tab of the browser. */
    opensInBrowserTab(event: MouseEvent): boolean {
        return !!event && (event.metaKey || event.ctrlKey);
    }

    openInBrowserTab(_id: string) {
        if (_id) window.open(this.classUrl(_id), '_blank', 'noopener');
    }

    /** A click on a class shows it ; Ctrl+click (⌘+click) opens it in a new tab of the browser. */
    async rowClick(event: MouseEvent, node: IPrimeNGTreeBaseItem) {
        const _id = node?.data?._id;
        if (!_id) return;
        if (this.opensInBrowserTab(event)) {
            this.generalS.stopPropagation(event);
            this.openInBrowserTab(_id);
            return;
        }
        await this.openClass(_id);
    }

    /** The name is a link : the browser opens it in a new tab itself (Ctrl, ⌘, Shift, the middle button), a plain click stays on the page. */
    nameClick(event: MouseEvent) {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.button !== 0) {
            event.stopPropagation();
            return;
        }
        event.preventDefault();
    }

    /** A class of the grid : Ctrl+click (⌘+click) opens it in a new tab of the browser, not in the selection. */
    gridCellClick(event: MouseEvent, row: IUtilityClasses) {
        if (this.isFromModal || !this.opensInBrowserTab(event)) return;
        this.generalS.stopPropagation(event);
        this.openInBrowserTab(row?._id);
    }

    get searching(): boolean {
        return !!this.search.trim();
    }

    /** The tree the panel shows : all of it, or the classes of the language chosen and the ones the search finds, with their folders. */
    get shownNodes(): IPrimeNGTreeBaseItem[] {
        const search = this.search.trim().toLowerCase();
        const family = this.shownFamily || '';
        const kept = this.shownNodesKept;
        if (kept?.nodes !== this.treeNodes || kept.search !== search || kept.family !== family || kept.rowsMap !== this.rowsMap) {
            const shown = search || family ? this.filterTree(this.treeNodes, search, family) : this.treeNodes;
            this.shownNodesKept = {
                nodes: this.treeNodes,
                search,
                family,
                rowsMap: this.rowsMap,
                shown,
            };
        }
        return this.shownNodesKept.shown;
    }

    /** The rows the grid shows : the language chosen and the search filter them as they filter the tree. */
    get shownRows(): IUtilityClasses[] {
        const search = this.search.trim().toLowerCase();
        const family = this.shownFamily || '';
        const kept = this.shownRowsKept;
        if (kept?.rows !== this.rows || kept.search !== search || kept.family !== family) {
            const ofLanguage = classesOf(this.rows, this.languageFilter, this.languageChoices, this.languages);
            const shown = search ? ofLanguage.filter((row) => `${row.folderPath || ''}${row.name || ''}`.toLowerCase().includes(search)) : ofLanguage;
            this.shownRowsKept = {
                rows: this.rows,
                search,
                family,
                shown,
            };
        }
        return this.shownRowsKept.shown;
    }

    /** The classes the search finds, of the family of languages chosen, with their folders. */
    private filterTree(nodes: IPrimeNGTreeBaseItem[], search: string, family: string): IPrimeNGTreeBaseItem[] {
        return pruneTree(nodes, (leaf) => {
            if (search && !String(leaf._id || leaf.label || '').toLowerCase().includes(search)) return false;
            if (!family) return true;
            const row = this.rowsMap[leaf.data?._id];
            return !!row && familyOf(row.codeLanguage, this.languages) === family;
        });
    }

    /**
     * A folder opens with a click ; the search shows every folder of what it finds open. A folder the filters kept is a
     * copy : whether it is open is read from the folder itself.
     */
    isExpanded(node: IPrimeNGTreeBaseItem): boolean {
        return this.searching || !!(this.allTreeItemsMap[node._id] || node).expanded;
    }

    // ── The languages ─────────────────────────────────────────────────────────

    /** The choices of the filter : every class, then each language on each of its runtimes, with how many classes each shows. */
    get languageChoices(): IUtilityClassChoice[] {
        const kept = this.choicesKept;
        if (kept?.rows !== this.rows || kept.languages !== this.languages) {
            this.choicesKept = {
                rows: this.rows,
                languages: this.languages,
                choices: utilityClassChoices(this.languages, this.rows),
            };
        }
        return this.choicesKept.choices;
    }

    /** The choice of the filter. */
    get languageChoice(): IUtilityClassChoice | undefined {
        return this.languageChoices.find(one => one.value === this.languageFilter);
    }

    /** The family of languages whose classes are shown : `undefined` for every class. */
    get shownFamily(): string | undefined {
        return familyOfChoice(this.languageChoices, this.languageFilter);
    }

    /** How many classes the list shows, and of how many. */
    get shownCount(): number {
        return this.shownFamily ? this.languageChoice?.count || 0 : this.rows.length;
    }

    /** What the count of the classes says. */
    get countTitle(): string {
        const choice = this.languageChoice;
        if (!this.shownFamily || !choice) return `${this.rows.length} utility classes`;
        const spoken = choice.runtimeLabel ? `${choice.label} on ${choice.runtimeLabel}` : choice.label;
        return `${choice.count} of ${this.rows.length} utility classes : the ones code in ${spoken} uses`;
    }

    /** What the filter says of itself. */
    get languageTitle(): string {
        return 'Show the utility classes the code of a language uses : a class is used by the code of its language, on every runtime of the language.';
    }

    /** Another choice in the filter. */
    chooseLanguage(value: string) {
        this.languageFilter = value || EVERY_CLASS;
        this.cd.detectChanges();
    }

    /**
     * Shows the classes the code of an editor uses : the ones of its language, on the runtime which runs it (the code
     * names it, else the one of the sandbox settings of the account). For the dialog of the utility classes, opened next
     * to the code of an API ; every class for code whose language is not listed.
     */
    showClassesOf(codeLanguage?: string, codeRuntime?: string) {
        if (!this.languages.length) {
            // Shown once the languages are read.
            this.codeShown = {
                codeLanguage,
                codeRuntime,
            };
            return;
        }
        this.codeShown = undefined;
        const runtime = this.codeLanguagesS.runtimeOf(codeLanguage, codeRuntime);
        this.languageFilter = choiceOfCode(this.languageChoices, codeLanguage, runtime, this.languages);
        this.cd.detectChanges();
    }

    /** Shows every class (the dialog opened next to an API which has no code of its own). */
    showEveryClass() {
        this.codeShown = undefined;
        this.languageFilter = EVERY_CLASS;
        this.cd.detectChanges();
    }

    toggleNode(node: IPrimeNGTreeBaseItem) {
        if (this.searching) return;
        const folder = this.allTreeItemsMap[node._id] || node;
        folder.expanded = !folder.expanded;
        this.cd.detectChanges();
    }

    trackNode(_: number, node: IPrimeNGTreeBaseItem): string {
        return node._id;
    }

    trackTabOf(_: number, tab: IUtilityClassTab): string {
        return tab._id;
    }

    /** The node of a class in the tree (a folder carries the value of its first class : it is no leaf). */
    leafOf(_id: string): IPrimeNGTreeBaseItem {
        if (this.leavesKept?.map !== this.allTreeItemsMap) {
            const leaves: { [_id: string]: IPrimeNGTreeBaseItem } = {};
            for (const node of Object.values(this.allTreeItemsMap)) if (!node.children?.length && node.data?._id) leaves[node.data._id] = node;
            this.leavesKept = {
                map: this.allTreeItemsMap,
                leaves,
            };
        }
        return this.leavesKept.leaves[_id];
    }

    /** The class in the editor and its folders : the lines of the tree to it take the accent. */
    isOnPath(node: IPrimeNGTreeBaseItem): boolean {
        if (this.pathKept?._id !== this.activeClassId || this.pathKept.map !== this.allTreeItemsMap) {
            const ids = new Set<string>();
            const leaf = this.activeClassId ? this.leafOf(this.activeClassId) : undefined;
            const parts = leaf?._id ? String(leaf._id).split('/') : [];
            for (let at = 1; at <= parts.length; at++) ids.add(parts.slice(0, at).join('/'));
            this.pathKept = {
                _id: this.activeClassId,
                map: this.allTreeItemsMap,
                ids,
            };
        }
        return this.pathKept.ids.has(node._id);
    }

    /** Opens the folders of a class. */
    private revealClass(_id: string) {
        const leaf = this.leafOf(_id);
        const parts = leaf?._id ? String(leaf._id).split('/') : [];
        for (let at = 1; at < parts.length; at++) {
            const folder = this.allTreeItemsMap[parts.slice(0, at).join('/')];
            if (folder) folder.expanded = true;
        }
    }

    /** The row of the class in the editor, and its tab, come into view. */
    private scrollToCurrent() {
        if (this.isFromModal) return;
        setTimeout(() => {
            this.elementRef.nativeElement.querySelector('.uc-row.current')?.scrollIntoView({ block: 'nearest' });
            document.querySelector('#idUtilityClassesFormPanel .uc-tab.active')?.scrollIntoView({
                block: 'nearest',
                inline: 'nearest',
            });
        });
    }

    get shortcutHide(): string {
        return this.mac ? '⌘\\' : 'Ctrl+\\';
    }

    async copyValue(event: MouseEvent, value: string) {
        this.generalS.stopPropagation(event);
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly ERequestMethod = ERequestMethod;
    protected readonly undefined = undefined;
}
