import { HttpClient } from '@angular/common/http';
import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { ELocalStorage } from 'common/app/enums/ELocalStorage';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { EViewMode } from 'common/app/enums/EViewMode';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { EAPICategory } from 'src/app/enums/shared/EAPICategory';
import { EApiListResponseFor } from 'src/app/enums/shared/EApiListResponseFor';
import { ICustomApi, ICustomApi_P, ICustomApi_S } from 'src/app/interfaces/shared/models/ICustomApi';
import { IGroup } from 'src/app/interfaces/shared/models/IGroup';
import { FunctionS } from 'src/app/services/models/function.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { ERequestMethod, IQueryFormat } from 'src/assets/schema-types/types';
import { CloneApiModalC } from '../../../../../../common/app/components/clone-api-modal/clone-api-modal.c';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { ICustomApiProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { environment } from '../../../../../environments/environment';
import { EModelApiPaths } from '../../../../enums/shared/EAPIId';
import { EUserType } from '../../../../enums/shared/EUserType';
import { ILogApiLevelSettings, ILogProfile } from '../../../../interfaces/shared/models/ILogProfile';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { FunManFormC } from '../fun-man-form/fun-man-form.c';

@Component({
    selector: 'app-custom-api-grid',
    templateUrl: './custom-api-grid.c.html',
})
export class CustomApiGridC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    @Input('IsReadOnly') isReadOnly = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('isLPM') isLPM = false;
    @Input('isFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<ICustomApi> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: ICustomApi[] = [];
    rowsMap: { [_id: string]: ICustomApi } = {};
    rowsMapName: { [name: string]: ICustomApi } = {};
    showAll: boolean = false;

    selectedRows: ICustomApi[] = [];
    gridKey = IModelBaseProps._id;

    EUserType = EUserType;
    BE_HOST_PORT: string = environment.BE_HOST_PORT;
    EAPICategory = EAPICategory;
    readonly ERequestMethod = ERequestMethod;

    @ViewChild('funManFormC') FunManFormC: FunManFormC;
    @ViewChild('cloneApiModalC') cloneApiModalC: CloneApiModalC;

    constructor(
        private functionS: FunctionS,
        public generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        public authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public eventCenterS: EventCenterS,
        public cd: ChangeDetectorRef,
        public router: Router,
        public http: HttpClient,
        private confirmationService: ConfirmationService,
    ) {
    }

    /**
     * The standalone Custom APIs page shows every column; the group / log-profile panes embed
     * this grid as a narrow picker and only get the columns needed to identify an API.
     */
    get isFullView(): boolean {
        return !this.isDependentOnGroup && !this.isLPM && !this.isFilterLogTable;
    }


    get emptyColSpan(): number {
        let count = 2; // name + endpoint (method and path)
        if (this.showCheckbox) count++;
        if (this.isFullView) count += 4; // index, access, details, actions
        if (this.isLPM) count++;
        return count;
    }

    ngOnInit(): void {
        this.eventCenterS.functions.selectedFunctions.next([]);
        this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe((data: IEventData) => {
            this.FunManFormC.hideModal();
            this.loadGridData();
        }));

        if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (group: IGroup[]) => {
                if (!group.length) return;
                await this.loadGridData();
            }));
        }

        if (this.isFilterLogTable || this.isLPM) {
            this.subscriptions.push(this.eventCenterS.filterInLog.refreshGrid.subscribe((data: any) => {
                if (!data) return;
                this.loadGridData();
            }));
        }

        if (this.isLPM) {
            this.subscriptions.push(this.eventCenterS.filterInLog.functionIds.subscribe(async () => {
                this.loadGridData();
            }));
        }

        this.generalS.setNewTitle('Custom APIs');
    }

    async navigateToTreeView() {
        this.generalS.setViewMode(ELocalStorage.VIEW_MODE_CUSTOM_API, EViewMode.TREE);
        await this.router.navigate(['api-info', 'custom-api', 'functions-tree']);
    }

    loadGridData() {
        if (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value.length === 0) {
            this.resetGridAndUrl();
            return;
        }
        this.loading.grid = true;
        this.subscriptions.push(this.functionS.getFunctionsAsAPI(EApiListResponseFor.FE_GRID).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = <any>res.data || [];
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                this.rowsMapName = _.keyBy(this.rows, ICustomApiProps.name);
            } else this.resetGridAndUrl();

            const urlFunctions: string = this.navigationCS.getQueryParam(EQueryParam.custom_api)
                // below two lines are required to select response checkbox in custom apis.
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.functionIds.value.join(',') : this.eventCenterS.group.customApiIds.value.join(','))
                || (this.isDependentOnGroup && this.eventCenterS.group.selectedGroups.value[0].queryParams.customApiNames ? this.eventCenterS.group.selectedGroups.value[0].queryParams.customApiNames.join(',') : '');
            if (urlFunctions) {
                const urlArr = urlFunctions.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedFunctions: ICustomApi[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedFunctions.push(this.rowsMap[urlCollection]);

                const newArr = [];
                for (const id of newSelectionArray) {
                    if (this.rowsMap[id]) newArr.push(this.rowsMap[id]);
                }
                this.selectedRows = newArr;
                this.eventCenterS.functions.selectedFunctions.next(selectedFunctions);
                // If we enable below, it will create infinite loop in case of groups. so keeping it commented.
                // this.eventCenterS.group.functionIds.next(newSelectionArray);
                // this.eventCenterS.group.functions.next(this.selectedRows.map(id => this.rowsMap[id]));

                // If we enable below, it will create infinite loop in case of log profiles. so keeping it commented.
                // this.eventCenterS.filterInLog.functionIds.next(newSelectionArray);
            }
            if (this.isLPM) {
                if (this.eventCenterS.group.selectedGroups.value[0]?.queryParams?.customApiNames?.length) {
                    const logProfile: ILogProfile = <any>this.eventCenterS.group.selectedGroups.value[0];
                    for (const customApiName of logProfile?.queryParams?.customApiNames) {
                        if (this.rowsMapName[customApiName]) {
                            this.rowsMapName[customApiName].saveResponseInLog = (<ILogApiLevelSettings>logProfile.functionsLog?.[customApiName])?.saveResponseInLog || false;
                        }
                    }
                    this.setResDataInEventCenter();
                }
            }

            if (this.isDependentOnGroup) {
                this.selectedRows = [];
                for (const id of this.eventCenterS.group.customApiIds.value) {
                    if (this.rowsMap[id]) this.selectedRows.push(this.rowsMap[id]);
                }
            }
            if (this.isFilterLogTable) {
                this.selectedRows = [];
                for (const id of this.eventCenterS.filterInLog.functionIds.value) {
                    if (this.rowsMap[id]) this.selectedRows.push(this.rowsMap[id]);
                }
            }

            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.FunManFormC.showModal();
    }

    view() {
        this.data.formData = this.rowsMap[this.getSelectedRowId()];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.FunManFormC.showModal();
    }

    edit() {
        this.data.formData = this.rowsMap[this.getSelectedRowId()];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.FunManFormC.showModal();
    }

    removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.constantsS.functions.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.getSelectedRowId()) return;
        this.loading.grid = true;
        try {
            const guidPlusUser = `${this.getSelectedRowGuid()}:${this.authCS.gUser._id}`;
            const res = await this.functionS.permanentDelete<ICustomApi>(guidPlusUser).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.functions.removePermanent);
                this.resetGridAndUrl(); // make it 0 because currently selected row might not available.
                this.loadGridData();
            } else {
                this.notificationS.showErrorFromResponse(res, this.constantsS.functions.removePermanentError);
            }
        } catch (e) {
            this.notificationS.showError(this.constantsS.functions.removePermanentError);
        }
        this.loading.grid = false;
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.constantsS.functions.removePermanentBulkConfirm(this.selectedRows.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentBulk();
            },
        });
    }

    async removePermanentBulk() {
        if (this.selectedRows.length < 2) return;
        this.loading.grid = true;
        const rowsToDelete = this.selectedRows;
        try {
            const results = await Promise.all(rowsToDelete.map((row) => {
                const guidPlusUser = `${row.guid}:${this.authCS.gUser._id}`;
                return this.functionS.permanentDelete<ICustomApi>(guidPlusUser).toPromise();
            }));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.notificationS.showSuccess(this.constantsS.functions.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.notificationS.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} custom APIs removed. ${failedCount} failed.`);
            } else {
                this.notificationS.showError(this.constantsS.functions.removePermanentBulkError);
            }
            this.resetGridAndUrl();
            this.loadGridData();
        } catch (e) {
            this.notificationS.showError(this.constantsS.functions.removePermanentBulkError);
        }
        this.loading.grid = false;
    }

    async resetDependents() {
        this.eventCenterS.functions.selectedFunctions.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.custom_api, null);
    }

    async functionSelected(event: ICustomApi[]) {
        this.selectedRows = event;
        this.resetDependents().then();

        // Uncheck save response in log checkbox when row is unchecked.
        for (const row of this.rows) {
            if (this.selectedRows.indexOf(row) === -1) row.saveResponseInLog = false;
        }

        this.fillData().then();
        if (this.getSelectedRowId()) this.generalS.setNewTitle(this.rowsMap[this.getSelectedRowId()].name, EAPICategory.CUSTOM_APIS);
        else this.generalS.setNewTitle('Custom APIs');
    }

    private resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.eventCenterS.functions.selectedFunctions.next([]);
    }

    async fillData() {
        if (!this.selectedRows || (Array.isArray(this.selectedRows) && !this.selectedRows.length)) {
            await this.navigationCS.setQueryParam(EQueryParam.custom_api, '');
            this.eventCenterS.group.customApis.next([]);
            this.eventCenterS.functions.selectedFunctions.next([]);
            this.eventCenterS.group.customApiIds.next([]);
            this.eventCenterS.group.customApis.next([]);
            return;
        }
        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            const id = this.getSelectedRowId();
            const fun = (await this.functionS.getById<ICustomApi>(id).toPromise()).data;

            if (fun._id) { // get instances from apis and set in query param
                await this.navigationCS.setQueryParam(EQueryParam.custom_api, fun._id);
                this.eventCenterS.functions.selectedFunctions.next([fun]);
            } else this.resetDependents().then();
        } else {
            const ids = _.map(this.selectedRows, '_id');

            this.eventCenterS.group.customApiIds.next(ids);
            this.eventCenterS.group.customApis.next(this.selectedRows);
            if (this.isFilterLogTable) {
                this.eventCenterS.filterInLog.functionIds.next(ids);
                this.eventCenterS.filterInLog.functions.next(this.selectedRows);
            }
        }
    }

    getSelectedRowId() {
        return this.selectedRows[0]?._id;
    }

    getSelectedRowGuid() {
        return this.selectedRows[0]?.guid;
    }

    // async redirectToApiTestingPage(event, testApi: ICustomApi) {
    //     event.stopPropagation();
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.CUSTOM_APIS,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_api]: testApi._id,
    //         },
    //     });
    // }

    dblClickCustomAPIsGrid(dataItem: any) {
        setTimeout(() => {
            this.edit();
        }, 10);
    }

    private setResDataInEventCenter() {
        if (this.isDependentOnGroup) {
            this.eventCenterS.group.customApis.next(this.selectedRows);
            this.eventCenterS.group.selectedFunctions.next(this.selectedRows);
        }
        if (this.isFilterLogTable) this.eventCenterS.filterInLog.functions.next(this.selectedRows);
    }

    saveResponseInLogCheckData() {
        this.setResDataInEventCenter();
    }

    async clone() {
        await this.cloneApiModalC.showModal(this.getSelectedRowId(), null, async (success: boolean) => {
            if (success) {
                await this.loadGridData();
            }
            this.cd.detectChanges();
        });
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly EModelApiPaths = EModelApiPaths;
}
