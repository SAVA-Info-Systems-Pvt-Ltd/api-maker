import { ChangeDetectorRef, Component, OnDestroy, OnInit } from '@angular/core';
import { FormBuilder } from '@angular/forms';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { InstanceS } from 'src/app/services/models/instance.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { AuthCS } from '../../../../../../../common/app/services/auth-c.s';
import { IModelBaseProps } from '../../../../../../assets/schema-types/InterfaceProps';
import { IAPIResponse, IResponseError } from '../../../../../../assets/schema-types/types';
import { ICollection } from '../../../../../interfaces/shared/db/ICollection';
import { ISchema, ISchema_P } from '../../../../../interfaces/shared/models/ISchema';
import { IUser } from '../../../../../interfaces/shared/models/IUser';
import { IMongoSchemaRes } from '../../../../../interfaces/shared/plugins/mongodb-schema/IMongoSchemaRes';
import { SchemaS } from '../../../../../services/models/schema.s';

@Component({
    selector: 'app-w-bulk-schema-generator',
    templateUrl: './bulk-schema-generator.c.html',
    styles: [`
    `],
})
export class BulkSchemaGeneratorC implements OnInit, OnDestroy {
    subscriptions: ISubscription[] = [];
    loading = { grid: false };
    rows: ICollection[] = [];
    rowsMap: { [name: string]: ICollection } = {};
    selectedRows: ICollection[] = [];
    gridKey = IModelBaseProps._id;

    constructor(
        private fb: FormBuilder,
        private ns: NotificationCS,
        private instanceS: InstanceS,
        private authCS: AuthCS<IUser>,
        private generalS: GeneralCS,
        private schemaS: SchemaS,
        private cd: ChangeDetectorRef,
        public eventCenterS: EventCenterS,
    ) {
    }

    ngOnInit() {
    }

    async loadGridData() {
        const databases: IDatabase [] = this.eventCenterS.database.selectedDatabases.value; // databasesC is setting it for group and other cases so no need to handle group case separately.
        this.loading.grid = true;
        this.subscriptions.push(this.instanceS.getCollections<any[]>(databases).subscribe((res) => {
            if (res.success) {
                this.selectedRows = [];
                const collectionsWithoutSchema = _.filter(_.flatten(res.data || []), { schemaIsGenerated: false });
                this.rows = <any>_.flatten(collectionsWithoutSchema || []);
                this.rowsMap = _.keyBy(this.rows, IModelBaseProps._id);
            }
            this.loading.grid = false;
            this.cd.detectChanges();
        }));
    }

    async showSchemaModal() {
        $('#idBulkSchemaCreationModal').modal('show');
        await this.loadGridData();
    }

    hideSchemaModal() {
        $('#idBulkSchemaCreationModal').modal('hide');
    }

    async generateSchemas() {
        try {
            const collections: ICollection[] = this.selectedRows;
            this.loading.grid = true;

            for (const col of collections) {
                try {
                    const dataAnalysis: IAPIResponse<IMongoSchemaRes> = <any>await this.instanceS.getSchemaByInstanceName<IMongoSchemaRes>(
                        col.instanceName, col.databaseName, col.name,
                    ).toPromise();
                    const schemaData: ISchema_P = {
                        instanceName: col.instanceName,
                        collectionName: col.name,
                        databaseName: col.databaseName,
                        propertiesCode: dataAnalysis.data.fieldsString, // "name" is inside this code, backend picks it up from there.
                        user: this.authCS.getUserId(),
                    };
                    const schemaSaveResp = await this.schemaS.post<ISchema>(<any>schemaData).toPromise();
                    if (schemaSaveResp.success) this.ns.showSuccess(`'${col.name}' schema created successfully.`);
                } catch (e) {
                    this.ns.showError(`'${col.name}' schema creation failed.`);
                }
            }

            this.eventCenterS.database.selectedDatabases.next([...this.eventCenterS.database.selectedDatabases.value]);
            this.hideSchemaModal();
            this.loading.grid = false;
        } catch (e) {
            const errors: IResponseError[] = e?.error?.errors || [];
            if (errors.length) this.ns.showError(errors[0].message);
            this.loading.grid = false;
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
