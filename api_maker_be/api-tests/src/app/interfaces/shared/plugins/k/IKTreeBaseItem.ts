import { EAPIAccessType, ERequestMethod, IIsAutoGenerateByAM, IIsAutoIncrementByAM, IPropertyValidation } from '../../../../../assets/schema-types/types';

export interface IKTreeBaseItem {
    _id: string; // hash of instance + database + collection + path
    name: string;
    items?: IKTreeBaseItem[];

    // These are schema fields.
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;

    bundleName?: string;
    apiVersion?: string;
    apiName?: string;
    apiId?: string;

    path?: string;
    allowRead?: boolean;
    allowWrite?: boolean;
    saveResponseInLog?: boolean;

    level0?: boolean; // bundle
    level1?: boolean; // apiVersion
    level2?: boolean; // api
    level3?: boolean;
    apiAccessType?: EAPIAccessType; // API is public or not, it will be filled by backend.
    requestMethod?: ERequestMethod;

    // keys for redis only
    text?: string;
    isExpanded?: boolean;
    apiDocs?: string;
    isEdited?: boolean;

    isSelected?: boolean;
    value?: any;
    nameId?: string;

    // Newly added fields only for MakeFlatArrayFromKendoTreeBaseItemArray
    __type?: string;
    instance?: string; // These are schema property related fields pointing to other collection.
    database?: string;
    collection?: string;
    table?: string;
    column?: string;
    isPrimaryKey?: boolean;
    isAutoIncrementByDB?: boolean;
    isVirtualField?: boolean;
    validations?: IPropertyValidation;
    isAutoIncrementByAM?: boolean | IIsAutoIncrementByAM;
    isAutoGenerateByAM?: IIsAutoGenerateByAM;

    // calculated non db auth properties
    hasAmAuth?: boolean;
    isPublic?: boolean;
    noAccess?: boolean;
    hasAmDBAuth?: boolean;
    hasAwsAuth?: boolean;
    hasAzureAuth?: boolean;
    hasGoogleAuth?: boolean;
    hasCustomAuth?: boolean;

    data?: any;
    guid?: string;
}
