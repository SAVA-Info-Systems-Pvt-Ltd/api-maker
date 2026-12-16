import { ChangeDetectorRef, Component, EventEmitter, Input, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { HookViewerDialogC } from 'src/app/shared/c/hook-viewer-dialog/hook-viewer-dialog.c';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EFormMode } from 'common/app/enums/EFormMode';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { IEventData, IFormDataInstance } from 'common/app/enums/IFormDataInstance';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ConfirmationService } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { debounceTime } from 'rxjs/operators';
import { EInstanceType } from 'src/app/enums/shared/EInstanceType';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { IInstance } from 'src/app/interfaces/shared/models/IInstance';
import { InstanceS } from 'src/app/services/models/instance.s';
import { MigrationRecorderS } from 'src/app/services/models/migration-recorder.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { BulkSchemaGeneratorC } from './bulk-schema-generator/bulk-schema-generator.c';
import { DatabaseCompactC } from './database-compact/database-compact.c';
import { DatabasesFormC } from './databases-form/databases-form.c';
import { DropDialogC } from '../drop-dialog/drop-dialog.c';
import { SchemaSyncS } from '../table-designer/schema-sync.s';
import { IBaseDropdown } from '../../../../interfaces/shared/IBaseDropdown';

declare let moment: any;

