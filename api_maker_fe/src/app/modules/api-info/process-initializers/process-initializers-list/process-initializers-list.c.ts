import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { EFormAction } from '../../../../../../common/app/enums/EFormAction';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from '../../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IQueryFormat } from '../../../../../assets/schema-types/types';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';
import { EUserType } from '../../../../enums/shared/EUserType';
import { IProcessInitializer, IProcessInitializer_P, IProcessInitializer_S } from '../../../../interfaces/shared/models/IProcessInitializer';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { InstanceS } from '../../../../services/models/instance.s';
import { ProcessInitializersS } from '../../../../services/models/process-initializers.s';
import { UserS } from '../../../../services/models/user.s';
import { ProcessInitializersFormC } from '../process-initializers-form/process-initializers-form.c';

@Component({
    selector: 'app-process-initializers-list',
    templateUrl: './process-initializers-list.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class ProcessInitializersListC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IProcessInitializer> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IProcessInitializer[] = [];
    rowsMap: { [_id: string]: IProcessInitializer } = {};
    showAll: boolean = false;
    EUserType = EUserType;
    gridKey = IModelBaseProps._id;
    EAPICategory = EAPICategory;

    selectedRows: IProcessInitializer[] = [];

    @ViewChild('processInitializersFormC') processInitializersFormC: ProcessInitializersFormC;

    constructor(private processInitializersS: ProcessInitializersS,
                private generalS: GeneralCS,
                private notificationS: NotificationCS,
                private navigationCS: NavigationCS,
                public authCS: AuthCS<IUser>,
                public constantsS: ConstantsS,
                public eventCenterS: EventCenterS,
                public router: Router,
                private userS: UserS,
                public instanceS: InstanceS,
                private ns: NotificationCS,
                public cs: ConstantsS,
                private confirmationService: ConfirmationService,
                public cd: ChangeDetectorRef) {
    }

    async ngOnInit() {
        this.eventCenterS.processInitializers.selectedInitializer.next(undefined);
        await this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.processInitializersFormC.hideModal();
                await this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.processInitializersFormC.hideModal();
                await this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Process Initializers');
    }

    async loadGridData() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IProcessInitializer_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IProcessInitializer_S>{
                name: 1,
                label: 1,
                active: 1,
                user: 1,
                order: 1,
                // The language and the runtime of the code : the list shows their logos.
                codeLanguage: 1,
                codeRuntime: 1,
            },
            sort: <IProcessInitializer_S>{ order: 1 },
        };
        if (this.showAll) delete query.find.active;
        const res = <any>await this.processInitializersS.query<IProcessInitializer>(query).toPromise();
        if (res) {
            this.selectedRows = [];
            this.rows = res.data;
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
        }

        let id = this.navigationCS.getQueryParam(EQueryParam.am_process_initializer);
        if (id) if (!this.rowsMap[id] && this.rows.length) id = this.rows[0]._id;

        if (this.rowsMap[id]) {
            this.selectedRows = [this.rowsMap[id]];
            await this.fillData();
        } else {
            this.eventCenterS.processInitializers.selectedInitializer.next(undefined);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    add() {
        this.data.formData = <any><IProcessInitializer_P>{
            order: (_.max(_.map(this.rows, 'order')) || 0) + 1,
        };
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({
            action: EFormAction.OPEN_FORM_IN_ADD_MODE,
            data: this.data.formData,
        });
        this.processInitializersFormC.showModal();
    }

    edit() {
        this.data.formData = this.rowsMap[_.map(this.selectedRows, '_id')[0]];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.processInitializersFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0] || !this.rowsMap[_.map(this.selectedRows, '_id')[0]]) return;
            const selectedRowId = this.rowsMap[_.map(this.selectedRows, '_id')[0]]._id;
            const processInitializer: IProcessInitializer = (await this.processInitializersS.getById<any>(selectedRowId).toPromise()).data;
            delete processInitializer._id;
            delete processInitializer.guid;

            processInitializer.name = `${processInitializer.name}-clone`;
            processInitializer.order = (_.max(_.map(this.rows, 'order')) || 0) + 1;

            const res = await this.processInitializersS.post<IProcessInitializer>(processInitializer).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.processInitializer.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.processInitializer.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.processInitializer.cloneError);
        }
    }

    removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.cs.processInitializer.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.selectedRows.length) return;
        await this.hardDelete(this.selectedRows[0]._id);
        this.ns.showSuccess(this.cs.processInitializer.removePermanent);
        await this.loadGridData();
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.cs.processInitializer.removePermanentBulkConfirm(this.selectedRows.length),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanentBulk();
            },
        });
    }

    async removePermanentBulk() {
        if (this.selectedRows.length < 2) return;
        const rowsToDelete = this.selectedRows;
        try {
            const results = await Promise.all(rowsToDelete.map((row) => this.processInitializersS.permanentDelete<IProcessInitializer>(row._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.ns.showSuccess(this.cs.processInitializer.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.ns.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} process initializers removed. ${failedCount} failed.`);
            } else {
                this.ns.showError(this.cs.processInitializer.removePermanentBulkError);
            }
        } catch (e) {
            this.ns.showError(this.cs.processInitializer.removePermanentBulkError);
        }
        await this.loadGridData();
    }

    async hardDelete(removeId) {
        await this.processInitializersS.permanentDelete<IProcessInitializer>(removeId).toPromise();
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.processInitializers.selectedInitializer.next(undefined);
    }

    async resetThisUrl() {
        this.eventCenterS.processInitializers.selectedInitializer.next(undefined);
        await this.navigationCS.setQueryParam(EQueryParam.am_process_initializer, null);
    }

    async itemSelected() {
        await this.resetThisUrl();
        setTimeout(this.fillData.bind(this));
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.am_process_initializer, '');
            this.eventCenterS.processInitializers.selectedInitializer.next(null);
            return;
        }
        const item = this.selectedRows[0];

        if (item) {
            await this.navigationCS.setQueryParam(EQueryParam.am_process_initializer, item._id);
            this.eventCenterS.processInitializers.selectedInitializer.next(item);
        } else await this.resetThisUrl();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickProcessInitializer() {
        if (this.selectedRows.length) this.edit();
    }
}
