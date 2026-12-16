import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, OnDestroy, OnInit, ViewChild, Input } from '@angular/core';
import { Router } from '@angular/router';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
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
import { IDBMigration, IDBMigration_P, IDBMigration_S } from '../../../../interfaces/shared/models/IDBMigration';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { DatabasesMigrationS } from '../../../../services/models/databases-migration.s';
import { InstanceS } from '../../../../services/models/instance.s';
import { UserS } from '../../../../services/models/user.s';
import { DatabasesMigrationFormC } from '../databases-migration-form/databases-migration-form.c';
import { ConfirmationService } from 'primeng/api';
import { IRecorderScript, MigrationRecorderS } from '../../../../services/models/migration-recorder.s';
import { RecordedChangesC } from '../recorded-changes/recorded-changes.c';

@Component({
    selector: 'app-databases-migration-list',
    templateUrl: './databases-migration-list.c.html',
    styles: [`
        .dm-rec {
            display: inline-flex; align-items: center; gap: 0.3rem; flex: none; margin-left: 0.45rem; padding: 0.05rem 0.45rem;
            border: 1px solid rgba(var(--am-red-65-rgb), .45); border-radius: 999px; background: rgba(var(--am-red-65-rgb), .1);
            color: var(--g-strong); font-size: 0.7rem; line-height: 1.4; cursor: pointer; white-space: nowrap;
        }
        .dm-rec:hover { border-color: rgba(var(--am-red-65-rgb), .8); }
        .dm-rec__dot { width: 7px; height: 7px; border-radius: 50%; background: var(--am-red-65); }
        .dm-rec--waiting { border-color: rgba(var(--am-amber-69-rgb), .6); background: rgba(var(--am-amber-69-rgb), .12); }
        :host-context(html.LIGHT) .dm-rec__dot { background: var(--am-red-46); }
    `],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DatabasesMigrationListC implements OnInit, OnDestroy {
    @Input('showCheckbox') showCheckbox = true;
    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IDBMigration> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IDBMigration[] = [];
    rowsMap: { [_id: string]: IDBMigration } = {};
    showAll: boolean = false;
    EUserType = EUserType;
    gridKey = IModelBaseProps._id;
    EAPICategory = EAPICategory;

    selectedRows: IDBMigration[] = [];

    @ViewChild('databasesMigrationFormC') databasesMigrationFormC: DatabasesMigrationFormC;
    @ViewChild('recordedChangesC') recordedChangesC: RecordedChangesC;

    /** The scripts which hold changes the panel recorded, by their names : how many, how many wait here. */
    recorded: { [name: string]: IRecorderScript } = {};

    constructor(private dbMigrationS: DatabasesMigrationS,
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
                public cd: ChangeDetectorRef,
                private recorderS: MigrationRecorderS) {
    }

    async ngOnInit() {
        this.eventCenterS.dbMigration.selectedDbMigration.next(undefined);
        await this.loadGridData();
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.databasesMigrationFormC.hideModal();
                await this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.databasesMigrationFormC.hideModal();
                await this.loadGridData();
            }
        }));
        this.generalS.setNewTitle('Database Migration');
    }

    async loadGridData() {
        this.loading.grid = true;
        const userData: IUser = (await this.userS.getById<IUser>(this.authCS.gUser._id).toPromise()).data;
        userData.executedMigrationScripts = userData.executedMigrationScripts || {};
        const queryDbMigration: IQueryFormat = {
            find: <IDBMigration_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IDBMigration_S>{
                name: 1,
                label: 1,
                active: 1,
                user: 1,
                order: 1,
                // The language and the runtime of the code : the list shows their logos.
                codeLanguage: 1,
                codeRuntime: 1,
            },
            sort: <IDBMigration_S>{ order: 1 },
        };
        if (this.showAll) delete queryDbMigration.find.active;
        const res = <any>await this.dbMigrationS.query<IDBMigration>(queryDbMigration).toPromise();
        if (res) {
            this.selectedRows = [];
            this.rows = res.data;
            this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
        }
        for (const dataMigrationScript of this.rows) {
            dataMigrationScript.isScriptExecutedCalculated = userData.executedMigrationScripts[dataMigrationScript.name];
        }
        await this.loadRecorded();

        let id = this.navigationCS.getQueryParam(EQueryParam.am_db_migration);
        if (id) if (!this.rowsMap[id] && this.rows.length) id = this.rows[0]._id;

        if (this.rowsMap[id]) {
            await this.fillData();
        } else {
            this.eventCenterS.dbMigration.selectedDbMigration.next(undefined);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    add() {
        this.data.formData = <any><IDBMigration_P>{
            order: (_.max(_.map(this.rows, 'order')) || 0) + 1,
        };
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({
            action: EFormAction.OPEN_FORM_IN_ADD_MODE,
            data: this.data.formData,
        });
        this.databasesMigrationFormC.showModal();
    }

    async markAll() {
        try {
            this.confirmationService.confirm({
                message: this.cs.dbMigration.markAllConfirm(this.selectedRows.length),
                header: 'Confirmation',
                icon: 'pi pi-exclamation-triangle',
                accept: async () => {
                    await this.markAsExecuted();
                },
            });
        } catch (e) {
            this.ns.showErrorFromResponse(e.error, this.cs.dbMigration.playError);
        }
    }

    async markAsExecuted() {
        this.loading.grid = true;
        this.cd.detectChanges();
        try {
            const userData: IUser = (await this.userS.getById<IUser>(this.authCS.gUser._id).toPromise()).data;
            const userUpdateObj: IUser = <any>{};
            for (let j = 0; j < this.selectedRows.length; j++) {
                userUpdateObj.executedMigrationScripts = userData.executedMigrationScripts;
                userUpdateObj.executedMigrationScripts[this.selectedRows[j].name] = true;
            }
            await this.userS.put<IUser>(this.authCS.gUser._id, userUpdateObj, { select: IModelBaseProps._id }).toPromise();
            // A script of recorded changes marked as executed : this server has its changes, a later run skips them.
            for (const row of this.selectedRows.filter(selected => this.recorded[selected.name]?.pending)) {
                const listed = await this.recorderS.changes(row.name);
                const waiting = listed.changes.filter(change => change.here?.status !== 'APPLIED').map(change => change.id);
                if (waiting.length) await this.recorderS.mark(row.name, waiting, true);
            }
            this.ns.showSuccess('Database migration scripts marked successfully.');
            await this.loadGridData();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to mark database migration scripts.');
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async playAll() {
        try {
            this.confirmationService.confirm({
                message: this.cs.dbMigration.playAllConfirm(this.selectedRows.length),
                header: 'Confirmation',
                icon: 'pi pi-exclamation-triangle',
                accept: async () => {
                    await this.playAllOriginal();
                },
            });
        } catch (e) {
            this.ns.showErrorFromResponse(e.error, this.cs.dbMigration.playError);
        }
    }

    async playAllOriginal() {
        this.loading.grid = true;
        this.cd.detectChanges();
        try {
            const res = await this.instanceS.executeDataMigrationScript<any>(_.map(this.selectedRows, '_id'));
            if (res) {
                this.ns.showSuccess('Database migration scripts executed successfully.');
                await this.loadGridData();
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to execute database migration scripts.');
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async playSingle(testApi: IDBMigration) {
        try {
            this.confirmationService.confirm({
                message: this.cs.dbMigration.playConfirm(testApi?.name),
                header: 'Confirmation',
                icon: 'pi pi-exclamation-triangle',
                accept: async () => {
                    await this.playSingleOriginal(testApi);
                },
            });
        } catch (e) {
            this.ns.showErrorFromResponse(e.error, this.cs.dbMigration.playError);
        }
    }

    async playSingleOriginal(testApi: IDBMigration) {
        this.loading.grid = true;
        this.cd.detectChanges();
        try {
            const res = await this.instanceS.executeDataMigrationScript<any>(testApi._id);
            if (res) {
                this.ns.showSuccess('Database migration script executed successfully.');
                await this.loadGridData();
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to execute database migration script.');
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    edit() {
        this.data.formData = this.rowsMap[_.map(this.selectedRows, '_id')[0]];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.databasesMigrationFormC.showModal();
    }

    async clone() {
        try {
            if (!this.selectedRows[0] || !this.rowsMap[_.map(this.selectedRows, '_id')[0]]) return;
            const selectedRowId = this.rowsMap[_.map(this.selectedRows, '_id')[0]]._id;
            const migration: IDBMigration = (await this.dbMigrationS.getById<any>(selectedRowId).toPromise()).data;
            delete migration._id;
            delete migration.guid;

            migration.name = `${migration.name}-clone`;
            migration.label = `${migration.label} Clone`;
            migration.order = (_.max(_.map(this.rows, 'order')) || 0) + 1;

            const res = await this.dbMigrationS.post<IDBMigration>(migration).toPromise();
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.dbMigration.cloneSuccess);
                this.loadGridData();
            } else this.notificationS.showErrorFromResponse(res, this.constantsS.dbMigration.cloneError);
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, this.constantsS.dbMigration.cloneError);
        }
    }

    /** What the migration recorder says of the scripts : the ones which hold changes recorded in the panel. */
    async loadRecorded() {
        try {
            const scripts = await this.recorderS.scripts(true);
            this.recorded = {};
            for (const script of scripts) if (script.recorder) this.recorded[script.name] = script;
        } catch (_e) {
            // The list works without it : the counts are a help.
            this.recorded = {};
        }
    }

    /** The changes recorded into a script, and what became of each on this server. */
    showRecorded(event: Event, row: IDBMigration) {
        event.stopPropagation();
        this.recordedChangesC.show(row.name, row._id).then();
    }

    async recordedChanged() {
        await this.loadGridData();
    }

    recordedTooltip(row: IDBMigration): string {
        const script = this.recorded[row.name];
        if (!script) return '';
        const changes = script.changes === 1 ? '1 change' : `${script.changes} changes`;
        const waiting = script.pending ? `, ${script.pending} not made on this server yet` : ', all made on this server';
        return `${changes} recorded in the panel${waiting}. Click to see them.`;
    }

    /** Asks before the selected migration scripts are removed. */
    removePermanentDialog() {
        if (this.selectedRows.length > 1) {
            this.removePermanentBulkDialog();
            return;
        }
        this.confirmationService.confirm({
            message: this.cs.dbMigration.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        if (!this.selectedRows.length) return;
        this.loading.grid = true;
        this.cd.detectChanges();
        try {
            await this.hardDelete(this.selectedRows[0]._id);
            this.ns.showSuccess(this.cs.dbMigration.removePermanent);
            await this.loadGridData();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, this.cs.dbMigration.removePermanentError);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    removePermanentBulkDialog() {
        if (this.selectedRows.length < 2) return;
        this.confirmationService.confirm({
            message: this.cs.dbMigration.removePermanentBulkConfirm(this.selectedRows.length),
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
        this.cd.detectChanges();
        const rowsToDelete = this.selectedRows;
        try {
            const results = await Promise.all(rowsToDelete.map((row) => this.dbMigrationS.permanentDelete<IDBMigration>(row._id).toPromise()));
            const failedCount = results.filter((res) => !res.success).length;
            if (failedCount === 0) {
                this.ns.showSuccess(this.cs.dbMigration.removePermanentBulk(rowsToDelete.length));
            } else if (failedCount < rowsToDelete.length) {
                this.ns.showError(`${rowsToDelete.length - failedCount} of ${rowsToDelete.length} database migrations removed. ${failedCount} failed.`);
            } else {
                this.ns.showError(this.cs.dbMigration.removePermanentBulkError);
            }
            await this.loadGridData();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, this.cs.dbMigration.removePermanentBulkError);
        }
        this.loading.grid = false;
        this.cd.detectChanges();
    }

    async hardDelete(removeId) {
        await this.dbMigrationS.permanentDelete<IDBMigration>(removeId).toPromise();
    }

    resetSelectedRows() {
        this.selectedRows.length = 0;
        this.eventCenterS.dbMigration.selectedDbMigration.next(undefined);
    }

    async resetThisUrl() {
        this.eventCenterS.dbMigration.selectedDbMigration.next(undefined);
        await this.navigationCS.setQueryParam(EQueryParam.am_db_migration, null);
    }

    async itemSelected() {
        await this.resetThisUrl();
        setTimeout(this.fillData.bind(this));
    }

    async fillData() {
        if (!this.selectedRows.length) {
            await this.navigationCS.setQueryParam(EQueryParam.am_db_migration, '');
            this.eventCenterS.dbMigration.selectedDbMigration.next(null);
            return;
        }
        const item = this.selectedRows[0];

        if (item) {
            await this.navigationCS.setQueryParam(EQueryParam.am_db_migration, item._id);
            this.eventCenterS.dbMigration.selectedDbMigration.next(item);
        } else await this.resetThisUrl();
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    dblClickDBMigration() {
        if (this.selectedRows.length) this.edit();
    }

    // async redirectToApiTestingPage(event, testApi: IDBMigration) {
    //     event.stopPropagation();
    //     await this.router.navigate(['/api-info/api-testing/testing'], {
    //         queryParams: {
    //             [EQueryParam.at_category]: EAPICategory.MIGRATION_SCRIPT,
    //             [EQueryParam.at_user]: this.authCS.getUserId(),
    //             [EQueryParam.at_api]: testApi._id,
    //         },
    //     });
    // }
}
