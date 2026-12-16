import { Component, EventEmitter, OnDestroy, OnInit, Output } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { add } from 'lodash';
import { ConfirmationService, FilterMatchMode } from 'primeng/api';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { IAPIResponse } from '../../../../../../assets/schema-types/types';
import { EInstanceType } from '../../../../../enums/shared/EInstanceType';
import { EIndexTypeCommon, ICommonIndexResp } from '../../../../../interfaces/shared/db/index-resp/ICommonIndexResp';
import { IInstance } from '../../../../../interfaces/shared/models/IInstance';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { InstanceS } from '../../../../../services/models/instance.s';
import { MigrationRecorderS } from '../../../../../services/models/migration-recorder.s';
import { EventCenterS } from '../../../../../services/utils/event-center.s';
import { EIndexOrderMySQL } from '../../../../../interfaces/shared/models/IIndexCreateLogs';
import { IIDCObject } from '../../../../../interfaces/shared/IIDCObject';

declare let moment: any;

@Component({
    selector: 'app-w-index-list',
    templateUrl: './index-list.c.html',
})
export class IndexListC implements OnInit, OnDestroy {
    loading = { form: false };
    subscriptions: ISubscription[] = [];
    selectedIndexes: ICommonIndexResp[] = [];
    gridKey = IModelBaseProps._id;
    FilterMatchMode = FilterMatchMode;
    EIndexTypeCommon = EIndexTypeCommon;
    selectedInstance: IInstance;

    @Output('indexChanged') indexChanged = new EventEmitter<void>();

    indexArray = <ICommonIndexResp[]>[];

    constructor(
        private ns: NotificationCS,
        private confirmationService: ConfirmationService,
        public eventCenterS: EventCenterS,
        private generalS: GeneralCS,
        public instanceS: InstanceS,
        private authCS: AuthCS<IUser>,
        public constantsS: ConstantsS,
        public recorderS: MigrationRecorderS,
    ) {
    }

    ngOnInit(): void {
    }

    showModal() {
        $('#idListOfIndexModal').modal('show');
        this.loadIndexesOfCollection().then();
    }

    hideModal() {
        $('#idListOfIndexModal').modal('hide');
        this.selectedInstance = undefined;
    }

    async loadIndexesOfCollection() {
        this.loading.form = true;
        try {
            this.indexArray = [];
            const body = [<IIDCObject>{
                instanceName: this.eventCenterS.instance?.selectedInstances?.value[0]?.name,
                databaseName: this.eventCenterS.database?.selectedDatabases?.value[0]?.db,
                collectionName: this.eventCenterS.collection?.selectedCollections?.value[0]?.name,
            }];
            this.selectedInstance = this.eventCenterS.instance?.selectedInstances?.value[0];

            const res: IAPIResponse<any> = await this.instanceS.getIndexes<any>(body);
            this.selectedIndexes = [];
            this.indexArray = res.data?.[0] || [];
            this.processData(this.indexArray);
        } catch (e) {
            console.log(e);
            this.ns.showErrorFromResponse(e.error || e, 'Unable to create index.');
        }
        this.loading.form = false;
    }

    processData(arr: ICommonIndexResp[]) {
        for (const item of arr) {
            if (this.selectedInstance.type === EInstanceType.MONGO_DB) {
                item.keyDisplay = JSON.stringify(item.key, null, 4);
            } else if (this.selectedInstance.type === EInstanceType.MYSQL_DB) {
                const fieldDisplayArr = [];
                for (const keyName in item.key) {
                    const value = item.key[keyName];
                    let outStr = keyName;
                    if (value === 1) outStr += ' ' + EIndexOrderMySQL.ASC;
                    else if (value === -1) outStr += ' ' + EIndexOrderMySQL.DESC;
                    fieldDisplayArr.push(outStr);
                }
                item.keyDisplay = fieldDisplayArr.join(', ');
            } else if (this.selectedInstance.type === EInstanceType.MARIA_DB) {
                const fieldDisplayArr = [];
                for (const keyName in item.key) {
                    fieldDisplayArr.push(keyName);
                }
                item.keyDisplay = fieldDisplayArr.join(', ');
            } else if (this.selectedInstance.type === EInstanceType.POSTGRE_SQL_DB) {
                const fieldDisplayArr = [];
                for (const keyName in item.key) {
                    const value = item.key[keyName];
                    let outStr = keyName;
                    if (value === 1) outStr += ' ' + EIndexOrderMySQL.ASC;
                    else if (value === -1) outStr += ' ' + EIndexOrderMySQL.DESC;
                    fieldDisplayArr.push(outStr);
                }
                item.keyDisplay = fieldDisplayArr.join(', ');
            }
        }
    }

    async removeIndex(data: ICommonIndexResp) {
        this.confirmationService.confirm({
            message: this.constantsS.indexing.removeIndexConfirmation(data?.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.removeIndexInternal(data);
            },
        });
    }

    async removeIndexInternal(data: ICommonIndexResp) {
        this.loading.form = true;
        try {
            const body = [<IIDCObject>{
                instanceName: this.eventCenterS.instance?.selectedInstances?.value[0]?.name,
                databaseName: this.eventCenterS.database?.selectedDatabases?.value[0]?.db,
                collectionName: this.eventCenterS.collection?.selectedCollections?.value[0]?.name,
                indexNames: [data.name],
            }];
            await this.instanceS.dropIndexes<any>(body);
            await this.recordDrop(body[0], data.name);
            await this.loadIndexesOfCollection();
            this.indexChanged.emit();
        } catch (e) {
            console.log(e);
            this.ns.showErrorFromResponse(e.error || e, 'Unable to drop index.');
        }
        this.loading.form = false;
    }

    /** The index removed, recorded into the migration script the person chose : every server removes it too. */
    private async recordDrop(where: IIDCObject, name: string) {
        const table = where.collectionName;
        const record = this.recorderS.bodyOf(this.recorderS.choice, 'DROP_INDEX', { table, summary: `Remove index ${name} on ${table}` });
        if (!record) return;
        const change: any = {
            operation: 'DROP_INDEX',
            instance: where.instanceName,
            database: where.databaseName,
            table,
            index: { name },
        };
        try {
            this.recorderS.told(await this.recorderS.record(record, change));
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'The index was removed, but could not be recorded into the migration script.');
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }

    protected readonly add = add;
    protected readonly EInstanceType = EInstanceType;
}
