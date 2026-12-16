import { Component, OnDestroy, OnInit } from '@angular/core';
import { EQueryParam } from 'common/app/enums/EQueryParam';
import { GeneralCS } from 'common/app/services/general-c.s';
import * as _ from 'lodash';
import { ISubscription } from 'rxjs-compat/Subscription';
import { ICollection } from 'src/app/interfaces/shared/db/ICollection';
import { IDatabase } from 'src/app/interfaces/shared/db/IDatabase';
import { IInstance, IInstance_P, IInstance_S } from 'src/app/interfaces/shared/models/IInstance';
import { InstanceS } from 'src/app/services/models/instance.s';
import { EventCenterS } from 'src/app/services/utils/event-center.s';
import { IQueryFormat } from 'src/assets/schema-types/types';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { IDatabaseProps, IInstanceProps, IModelBaseProps } from '../../../../../assets/schema-types/InterfaceProps';
import { IUser } from '../../../../interfaces/shared/models/IUser';

@Component({
    selector: 'app-w-ins-db-col',
    templateUrl: './ins-db-col.c.html',
})
export class InsDbColC implements OnInit, OnDestroy {
    loading = { grid: false };
    subscriptions: ISubscription[] = [];

    model: {
        instances: IInstance[], instancesMap: { [_id: string]: IInstance },
        databases: IDatabase[], databasesMap: { [_id: string]: IDatabase },
        collections: ICollection[], collectionsMap: { [_id: string]: ICollection },
    } = {
            instances: [],
            instancesMap: {},
            databases: [],
            databasesMap: {},
            collections: [],
            collectionsMap: {},
        };

    selection: {
        instance: IInstance, database: IDatabase, collection: ICollection,
    } = {
            instance: undefined,
            database: undefined,
            collection: undefined,
        };

    constructor(
        private instanceS: InstanceS,
        private navigationCS: NavigationCS,
        private authCS: AuthCS<IUser>,
        public eventCenterS: EventCenterS,
        public generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.loadInstances();

        this.subscriptions.push(this.eventCenterS.insDBCol.instance.subscribe((instances: IInstance) => {
            this.selection.database = undefined;
            this.eventCenterS.insDBCol.database.next(undefined);
            this.loadDatabases();
        }));

        this.subscriptions.push(this.eventCenterS.insDBCol.database.subscribe((database: IDatabase) => {
            this.selection.collection = undefined;
            this.eventCenterS.insDBCol.collection.next(undefined);
            this.loadCollections();
        }));
    }

    loadInstances() {
        this.loading.grid = true;
        const query: IQueryFormat = {
            find: <IInstance_P>{
                user: this.authCS.getUserId(),
                active: true,
            },
            select: <IInstance_S>{ name: 1 },
            sort: {
                name: 1,
            },
        };
        this.subscriptions.push(this.instanceS.query<IInstance[]>(query).subscribe((res) => {
            if (res.success) {
                this.model.instances = res.data;
                this.model.instancesMap = _.keyBy(this.model.instances, IModelBaseProps._id);
            }
            const urlInstanceId = this.navigationCS.getQueryParam(EQueryParam.instance);
            if (this.model.instancesMap[urlInstanceId]) {
                this.eventCenterS.insDBCol.instance.next(this.model.instancesMap[urlInstanceId]);
                this.selection.instance = this.model.instancesMap[urlInstanceId];
            }
            this.loading.grid = false;
        }));
    }

    async instanceSelected(selectedInstance: IInstance) {
        this.eventCenterS.insDBCol.instance.next(selectedInstance);
        await this.navigationCS.setQueryParam(EQueryParam.instance, selectedInstance._id);
        await this.generalS.resetUrlParams([EQueryParam.database, EQueryParam.collection]);
    }

    loadDatabases() {
        const instance: IInstance = this.eventCenterS.insDBCol.instance.value;
        if (!instance) {
            this.model.databases = [];
            this.selection.database = undefined;
            this.model.databasesMap = {};
            return;
        }
        this.loading.grid = true;
        this.subscriptions.push(this.instanceS.getDatabases<[IDatabase[]]>([instance]).subscribe((res) => {
            if (res.success && res.data) {
                this.model.databases = res.data && res.data.length ? res.data[0] : [];
                for (const item of this.model.databases) item.sizeUser = this.generalS.bytesToSize(item.storageSize);
                this.model.databasesMap = _.keyBy(this.model.databases, IDatabaseProps.db);

                const urlDatabaseName = this.navigationCS.getQueryParam(EQueryParam.database);
                if (this.model.databasesMap[urlDatabaseName]) {
                    this.eventCenterS.insDBCol.database.next(this.model.databasesMap[urlDatabaseName]);
                    this.selection.database = this.model.databasesMap[urlDatabaseName];
                }
            } else {
                this.model.databases = [];
                this.selection.database = undefined;
                this.model.databasesMap = {};
            }
            this.loading.grid = false;
        }));
    }

    async databaseSelected(selectedDatabase: IDatabase) {
        this.eventCenterS.insDBCol.database.next(selectedDatabase);
        await this.navigationCS.setQueryParam(EQueryParam.database, selectedDatabase.db);
        await this.navigationCS.setQueryParam(EQueryParam.collection, null);
    }

    loadCollections() {
        const instance: IInstance = this.eventCenterS.insDBCol.instance.value;
        const database: IDatabase = this.eventCenterS.insDBCol.database.value;
        if (!instance || !database) {
            this.model.collections = [];
            this.selection.collection = undefined;
            this.model.collectionsMap = {};
            return;
        }
        this.loading.grid = true;
        this.subscriptions.push(this.instanceS.getCollections<any[]>([database]).subscribe((res) => {
            if (res.success && res.data) {
                this.model.collections = res.data;
                this.model.collectionsMap = _.keyBy(this.model.collections, IInstanceProps.name);

                const urlCollectionName = this.navigationCS.getQueryParam(EQueryParam.collection);
                if (this.model.collectionsMap[urlCollectionName]) {
                    this.eventCenterS.insDBCol.collection.next(this.model.collectionsMap[urlCollectionName]);
                    this.selection.collection = this.model.collectionsMap[urlCollectionName];
                }
            } else {
                this.model.collections = [];
                this.selection.collection = undefined;
                this.model.collectionsMap = {};
            }
            this.loading.grid = false;
        }));
    }

    async collectionSelected() {
        this.eventCenterS.insDBCol.collection.next(this.selection.collection);
        await this.navigationCS.setQueryParam(EQueryParam.collection, this.selection.collection.name);
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