@Component({
    selector: 'app-w-databases',
    templateUrl: './databases.c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class DatabasesC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = true;
    @Input('showHooksCount') showHooksCount = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('IsFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;
    @Input() groupFilter?: string;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<IDatabase> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    rows: IDatabase[] = [];
    rowsMap: { [db: string]: IDatabase } = {};
    instanceType: EInstanceType;
    EInstanceType = EInstanceType;
    selectedRows: IDatabase[] = [];
    gridKey = IModelBaseProps._id;

    /** The kinds of database a database is made of here. */
    readonly creatableKinds: string[] = [EInstanceType.MONGO_DB, EInstanceType.MYSQL_DB, EInstanceType.MARIA_DB, EInstanceType.POSTGRE_SQL_DB];

    @ViewChild('databasesFormC') databasesFormC: DatabasesFormC;
    @ViewChild('bulkSchemaGeneratorC') bulkSchemaGeneratorC: BulkSchemaGeneratorC;
    @ViewChild('hookViewerDialogC') hookViewerDialogC: HookViewerDialogC;
    @ViewChild('databaseCompactC') databaseCompactC: DatabaseCompactC;
    @ViewChild('dropDialogC') dropDialogC: DropDialogC;

    constructor(
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private confirmationService: ConfirmationService,
        private navigationCS: NavigationCS,
        public constantsS: ConstantsS,
        private cd: ChangeDetectorRef,
        public eventCenterS: EventCenterS,
        private schemaSyncS: SchemaSyncS,
        public recorderS: MigrationRecorderS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.databasesFormC.hideModal();
                await this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.databasesFormC.hideModal();
                await this.loadGridData();
            }
        }));

        this.eventCenterS.database.selectedDatabases.next([]);

        if (this.isFilterLogTable) {
            this.subscriptions.push(this.eventCenterS.filterInLog.instanceIds
                .pipe(debounceTime(300))
                .subscribe(async (instances: string[]) => {
                    await this.loadGridData();
                }));
        } else if (this.isDependentOnGroup) {
            this.subscriptions.push(this.eventCenterS.group.instanceIds
                .pipe(debounceTime(300))
                .subscribe(async (instances: string[]) => {
                    await this.loadGridData();
                }));
        } else {
            this.subscriptions.push(this.eventCenterS.instance.selectedInstances
                .pipe(debounceTime(300))
                .subscribe(async (instances: IInstance[]) => {
                    const instance: IInstance = instances[0];
                    if (instance) this.instanceType = instance.type;
                    else this.instanceType = undefined;

                    await this.resetGridAndUrl();
                    await this.loadGridData();
                }));
        }
        this.subscriptions.push(this.eventCenterS.schemaSaved.subscribe(async (res) => {
            if (res) await this.loadGridData();
        }));
    }

    async loadGridData() {
        let instances: IInstance[] | string[] = [];
        if (this.isDependentOnGroup) {
            instances = this.eventCenterS.group.instanceIds.value;
            if (!instances.length) {
                this.resetGridAndUrl();
                return;
            }
        } else if (this.isFilterLogTable) {
            instances = this.eventCenterS.filterInLog.instanceIds.value;
            if (!instances.length) {
                this.resetGridAndUrl();
                return;
            }
        } else {
            instances = this.eventCenterS.instance.selectedInstances.value;
            if (!instances || instances.length === 0 || !instances[0].active) {
                this.resetGridAndUrl();
                return;
            }
        }

        this.loading.grid = true;

        this.subscriptions.push(this.instanceS.getDatabases<[IDatabase[]]>(<any>instances).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = <any>_.flatten(res.data || []);
                for (const item of this.rows) item.sizeUser = (typeof item.storageSize === 'number') ? this.generalS.bytesToSize(item.storageSize) : item.storageSize;
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            } else this.resetGridAndUrl();

            if (this.showHooksCount) await this.instanceS.setHooksCountInDatabaseArr((<IInstance><any>instances[0]).name, this.rows, this.groupFilter);

            // below section is useful in group selection & log profile selection.
            if (this.isDependentOnGroup || this.isFilterLogTable) {
                const groupDatabaseNames = this.eventCenterS.group.databaseNames.value;
                const filterInLogDatabaseNames = this.eventCenterS.filterInLog.databaseIds.value;

                let oldDatabaseNamesArr;
                if (this.isDependentOnGroup) oldDatabaseNamesArr = groupDatabaseNames;
                else if (this.isFilterLogTable) oldDatabaseNamesArr = filterInLogDatabaseNames;

                const newSelectionArray = _.intersection(_.keys(this.rowsMap), oldDatabaseNamesArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedDatabases: IDatabase[] = [];
                for (const urlDatabase of newSelectionArray) if (this.rowsMap[urlDatabase]) selectedDatabases.push(this.rowsMap[urlDatabase]);
                this.selectedRows = selectedDatabases;
                this.eventCenterS.database.selectedDatabases.next(selectedDatabases);
                this.setDatabaseIds(selectedDatabases);
            } else {
                const urlDatabases = this.navigationCS.getQueryParam(EQueryParam.database);
                if (urlDatabases) {
                    const urlArr = urlDatabases.split(',');
                    const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                    const selectedDatabases: IDatabase[] = [];
                    for (const urlDatabase of newSelectionArray) if (this.rowsMap[urlDatabase]) selectedDatabases.push(this.rowsMap[urlDatabase]);
                    this.selectedRows = selectedDatabases;
                    this.eventCenterS.database.selectedDatabases.next(selectedDatabases);
                    this.setDatabaseIds(selectedDatabases);
                }
            }

            this.loading.grid = false;
            this.cd.detectChanges();
        }, (error) => {
            this.loading.grid = false;
            this.notificationS.showErrorMessageFromErrorObject(error);
            this.resetGridAndUrl();
        }));
    }

    private async resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.eventCenterS.database.selectedDatabases.next([]);
        this.eventCenterS.group.databaseNames.next([]);
    }

    get canCreateDatabase(): boolean {
        return this.creatableKinds.includes(this.instanceType);
    }

    add() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        this.databasesFormC.showModal();
    }

    async bulkSchemaCreation() {
        this.data.formData = undefined;
        this.data.mode = EFormMode.ADD;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_ADD_MODE });
        await this.bulkSchemaGeneratorC.showSchemaModal();
    }

    /** Opens the database chosen with the options it was made with : renamed, or given others. */
    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.databasesFormC.showModal();
    }

    /** Removes the database chosen : the statements are shown, what goes with it is said, and its name is typed.
     * The schemas of API Maker of its tables go too when the person wants. */
    async removeDatabase() {
        const row = this.selectedRows[0];
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        if (!row || !instance) return;
        const kind = this.instanceType;
        const force: { [kind: string]: { label: string; hint: string } } = {
            [EInstanceType.POSTGRE_SQL_DB]: {
                label: 'Close the connections to it first (pg_terminate_backend)',
                hint: 'This server closes its own connections first. Else PostgreSQL refuses while another program or another API Maker server is connected to it.',
            },
        };
        let schemas: { _id: string; collectionName: string }[] = [];
        const preview = async (chosen: { force: boolean }) => {
            const res = await this.instanceS.removeDatabase(instance.name, {
                database: row.db,
                force: chosen.force,
            });
            schemas = res.data.schemas || [];
            return res.data;
        };
        // The schemas of its tables are known before the dialog says how many go.
        try {
            await preview({ force: false });
        } catch (_e) {
            schemas = [];
        }
        const choice = await this.dropDialogC.show({
            what: 'database',
            name: row.db,
            where: instance.name,
            consequence: kind === EInstanceType.MONGO_DB
                ? `The database ${row.db}, every collection and every document in it are removed.`
                : `The database ${row.db}, every table and every row in it are removed.`,
            schemas: schemas.length,
            force: force[kind] || null,
            preview,
            record: { operation: 'DROP_DATABASE', about: row.db },
        });
        if (!choice) return;
        this.loading.grid = true;
        try {
            const record = this.recorderS.bodyOf(this.recorderS.choice, 'DROP_DATABASE', { name: row.db, summary: `Remove database ${row.db}` });
            const res = await this.instanceS.removeDatabase(instance.name, {
                database: row.db,
                force: choice.force,
                run: true,
                ...(record ? { record } : {}),
            });
            const failed = res.data.report?.statements?.find(statement => statement.status === 'failed');
            if (failed) {
                this.notificationS.showError(failed.error?.message || `The database ${row.db} could not be removed.`);
                return;
            }
            this.recorderS.told(res.data);
            let removed = 0;
            if (choice.removeSchemas && schemas.length) removed = await this.schemaSyncS.remove(schemas.map(schema => schema._id));
            this.notificationS.showSuccess(`The database ${row.db} is removed${removed ? `, with ${removed} schema${removed === 1 ? '' : 's'}` : ''}.`);
            this.selectedRows.length = 0;
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, `The database ${row.db} could not be removed.`);
        } finally {
            this.loading.grid = false;
            await this.loadGridData();
        }
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.databasesFormC.showModal();
    }

    async compactDatabase() {
        const database = this.selectedRows[0];
        await this.databaseCompactC.showModal({
            instanceName: database.instanceName,
            database: database.db,
        });
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.database.removePermanentConfirm(this.selectedRows[0]?.db),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.selectedRows[0].db;
        this.loading.grid = true;
        try {
            const res = await this.instanceS.dropDatabase<IInstance>(instance, database).toPromise();
            this.loading.grid = false;
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.database.removePermanent);
                this.selectedRows.length = 0; // make it 0 because currently selected row might not available.
                this.loadGridData();
            } else {
                this.notificationS.showErrorFromResponse(res, this.constantsS.database.removePermanentError);
            }
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.loading.grid = false;
        }
    }

    async databaseSelected() {
        this.eventCenterS.database.selectedDatabases.next(this.selectedRows);

        if (!this.isDependentOnGroup && !this.isFilterLogTable) {
            await this.navigationCS.setQueryParam(EQueryParam.database, _.map(this.selectedRows, '_id').join(',') || null);
            await this.generalS.resetUrlParams([EQueryParam.collection, EQueryParam.collection_api]);
        } else this.setDatabaseIds(this.selectedRows);
    }

    setDatabaseIds(rows: IDatabase[]) {
        rows = rows || [];
        const idArr = _.map(rows, '_id');
        this.eventCenterS.group.databaseNames.next(idArr);
        this.eventCenterS.filterInLog.databaseIds.next(idArr);
        this.eventCenterS.filterInLog.databaseNames.next(_.map(rows, 'db'));
    }

    async openHookViewer(database: IDatabase, hookType: 'pre' | 'post') {
        try {
            const hooks = await this.instanceS.getDatabaseHooksDetail(database.instanceName, database.db, hookType);
            this.hookViewerDialogC.showModal({
                title: `${database.db} — ${hookType === 'pre' ? 'Pre' : 'Post'} Hooks`,
                hookType,
                hooks,
                groupFilter: this.groupFilter,
                saveFn: async (updatedHooks, changed) => {
                    await this.instanceS.saveDatabaseHooks(database.instanceName, database.db, hookType, updatedHooks);
                    if (changed) this.notificationS.showSuccess('Database hooks saved.');
                    if (this.showHooksCount) await this.instanceS.setHooksCountInDatabaseArr(database.instanceName, this.rows, this.groupFilter);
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

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
