import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit } from '@angular/core';
import { EFormMode } from 'common/app/enums/EFormMode';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EHookType } from 'src/app/enums/shared/EHookType';
import { IApiHook, IApiHook_P, IApiVersion } from 'src/app/interfaces/shared/models/IApiVersion';
import { ETabEvents, IAPIListTab, IApiTabEvent } from 'src/app/interfaces/shared/pages/api-list/IAPIListTab';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { MoveS } from 'src/app/services/utils/move.s';
import { IFormDataInstance } from '../../../../../../../common/app/enums/IFormDataInstance';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { ERequestMethod } from '../../../../../../assets/schema-types/types';
import { EAPIVersionState } from '../../../../../enums/shared/EAPIVersionState';
import { hookRowsInRunOrder, LEVEL_LABELS, levelHookTooltip, THookRow } from './level-hooks';

@Component({
    selector: 'app-hooks',
    templateUrl: './hooks.c.html',
    styleUrls: ['./hooks.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class HooksC implements OnInit, OnDestroy {
    @Input('IsMultiSelect') isMultiSelect = false;
    @Input() hookType: EHookType;
    @Input() events: EventEmitter<IApiTabEvent>;
    @Input() tab: IAPIListTab;

    /** The hooks of the API, which this list adds, edits, orders and removes. */
    rows: IApiHook[] = [];
    /**
     * What the list shows, in the order the hooks run : the hooks of the API, and, for an API of a table, the hooks of
     * its instance, its database and its table, which run for it too (before its own pre hooks, after its own post
     * hooks). Those are only shown : they are changed in their own categories of API Testing.
     */
    shownRows: THookRow[] = [];
    rowsMap: { [_id: string]: IApiHook } = {};
    LEVEL_LABELS = LEVEL_LABELS;
    levelHookTooltip = levelHookTooltip;
    loading = { grid: false };

    selectedRows: IApiHook[] = [];
    subscriptions: ISubscription[] = [];
    gridKey = IModelBaseProps._id;
    EHookType = EHookType;
    EAPIVersionState = EAPIVersionState;
    ERequestMethod = ERequestMethod;

    constructor(
        public generalS: GeneralCS,
        public constantsS: ConstantsS,
        public notificationS: NotificationCS,
        public moveS: MoveS,
        public cd: ChangeDetectorRef,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.events.subscribe((data: IApiTabEvent) => {
            if ((data.type === ETabEvents.TAB_SELECTED_PRE_HOOK && this.hookType === EHookType.PRE_REQUEST)
                || (data.type === ETabEvents.TAB_SELECTED_POST_HOOK && this.hookType === EHookType.POST_REQUEST)
            ) this.hooksTabSelected();

            if (this.tab === data.tab) {
                if (data.type === ETabEvents.HOOK_SAVED || data.type === ETabEvents.HOOK_UPDATED) {
                    this.hideModal();
                    this.loadGridData();
                } else if (data.type === ETabEvents.API_CHANGED) {
                    this.selectedRows = [];
                }
            }
        }));
    }

    setNgModelForVersionDropdown() {
        this.selectedRows = [];
        if (this.hookType === EHookType.PRE_REQUEST) this.tab.api.selectedVersionPreHook = this.tab.api.selectedVersion;
        else if (this.hookType === EHookType.POST_REQUEST) this.tab.api.selectedVersionPostHook = this.tab.api.selectedVersion;
        this.loadGridData();
    }

    hooksTabSelected() {
        if (!this.tab || !this.tab.api) return;
        this.setCodeVersionDropdownModel();
        this.loadGridData();
    }

    loadGridData() {
        if (this.hookType === EHookType.PRE_REQUEST && this.tab.api.selectedVersionPreHook) this.rows = this.tab.api.selectedVersionPreHook.preHooks || [];
        else if (this.hookType === EHookType.POST_REQUEST && this.tab.api.selectedVersionPostHook) this.rows = this.tab.api.selectedVersionPostHook.postHooks || [];
        this.shownRows = hookRowsInRunOrder(this.rows, this.tab.api.levelHooks, this.hookType);
        this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
        this.cd.detectChanges();
    }

    /** Where a hook of the API is among the hooks of the API (the rows of the other levels are not counted). */
    ownIndex(dataItem: THookRow): number {
        return this.rows.indexOf(dataItem);
    }

    moveUp(event: Event, dataItem: THookRow) {
        this.moveS.moveUP(event, this.ownIndex(dataItem), this.rows, this.selectedRows);
        this.loadGridData();
    }

    moveDown(event: Event, dataItem: THookRow) {
        this.moveS.moveDown(event, this.ownIndex(dataItem), this.rows, this.selectedRows);
        this.loadGridData();
    }

    setCodeVersionDropdownModel() {
        let selectedVersionTemp: IApiVersion;

        if (this.hookType === EHookType.PRE_REQUEST && this.tab.api.selectedVersionPreHook) selectedVersionTemp = this.tab.api.selectedVersionPreHook;
        else if (this.hookType === EHookType.POST_REQUEST && this.tab.api.selectedVersionPostHook) selectedVersionTemp = this.tab.api.selectedVersionPostHook;

        if (this.tab.api.codeVersions && this.tab.api.codeVersions.length) {
            const activeVersion = _.find(this.tab.api.codeVersions, { isActive: true });
            if (!selectedVersionTemp) {
                if (this.hookType === EHookType.PRE_REQUEST) this.tab.api.selectedVersionPreHook = activeVersion || this.tab.api.codeVersions[0];
                else if (this.hookType === EHookType.POST_REQUEST) this.tab.api.selectedVersionPostHook = activeVersion || this.tab.api.codeVersions[0];
            } else {
                const index = this.tab.api.codeVersions.indexOf(selectedVersionTemp);
                if (index === -1) { // version not found in list so set undefined in it.
                    this.tab.api.selectedVersionPreHook = this.tab.api.selectedVersionPostHook = undefined;
                }
            }
        } else this.tab.api.selectedVersionPreHook = this.tab.api.selectedVersionPostHook = undefined;
        this.cd.detectChanges();
    }

    showModal() {
        $(`#idApiHookForm_${this.hookType}`).modal('show');
    }

    hideModal() {
        $(`#idApiHookForm_${this.hookType}`).modal('hide');
    }

    add() {
        const hookFormData: IFormDataInstance<IApiHook> = this.tab.hookFormData;
        hookFormData.formData = undefined;
        hookFormData.mode = EFormMode.ADD;
        hookFormData.hookType = this.hookType;
        this.events.emit(<any>{
            type: ETabEvents.HOOK_OPEN_FORM_IN_ADD_MODE,
            tab: this.tab,
            shouldLoadMonacoEditor: true,
            hookType: this.hookType,
        });
        this.showModal();
    }

    view() {
        const hookFormData: IFormDataInstance<IApiHook> = this.tab.hookFormData;
        hookFormData.formData = this.selectedRows[0];
        hookFormData.mode = EFormMode.VIEW;
        this.events.emit(<any>{
            type: ETabEvents.HOOK_OPEN_FORM_IN_VIEW_MODE,
            tab: this.tab,
            shouldLoadMonacoEditor: true,
            hookType: this.hookType,
        });
        this.showModal();
    }

    edit() {
        const hookFormData: IFormDataInstance<IApiHook> = this.tab.hookFormData;
        hookFormData.formData = JSON.parse(JSON.stringify(this.selectedRows[0]));
        hookFormData.mode = EFormMode.EDIT;
        this.events.emit(<any>{
            type: ETabEvents.HOOK_OPEN_FORM_IN_EDIT_MODE,
            tab: this.tab,
            shouldLoadMonacoEditor: true,
            hookType: this.hookType,
        });
        this.showModal();
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.apiHook.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        const selectedItem = this.selectedRows[0];
        if (selectedItem) _.pull(this.rows, selectedItem);
        this.tab.hookFormData.mode = EFormMode.DELETE;
        this.events.emit({
            type: ETabEvents.HOOK_DELETED,
            tab: this.tab,
        });
        this.selectedRows = [];
        this.loadGridData();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    isActiveChecked(dataItem: IApiHook_P) {
        const formData = <IApiHook_P>{
            _id: dataItem._id,
            isActive: dataItem.isActive,
        };
        try {
            if (this.tab.hookFormData.mode === EFormMode.EDIT) Object.assign(this.tab.hookFormData.formData, formData);
            this.events.emit({
                type: ETabEvents.HOOK_UPDATED,
                tab: this.tab,
            });
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, 'Unable to load active hook.');
        }
    }

    dblClickHooks() {
        setTimeout(() => {
            if (this.selectedRows.length && this.rows.length) this.edit();
        }, 100);
    }

    saveVersionCode(tab: IAPIListTab) {
        tab.saveVersionCode(tab, true);
    }
}
