import { EAPIId } from '../../../../enums/shared/EAPIId';
import { ESchemaType } from '../../../../enums/shared/ESchemaType';
import { IApiUser } from '../../models/IApiUser';
import { IApiHook, IApiVersion } from '../../models/IApiVersion';
import { IPostmanCGLanguageListRes } from '../../postman-cg/IPostmanCGLanguageListRes';
import { EAPIAccessType, EAPICategoryRedis, EApiRequestBodyType, ERequestMethod, IFileUploadSettings, ISchemaType, ISeparateSandboxSettings, ISupportedAPIParam } from '../../../../../assets/schema-types/types';
import { IUtilityClasses } from '../../models/IUtilityClasses';
import { ILevelHooks } from './ILevelHooks';

export interface ISupportedAPI {
    guid: string, // database field. It is present in all documents. It is unique for one user.
    id: EAPIId | any,
    name: string;
    url: string;
    path?: string;
    category?: ESchemaType; // gen | schema
    categoryRedis: EAPICategoryRedis;
    requestMethod: ERequestMethod;
    requestBodyTypeSupported: EApiRequestBodyType[];
    apiUser?: IApiUser; // selected api user

    headers: ISupportedAPIParam[];
    autoAddHeaders: boolean;
    params: ISupportedAPIParam[];
    autoAddParams: boolean;
    queryParams: ISupportedAPIParam[];
    autoAddQueryParams: boolean;
    reqBodyFormData: ISupportedAPIParam[];
    autoAddReqBodyFormData: boolean;

    isHavingBody: boolean;
    reqBody?: string; // request body string.

    isHavingCode?: boolean;
    code?: string;
    /** The language the code is written in (TypeScript when it names none), and the runtime which runs it. */
    codeLanguage?: string;
    codeRuntime?: string;
    runOnNativeProcess?: boolean;
    reqBodySchema?: ISchemaType; // for custom APIs
    reqQueryParametersSchema?: ISchemaType; // for custom APIs

    // manually added fields
    _id?: string; // it will be hash code of url & id
    instanceName?: string;
    databaseName?: string;
    collectionName?: string;
    requestBodyType?: EApiRequestBodyType;
    apiCategory?: string
    collectionId?: string; // instanceName:databaseName:collectionName

    apiReqTypeAndPath?: string;
    instanceApiSettings?: string; // id of IInstanceApiSettings

    instanceApiHooksGuid?: string; // guid of IInstanceApiHooks
    /** The hooks of the instance, of the database and of the table of an API of a table, which run for it too. */
    levelHooks?: ILevelHooks;
    systemApiSettings?: string; // id of ISystemApiSettings
    systemApiHooks?: string; // id of ISystemApiHooks

    // custom api fields
    // customApiPath?: string; // seems not required
    customApiId?: string;
    customApiName?: string;
    apiDocs?: string;

    // event fields
    eventId?: string;
    eventName?: string;
    eventListenerName?: string;
    eventListenerId?: string;

    // system api fields
    // systemApiPath?: string; // seems not required
    systemApiId?: string; // id will have that value // used in backend only.

    // schedulers api fields
    schedulersId?: string;
    schedulersLabel?: string; // used by scheduler running code

    // latest fetch from database
    apiAccessType?: EAPIAccessType;
    enableCaching?: boolean;
    acceptOnlyEncryptedData?: boolean;

    // versions related fields.
    codeVersions?: IApiVersion[];
    selectedVersion?: IApiVersion;
    versions?: IApiVersion[];

    selectedVersionPreHook?: IApiVersion;
    selectedVersionPostHook?: IApiVersion;
    selectedVersionHookTesting?: IApiVersion; // selected api's selected version for hook testing.
    selectedVersionHook?: IApiHook; // it is hook selected in API dropdown

    // computed fields
    isCodeTabSet?: boolean;
    isHiddenApi?: boolean; // it is used for system APIs.
    hideEnableCachingCheckbox?: boolean; // it is used for system APIs in which we want to hide checkbox in UI
    saveResponseInLog?: boolean;
    nameForApiListUI?: string; // just to display in api list dropdown
    groupNames?: string[]; // permission groups that have access to this API

    // calculated non db auth properties
    hasAmAuth?: boolean;
    isPublic?: boolean;
    noAccess?: boolean;
    hasAmDBAuth?: boolean;
    hasAwsAuth?: boolean;
    hasAzureAuth?: boolean;
    hasGoogleAuth?: boolean;
    hasCustomAuth?: boolean;

    preHookCount?: number;
    postHookCount?: number;

    separateSandboxSettings?: ISeparateSandboxSettings;
    fileUpload?: IFileUploadSettings;
    hasReqBodySchema?: boolean;
    hasReqQueryParametersSchema?: boolean;
    hasSeparateSandboxSettings?: string;

    // Custom API metadata surfaced by the Custom APIs grid / tree UI.
    customApiTimeoutInSeconds?: number;
    versionCount?: number; // total number of saved code versions.
    activeVersionName?: string; // name (or number) of the currently active version.
    hasFileUpload?: boolean;
    hasApiDocs?: boolean;
    createdAt?: Date;
    updatedAt?: Date;

    // Used to sync local client changes in ui
    utilityClassObj?: IUtilityClasses;

    /**
     * Primary key field name for the selected collection's schema.
     * Must be populated by parent components for non-MongoDB instances.
     * Used by the table viewer to determine whether inline editing is allowed
     * and which column to use as the row identifier for update-by-id calls.
     */
    schemaPrimaryKey?: string;
}

export type ISupportedAPI_P = Partial<ISupportedAPI>;
