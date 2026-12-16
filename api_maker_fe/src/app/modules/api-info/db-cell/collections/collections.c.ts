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
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { IInstance } from 'src/app/interfaces/shared/models/IInstance';
import { InstanceS } from 'src/app/services/models/instance.s';
import { MigrationRecorderS } from 'src/app/services/models/migration-recorder.s';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { CollectionsFormC } from './collections-form/collections-form.c';
import { IndexListC } from './index-list/index-list.c';
import { TableDesignerC } from '../table-designer/table-designer.c';
import { DropDialogC } from '../drop-dialog/drop-dialog.c';
import { SchemaSyncDialogC } from '../schema-sync-dialog/schema-sync-dialog.c';
import { SchemaSyncS } from '../table-designer/schema-sync.s';
import { ISyncStatus, syncWords } from '../table-designer/table-designer-model';
import { IAPIResponse } from '../../../../../assets/schema-types/types';
import { ICommonGetCountResp, ICommonIndexResp } from '../../../../interfaces/shared/db/index-resp/ICommonIndexResp';
import { IIDCObject } from '../../../../interfaces/shared/IIDCObject';
import { EAPICategory } from '../../../../enums/shared/EAPICategory';

@Component({
    selector: 'app-w-collections',
    templateUrl: './collections.c.html',
    styles: [`
        .copy-cell .copy-icon { opacity: 0; transition: opacity 0.15s ease-in-out; }
        .copy-cell:hover .copy-icon { opacity: 1; }
        .copy-cell .copy-icon:hover { color: var(--am-blue-52); }
    `],
})
export class CollectionsC implements OnInit, OnDestroy {
    @Input('IsReadOnly') isReadOnly = false;
    @Input('showCheckbox') showCheckbox = true;
    @Input('showHooksCount') showHooksCount = false;
    @Input('IsDependentOnGroup') isDependentOnGroup = false;
    @Input('IsBulkSchemaGenerator') IsBulkSchemaGenerator = false;
    @Input('IsFilterLogTable') isFilterLogTable = false;
    @Input('metaKeySelection') metaKeySelection = true;
    @Input('showIndexInUI') showIndexInUI = false;
    @Input('showTableCountInUI') showTableCountInUI = false;
    @Input() groupFilter?: string;

