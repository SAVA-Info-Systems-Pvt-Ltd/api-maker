import { EAPIAccessType, ERequestMethod } from '../../../../../assets/schema-types/types';

export interface IPrimeNGTreeBaseItem {
    _id: string;
    /** Mandatory unique key of the node. */
    key: string;
    label: string;
    data: any;
    icon?: string; // 'pi pi-fw pi-inbox',
    children: IPrimeNGTreeBaseItem[];
    parent: any; // automatically added by PrimeNG
    expanded?: boolean; // automatically added by PrimeNG
    partialSelected?: boolean; // automatically added by PrimeNG

    // Other calculated & set properties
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
    hasStackError?: boolean; // Used in utility classes UI

    // keys for redis only
    // text?: string; // it is k property and should throw error in primeng
    // isExpanded?: boolean; // it is k property and should throw error in primeng
    apiDocs?: string;
    isEdited?: boolean;

    isSelected?: boolean;
    apiCount?: number; // number of leaf APIs under a folder node (Custom APIs tree).
    apiNames?: string[]; // names of the leaf APIs under a folder node (Custom APIs tree) : its speed and traffic add theirs up.
    nameId?: string;
    labelHTML?: string;
    guid?: string;
}
