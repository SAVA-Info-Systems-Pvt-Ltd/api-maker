import { ICollection } from '../../shared/db/ICollection';
import { IDatabase } from '../../shared/db/IDatabase';
import { IItemInterface } from '../../shared/IItemInterface';
import { IInstance } from '../../shared/models/IInstance';
import { ISupportedAPI } from '../../shared/pages/api-list/ISupportedAPI';

export interface IEventTrigger {
    _id: string;
    id?: number;
    apiCategory?: IItemInterface | any;
    allInstances?: IInstance[];
    allDatabases?: IDatabase[];
    allCollections?: ICollection[];
    apiList?: ISupportedAPI[];
    instance?: IInstance | any;
    database?: IDatabase;
    collection?: ICollection;
    api?: ISupportedAPI;

    name?: string;
    functionId?: string;
    systemApiId?: string;
    instanceName?: string;
    apiName?: string;
    collectionName?: string;
    databaseName?: string;

    // calculated properties
    nameUI?: string; // name to display in UI
}
