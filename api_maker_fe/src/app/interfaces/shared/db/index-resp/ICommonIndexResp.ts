export interface ICommonIndexResp {
    v: number;
    key: any; // { "_id": 1, "name": -1 }
    name: string; // index_name_2
    indexTypeCommon: EIndexTypeCommon;
    indexMethodCommon: EIndexMethodCommon;

    // calculated properties
    _id?: string; // mongodb:addin_db:apl_careers:index_name_2
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    keyDisplay: any;
}

export interface ICommonGetCountResp {
    instanceName: string;
    databaseName: string;
    collectionName: string;
    count: number;
}

export enum EIndexTypeCommon {
    NORMAL = 'NORMAL',
    UNIQUE = 'UNIQUE',
}

/**
 * DB name in comment means available in that db type.
 */
export enum EIndexMethodCommon {
    BTREE = 'BTREE', // PostgreSQL
    HASH = 'HASH', // PostgreSQL
    GIST = 'GIST', // PostgreSQL
    GIN = 'GIN', // PostgreSQL
    SP_GIST = 'SP_GIST', // PostgreSQL
    BRIN = 'BRIN', // PostgreSQL
}