    loading = { grid: false };
    subscriptions: ISubscription[] = [];
    data: IFormDataInstance<ICollection> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter<IEventData>(),
        formData: undefined,
    };

    rows: ICollection[] = [];
    rowsMap: { [name: string]: ICollection } = {};
    instanceType: EInstanceType;
    EInstanceType = EInstanceType;
    selectedRows: ICollection[] = [];
    gridKey = IModelBaseProps._id;
    addCollectionFromApiMaker: boolean = false;
    /** The kinds of database whose tables the designer makes. */
    readonly designedKinds: string[] = [EInstanceType.MONGO_DB, EInstanceType.MYSQL_DB, EInstanceType.MARIA_DB, EInstanceType.POSTGRE_SQL_DB];
    isVisibleTableChange = false;
    readonly EAPICategory = EAPICategory;

    @ViewChild('collectionsFormC') collectionsFormC: CollectionsFormC;
    @ViewChild('indexListC') indexListC: IndexListC;
    @ViewChild('hookViewerDialogC') hookViewerDialogC: HookViewerDialogC;
    @ViewChild('tableDesignerC') tableDesignerC: TableDesignerC;
    @ViewChild('dropDialogC') dropDialogC: DropDialogC;
    @ViewChild('schemaSyncDialogC') schemaSyncDialogC: SchemaSyncDialogC;

    /** Whether each table says what its schema of API Maker says, by the name of the table. */
    syncOf: { [table: string]: ISyncStatus } = {};
    private syncAsked = 0;

    constructor(
        private instanceS: InstanceS,
        private generalS: GeneralCS,
        private notificationS: NotificationCS,
        private navigationCS: NavigationCS,
        public constantsS: ConstantsS,
        private cd: ChangeDetectorRef,
        public eventCenterS: EventCenterS,
        private confirmationService: ConfirmationService,
        private schemaSyncS: SchemaSyncS,
        public recorderS: MigrationRecorderS,
    ) {
    }

    ngOnInit(): void {
        this.subscriptions.push(this.data.eventChannel.subscribe(async (data: IEventData) => {
            if (data.action === EFormAction.SAVED) {
                this.collectionsFormC.hideModal();
                await this.loadGridData();
            } else if (data.action === EFormAction.UPDATED) {
                this.collectionsFormC.hideModal();
                await this.loadGridData();
            }
        }));

        this.eventCenterS.collection.selectedCollections.next([]);

        this.subscriptions.push(this.eventCenterS.database.selectedDatabases
            .pipe(debounceTime(300))
            .subscribe(async (databases: IDatabase[]) => {
                await this.loadGridData();
            }));

        this.subscriptions.push(this.eventCenterS.instance.selectedInstances
            .pipe(debounceTime(300))
            .subscribe(async (instances: IInstance[]) => {
                const instance: IInstance = instances[0];
                if (instance) this.instanceType = instance.type;
                else this.instanceType = undefined;
                this.addCollectionFromApiMaker = false;
                if (this.instanceType === 'MONGO_DB') this.addCollectionFromApiMaker = true;
            }));
    }


    private async resetGridAndUrl() {
        this.rows = [];
        this.selectedRows = [];
        this.rowsMap = {};
        this.eventCenterS.collection.selectedCollections.next([]);
        // await this.navigationCS.setQueryParameter(EQueryParam.collection, null);
    }

    async loadGridData() {
        const databases: IDatabase [] = this.eventCenterS.database.selectedDatabases.value; // databasesC is setting it for group and other cases so no need to handle group case separately.

        if (!databases || databases.length === 0 || !databases[0]) {
            this.resetGridAndUrl();
            return;
        }

        this.loading.grid = true;
        this.isVisibleTableChange = false;
        this.resetGridAndUrl();
        this.subscriptions.push(this.instanceS.getCollections<any[]>(databases).subscribe(async (res) => {
            if (res.success) {
                this.selectedRows = [];
                this.rows = <any>_.flatten(res.data || []);
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
                // The traffic of a table adds up the calls of its APIs : one read for the whole database.

                if (this.showHooksCount) await this.instanceS.setHooksCountInCollectionArr((<IDatabase><any>databases[0]).instanceName, (<IDatabase><any>databases[0]).db, this.rows, this.groupFilter);

                // if there is any change found then show that column.
                for (const row of this.rows) {
                    if (row.isChangeHappenedInTable) {
                        this.isVisibleTableChange = true;
                        break;
                    }
                }
            } else this.resetGridAndUrl();

            const urlCollections = this.navigationCS.getQueryParam(EQueryParam.collection)
                || (this.isFilterLogTable ? this.eventCenterS.filterInLog.collectionIds.value.join(',') : this.eventCenterS.group.collectionNames.value.join(','));
            if (urlCollections) {
                const urlArr = urlCollections.split(',');
                const newSelectionArray = _.intersection(_.keys(this.rowsMap), urlArr); // intersection to remove current checked which are no longer useful because of parent value check

                const selectedCollections: ICollection[] = [];
                for (const urlCollection of newSelectionArray) if (this.rowsMap[urlCollection]) selectedCollections.push(this.rowsMap[urlCollection]);
                this.selectedRows = selectedCollections;
                this.eventCenterS.collection.selectedCollections.next(selectedCollections);
                if (this.isDependentOnGroup) this.eventCenterS.group.collectionNames.next(newSelectionArray);
                if (this.isFilterLogTable) {
                    this.eventCenterS.filterInLog.collectionIds.next(newSelectionArray);
                    this.eventCenterS.filterInLog.collectionNames.next(_.map(this.selectedRows, 'name'));
                }
            }

            if (this.showIndexInUI) this.fillIndexCountInRows().then();
            if (this.showTableCountInUI) this.fillTableCountInRows().then();
            this.fillSyncStatus().then();

            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    async fillIndexCountInRows() {
        const reqBody: Partial<IIDCObject>[] = [];
        const sentRows = [];

        for (const row of this.rows) {
            if (row.isCollectionDeleted) continue;
            reqBody.push({
                instanceName: row.instanceName,
                databaseName: row.databaseName,
                collectionName: row.name,
            });
            sentRows.push(row);
        }
        const res: IAPIResponse<any> = await this.instanceS.getIndexes<any>(reqBody);
        for (let i = 0; i < sentRows.length; i++) {
            const row = sentRows[i];
            const indexList: ICommonIndexResp[] = res.data[i] || [];
            row.indexCount = indexList?.length;
            const indexNames: string[] = indexList.map(o => o.name);
            for (let j = 0; j < indexNames.length; j++) indexNames[j] = `✓ ${indexNames[j]}`;
            row.indexCountTooltip = indexNames.join('\n');
        }
    }

    async fillTableCountInRows() {
        const reqBody: Partial<IIDCObject>[] = [];
        for (const row of this.rows) {
            reqBody.push({
                instanceName: row.instanceName,
                databaseName: row.databaseName,
                collectionName: row.name,
            });
        }
        const res: IAPIResponse<any> = await this.instanceS.getTableCount<any>(reqBody);
        const resDataArr: ICommonGetCountResp[] = res.data;
        for (let i = 0; i < this.rows.length; i++) {
            const row = this.rows[i];
            row.tableCount = resDataArr[i].count;
        }
    }

    /** Whether each table says what its schema of API Maker says : one question for the tables of the database. */
    async fillSyncStatus() {
        this.syncOf = {};
        if (!this.canDesign || this.IsBulkSchemaGenerator || this.isDependentOnGroup || this.isFilterLogTable) return;
        if (!this.rows.some(row => row.schemaIsGenerated)) return;
        const asked = ++this.syncAsked;
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0];
        try {
            const res = await this.instanceS.syncStatus(instance.name, {
                database: database.db,
            });
            if (asked !== this.syncAsked) return;
            for (const status of res.data || []) this.syncOf[status.table] = status;
            this.cd.detectChanges();
        } catch (_e) {
            // The marks are a help : a list without them is a list.
        }
    }

    /** What a table and its schema differ in, for the mark of the row. */
    syncTooltip(row: ICollection): string {
        const status = this.syncOf[row.name];
        if (!status) return '';
        if (status.state === 'tableMissing') return 'The table is gone : click to remove its schema.';
        const lines = (status.differences || []).slice(0, 6).map(difference => `• ${difference.field} : ${syncWords(difference.what)}`);
        const more = (status.differences || []).length > 6 ? `\n… and ${status.differences.length - 6} more` : '';
        return `The table and its schema differ — click to sync :\n${lines.join('\n')}${more}`;
    }

    /** The dialog which settles what a table and its schema differ in. */
    openSync(row: ICollection) {
        const status = this.syncOf[row.name];
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0];
        if (!status || !instance || !database) return;
        this.schemaSyncDialogC.show({
            instanceName: instance.name,
            database: database.db,
            status,
            mongo: this.instanceType === EInstanceType.MONGO_DB,
        });
    }

    /** The designer opens on a table with the columns its schema asks for. */
    tableFollowsSchema(asked: { table: string; columns: { [field: string]: any }; fields: string[] }) {
        this.editTable(asked.table, {
            columns: asked.columns,
            fields: asked.fields,
        });
    }

    /** A schema was saved or removed elsewhere : the marks are read again. */
    async syncChanged() {
        await this.loadGridData();
    }

    /** Whether a table can be designed here : an instance of a kind the designer knows, and one database chosen. */
    get canDesign(): boolean {
        return !!this.eventCenterS.instance.selectedInstances.value?.length
            && this.eventCenterS.database.selectedDatabases.value?.length === 1
            && this.designedKinds.includes(this.instanceType);
    }

    /** Opens the designer of tables on the database chosen : to design a table, or to run a script. */
    add(tab: 'design' | 'script' = 'design') {
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0];
        if (!instance || !database) return;
        this.tableDesignerC.showModal({
            instanceName: instance.name,
            database: database.db,
            tables: this.rows.filter(row => !row.isCollectionDeleted).map(row => row.name),
        }, tab);
    }

    /** A table was made, changed or removed, or a script ran : the tables are read again. */
    async designerChanged() {
        await this.loadGridData();
    }

    /** Opens the designer on a table there is, every field filled : what it changes runs as ALTER statements. */
    editTable(table?: string, asked?: { columns: { [field: string]: any }; fields?: string[] }) {
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0];
        const name = table || this.selectedRows[0]?.name;
        if (!instance || !database || !name) return;
        this.tableDesignerC.showModal({
            instanceName: instance.name,
            database: database.db,
            tables: this.rows.filter(row => !row.isCollectionDeleted).map(row => row.name),
            table: name,
            asked,
        });
    }

    /** Removes the table chosen : the statement is shown, what goes with it is said, and its name is typed. Its schema
     * of API Maker goes too when the person wants. */
    async removeTable() {
        const row = this.selectedRows[0];
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0];
        if (!row || !instance || !database) return;
        const kind = this.instanceType;
        const mongo = kind === EInstanceType.MONGO_DB;
        const what = mongo ? 'collection' : 'table';
        const cascades = kind === EInstanceType.POSTGRE_SQL_DB;
        const status = this.syncOf[row.name];
        const choice = await this.dropDialogC.show({
            what,
            name: row.name,
            where: `${instance.name} › ${database.db}`,
            consequence: mongo ? `The collection ${row.name} and every document in it are removed.` : `The table ${row.name}, every row in it, its indexes and its keys are removed.`,
            schemas: row.schemaIsGenerated && status?.schemaId ? 1 : 0,
            cascade: cascades
                ? {
                    label: 'With what refers to it : the foreign keys of other tables, its views (CASCADE)',
                    hint: 'Else the statement fails while something refers to it.',
                }
                : null,
            preview: async (chosen) => (await this.instanceS.removeTable(instance.name, {
                database: database.db,
                table: row.name,
                cascade: chosen.cascade,
            })).data,
            record: { operation: 'DROP_TABLE', about: row.name },
        });
        if (!choice) return;
        this.loading.grid = true;
        try {
            const record = this.recorderS.bodyOf(this.recorderS.choice, 'DROP_TABLE', {
                table: row.name,
                summary: `Remove ${what} ${row.name}${choice.cascade ? ', with what refers to it' : ''}`,
            });
            const res = await this.instanceS.removeTable(instance.name, {
                database: database.db,
                table: row.name,
                cascade: choice.cascade,
                run: true,
                ...(record ? { record } : {}),
            });
            const failed = res.data.report?.statements?.find(statement => statement.status === 'failed');
            if (failed) {
                this.notificationS.showError(failed.error?.message || `The ${what} ${row.name} could not be removed.`);
                return;
            }
            this.recorderS.told(res.data);
            let removedSchemas = 0;
            if (choice.removeSchemas && status?.schemaId) removedSchemas = await this.schemaSyncS.remove([status.schemaId]);
            this.notificationS.showSuccess(`The ${what} ${row.name} is removed${removedSchemas ? ', with its schema' : ''}.`);
            this.selectedRows.length = 0;
        } catch (e) {
            this.notificationS.showErrorFromResponse(e.error || e, `The ${what} ${row.name} could not be removed.`);
        } finally {
            this.loading.grid = false;
            await this.loadGridData();
        }
    }

    view() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.VIEW;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_VIEW_MODE });
        this.collectionsFormC.showModal();
    }

    edit() {
        this.data.formData = this.selectedRows[0];
        this.data.mode = EFormMode.EDIT;
        this.data.eventChannel.emit({ action: EFormAction.OPEN_FORM_IN_EDIT_MODE });
        this.collectionsFormC.showModal();
    }

    async removePermanentDialog() {
        this.confirmationService.confirm({
            message: this.constantsS.collection.removePermanentConfirm(this.selectedRows[0]?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removePermanent();
            },
        });
    }

    async removePermanent() {
        const instance = this.eventCenterS.instance.selectedInstances.value[0];
        const database = this.eventCenterS.database.selectedDatabases.value[0].db;
        const collection = this.selectedRows[0].name;
        this.loading.grid = true;
        try {
            const res = await this.instanceS.dropCollection<ICollection>(instance, database, collection).toPromise();
            this.loading.grid = false;
            if (res.success) {
                this.notificationS.showSuccess(this.constantsS.collection.removePermanent);
                this.selectedRows.length = 0; // make it 0 because currently selected row might not available.
                this.loadGridData();
            } else {
                this.notificationS.showErrorFromResponse(res, this.constantsS.collection.removePermanentError);
            }
        } catch (e) {
            this.notificationS.showErrorMessageFromErrorObject(e);
            this.loading.grid = false;
        }
    }

    async collectionSelected() {
        // this.selectedRows = this.generalS.getSelectedRowIds(event, this.gridKey);
        this.eventCenterS.collection.selectedCollections.next(this.selectedRows);

        if (!this.IsBulkSchemaGenerator) {
            if (!this.isDependentOnGroup && !this.isFilterLogTable) {
                await this.navigationCS.setQueryParam(EQueryParam.collection, _.map(this.selectedRows, '_id').join(',') || null);
                await this.navigationCS.setQueryParam(EQueryParam.collection_api, null);
            } else {
                if (this.isDependentOnGroup) this.eventCenterS.group.collectionNames.next(_.map(this.selectedRows, '_id'));
                if (this.isFilterLogTable) {
                    this.eventCenterS.filterInLog.collectionIds.next(_.map(this.selectedRows, '_id'));
                    this.eventCenterS.filterInLog.collectionNames.next(_.map(this.selectedRows, 'name'));
                }
            }
        }
    }

    /** The row of a mark or a count clicked is chosen first, alone : what opens reads the table chosen, and the click on
     * the mark stops there, so the grid does not choose the row by itself. */
    private async chooseRow(row: ICollection) {
        const current = this.selectedRows.length === 1 ? this.selectedRows[0] : null;
        if (current && (current === row || (!!row._id && current._id === row._id))) return;
        this.selectedRows = [row];
        await this.collectionSelected();
    }

    /** Opens the schema of the table chosen. From the mark of a row, that row is chosen first. */
    async menuSchemaClicked(row?: ICollection) {
        if (row) await this.chooseRow(row);
        setTimeout(() => {
            this.eventCenterS.apiCell.eventChannelSchema.emit({ action: EFormAction.OPEN_FORM_IN_DECIDE_MODE });
        }, 100);
    }

    /**
     * Do not stop propagating event for this. It is used in other component.
     * From the mark of a row, that row is chosen first : the schema form compares the table chosen.
     */
    async showComparison(row?: ICollection) {
        if (row) await this.chooseRow(row);
        setTimeout(() => {
            this.eventCenterS.apiCell.eventChannelSchema.emit({
                action: EFormAction.OPEN_FORM_IN_DECIDE_MODE,
                isOpen: 'compareMode',
            });
        }, 100);
    }

    /** Opens the indexes of the table chosen. From the count of a row, that row is chosen first : the list reads the table chosen. */
    async viewIndexModal(row?: ICollection) {
        if (row) await this.chooseRow(row);
        setTimeout(() => {
            if (this.selectedRows?.length && !this.selectedRows[0].isCollectionDeleted) this.indexListC.showModal();
        }, 200);
    }

    async openHookViewer(collection: ICollection, hookType: 'pre' | 'post') {
        try {
            const hooks = await this.instanceS.getCollectionHooksDetail(collection.instanceName, collection.databaseName, collection.name, hookType);
            this.hookViewerDialogC.showModal({
                title: `${collection.name} — ${hookType === 'pre' ? 'Pre' : 'Post'} Hooks`,
                hookType,
                hooks,
                groupFilter: this.groupFilter,
                saveFn: async (updatedHooks, changed) => {
                    await this.instanceS.saveCollectionHooks(collection.instanceName, collection.databaseName, collection.name, hookType, updatedHooks);
                    if (changed) this.notificationS.showSuccess('Collection hooks saved.');
                    if (this.showHooksCount) await this.instanceS.setHooksCountInCollectionArr(collection.instanceName, collection.databaseName, this.rows, this.groupFilter);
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

    /** A double click opens the table in the designer to edit it. On MongoDB, and where the designer cannot, its schema opens. */
    dblClickCollections() {
        if (!this.selectedRows.length) return;
        if (this.instanceType !== EInstanceType.MONGO_DB && this.tableDesignerC && this.canDesign && this.selectedRows.length === 1 && !this.selectedRows[0].isCollectionDeleted) {
            this.editTable();
            return;
        }
        this.eventCenterS.apiCell.eventChannelSchema.emit({ action: EFormAction.OPEN_FORM_IN_DECIDE_MODE });
    }

    indexChanged() {
        this.fillIndexCountInRows().then();
    }
}
