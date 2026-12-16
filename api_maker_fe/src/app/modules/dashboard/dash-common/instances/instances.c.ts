import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { HookViewerDialogC } from 'src/app/shared/c/hook-viewer-dialog/hook-viewer-dialog.c';
import { Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IInstance, IInstance_P, IInstance_S } from 'src/app/interfaces/shared/models/IInstance';
import { InstanceS } from 'src/app/services/models/instance.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { ERequestMethod, IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { EInstanceType } from '../../../../enums/shared/EInstanceType';
import { IGroup } from '../../../../interfaces/shared/models/IGroup';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { InstancesFormC } from './instances-form/instances-form.c';
import { DatabaseCompactC } from '../../../api-info/db-cell/databases/database-compact/database-compact.c';

declare let moment: any;

@Component({
    selector: 'app-w-instances',
    templateUrl: './instances.c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
        .instance-unreachable { opacity: 0.45; }
    `],
})
export class InstancesC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = true;
    @Input('showHooksCount') showHooksCount = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('IsFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;
    @Input() groupFilter?: string;

    @ViewChild('instancesFormC') instancesFormC: InstancesFormC;
    @ViewChild('hookViewerDialogC') hookViewerDialogC: HookViewerDialogC;
    @ViewChild('instanceCompactC') instanceCompactC: DatabaseCompactC;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IInstance> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IInstance[] = [];
    rowsMap: { [_id: string]: IInstance } = {};
    showAll: boolean = false;
    gridKey = IModelBaseProps._id;

    selectedRows: IInstance[] = [];
    instanceIdsSkipSubscription: boolean = false;
    EInstanceType = EInstanceType;
    /** Ids of the instances made by the system which API Maker can not connect to ([`checkDefaultInstance`]). */
    unreachable: { [_id: string]: boolean } = {};

    constructor(
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public router: Router,
        public cd: ChangeDetectorRef,
        public eventCenterS: EventCenterS,
        private confirmationService: ConfirmationService,
    ) {
    }

    get emptyColSpan(): number {
        let count = 2; // icon + name
        if (this.showCheckbox) count++;
        if (this.showAll) count++;
        if (this.showHooksCount) count++;
        return count;
    }

    async ngOnInit() {
        this.eventCenterS.instance.selectedInstances.next([]);
        if (!this.isDependentOnGroup && !this.isFilterLogTable) await this.loadGridData();

        if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.selectedGroups.subscribe(async (group: IGroup[]) => {
                if (!group.length) return;
                await this.loadGridData();
            }));
        }

        if (this.isFilterLogTable) {
            this.subscriptions.push(this.eventCenterS.filterInLog.refreshGrid.subscribe(async () => {
                if (this.instanceIdsSkipSubscription) return;
                this.loadGridData();
            }));
        }

        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.instancesFormC.hideModal();
                this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.instancesFormC.hideModal();
                this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Instances');
    }

    async loadGridData() {
        this.resetGridAndUrl();
        if (this.isDependentOnGroup && (!this.eventCenterS.group.selectedGroups.value || !this.eventCenterS.group.selectedGroups.value.length)) return;
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IInstance_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <IInstance_S>{
                name: 1,
                label: 1,
                active: 1,
                type: 1,
            },
            sort: {
                name: 1,
            },
        };
        if (this.showAll) delete query.find.active;
        try {
            const res = await this.instanceS.query<IInstance[]>(query).toPromise();
            if (res.success) {
                this.selectedRows = [];
                this.rows = res.data;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            } else this.resetGridAndUrl();
            if (this.showHooksCount) await this.instanceS.setHooksCountInInstanceArr(this.rows, this.groupFilter);
            this.checkDefaultInstance(); // not awaited : a connection which times out does not hold the grid

            const urlInstances = this.navigationCS.getQueryParam(EQueryParam.instance);
            if (urlInstances) {
                this.selectedRows = this.getObjectsFromIdArray(urlInstances.split(','));
                this.eventCenterS.instance.selectedInstances.next(this.selectedRows);
            }

            if (this.isDependentOnGroup) this.selectedRows = this.getObjectsFromIdArray(this.eventCenterS.group.instanceIds.value);
            if (this.isFilterLogTable) this.selectedRows = this.getObjectsFromIdArray(this.eventCenterS.filterInLog.instanceIds.value);
        } catch (e) {
            console.log(e);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    /**
     * An account made before 6 Dec 2026 got a MongoDB instance named "mongodb" with the connection string of the sample
     * secret (a new account has none : its first database comes from the Database Installer). Without
     * a Git repository the account has not brought its own setup, so that instance is tried once : when API Maker can
     * not connect to it, its row is dimmed and its tooltip says what to do, instead of an error on click.
     */
    private async checkDefaultInstance() {
        if (this.authCS.gUser?.gitUrlWithCredentials) return;
        const row = this.rows.find(r => r.name === 'mongodb' && r.type === EInstanceType.MONGO_DB && r.active !== false);
        if (!row) return;
        let reachable = false;
        try {
            const res = await this.instanceS.getDatabases([row._id]).toPromise();
            reachable = !!res?.success;
        } catch (e) {
            reachable = false;
        }
        if (this.rowsMap[row._id] !== row) return; // the grid was loaded again meanwhile
        this.unreachable[row._id] = !reachable;
        this.cd.detectChanges();
    }

    isUnreachable(row: IInstance): boolean {
        return !!this.unreachable[row?._id];
    }

    private getObjectsFromIdArray(urlInstances: string[]) {
        const selectedInstance: IInstance[] = [];
        for (const urlInstance of urlInstances) {
            if (this.rowsMap[urlInstance]) selectedInstance.push(this.rowsMap[urlInstance]);
        }
        return selectedInstance;
    }

    private async resetGridAndUrl() {
        this.rows = [];
        this.rowsMap = {};
        this.selectedRows = [];
        this.eventCenterS.instance.selectedInstances.next([]);
    }

    async showAllChanges() {
        await this.resetSelectedRows(); // make it 0 because currently selected row might not available.
        await this.loadGridData();
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.instancesFormC.showModal();
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.instancesFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.instancesFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0]) return;
            const instance: IInstance = (await this.instanceS.getById<any>(this.selectedRows[0]._id).toPromise()).data;
            delete instance._id;
            delete instance.guid;

            instance.name = `${instance.name}-clone`;
            const res = await this.instanceS.post<IInstance>(instance).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.instance.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.instance.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.instance.cloneError);
        }
    }

    async inactiveDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.instance.inactiveConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.inactive();
            },
        });
    }

    /** Compacts every database of the selected MongoDB instance : the dialog shows the storage first. */
    async compactInstance() {
        const instance = this.selectedRows[0];
        await this.instanceCompactC.showModal({
            instanceName: instance.name,
        });
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.instance.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async active() {
        this.loading.grid = true;
        const res = await this.instanceS.makeActive<IInstance>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.instance.active);
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.instance.activeError);
        }
    }

    async inactive() {
        this.loading.grid = true;
        try {
            const res = await this.instanceS.softDelete<IInstance>(this.selectedRows[0]._id).toPromise();
            this.notificationS.showSuccess(this.constantsS.instance.inactive);
            await this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } catch (e) {
            const message = e?.error?.errors?.[0]?.message;
            this.notificationS.showError(message || this.constantsS.instance.inactiveError);
        }
        this.loading.grid = false;
    }

    async removePermanent() {
        this.loading.grid = true;
        const res = await this.instanceS.permanentDelete<IInstance>(this.selectedRows[0]._id).toPromise();
        this.loading.grid = false;
        if (res.success) {
            this.notificationS.showSuccess(this.constantsS.instance.removePermanent);
            await this.resetSelectedRows(); // make it 0 because currently selected row might not available.
            this.loadGridData();
        } else {
            this.notificationS.showErrorFromResponse(res, this.constantsS.instance.removePermanentError);
        }
    }

    async resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.instance.selectedInstances.next([]);
        await this.navigationCS.setQueryParam(EQueryParam.instance, null);
    }

    async instanceSelected() {
        if (this.selectedRows.length === 1 && this.isUnreachable(this.selectedRows[0])) this.notificationS.showWarning(this.constantsS.instance.defaultUnreachable);
        this.eventCenterS.instance.selectedInstances.next(this.selectedRows);

        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            await this.navigationCS.setQueryParam(EQueryParam.instance, _.map(this.selectedRows, '_id').join(',') || null);
            await this.generalS.resetUrlParams([EQueryParam.database, EQueryParam.collection, EQueryParam.collection_api]);
        } else this.setInstanceIds();
    }

    dblClickInstance() {
        if (this.selectedRows.length && !this.isDependentOnGroup && !this.isFilterLogTable) this.edit();
    }

    async openHookViewer(instance: IInstance, hookType: 'pre' | 'post') {
        try {
            const hooks = await this.instanceS.getInstanceHooksDetail(instance.name, hookType);
            this.hookViewerDialogC.showModal({
                title: `${instance.name} — ${hookType === 'pre' ? 'Pre' : 'Post'} Hooks`,
                hookType,
                hooks,
                groupFilter: this.groupFilter,
                saveFn: async (updatedHooks, changed) => {
                    await this.instanceS.saveInstanceHooks(instance.name, hookType, updatedHooks);
                    if (changed) this.notificationS.showSuccess('Instance hooks saved.');
                    if (this.showHooksCount) await this.instanceS.setHooksCountInInstanceArr(this.rows, this.groupFilter);
                    this.cd.detectChanges();
                },
            });
        } catch (e) {
            this.notificationS.showError('Unable to load hook details.');
        }
    }

    async copyValue(event: MouseEvent, value: string) {
        event.stopPropagation();
        if (!value) return;
        const ok = await this.generalS.copyToClipboard(value);
        if (ok) this.notificationS.showSuccess(`Copied "${value}" to clipboard.`);
        else this.notificationS.showError('Unable to copy to clipboard.');
    }

    setInstanceIds() {
        this.instanceIdsSkipSubscription = true;
        this.eventCenterS.filterInLog.instanceIds.next(_.map(this.selectedRows, '_id'));
        this.eventCenterS.group.instanceIds.next(_.map(this.selectedRows, '_id'));
        this.instanceIdsSkipSubscription = false;
    }

    getInstanceIconUrl(name) {
        return `./assets/images/svg/${name}.svg`;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly ERequestMethod = ERequestMethod;
}
