export interface ICollection {
    name: string;

    // mongodb specific fields
    // type: string;
    options?: Options;
    // info: Info;
    // idIndex: IdIndex;

    // manually added fields
    _id?: string; // hash of instanceId + databaseName + name
    // instanceId?: string;
    instanceName?: string;
    databaseName?: string;

    schemaIsGenerated?: boolean;
    isChangeHappenedInTable?: boolean;
    collectionSettingIsCreated?: boolean;
    removeStreamApisInResponse?: boolean;
    isCollectionDeleted?: boolean;

    preHookCount?: number;
    postHookCount?: number;

    // fields getting in second api call
    indexCount?: number;
    indexCountTooltip?: string;
    tableCount?: number;
}

interface IdIndex {
    v: number;
    key: Key;
    name: string;
    ns: string;
}

interface Key {
    _id: number;
}

interface Info {
    readOnly: boolean;
    uuid: string;
}

interface Options {
    validator: Validator;
    validationLevel: string;
    validationAction: string;
}

interface Validator {
    '$jsonSchema': JsonSchema;
}

interface JsonSchema {
    properties: {
        [name: string]: IJsonSchemaProperties
    };
    required: string[];
}

interface IJsonSchemaProperties {
    bsonType: string;
    title: string;
    description: string;
    enum: string[];
}
