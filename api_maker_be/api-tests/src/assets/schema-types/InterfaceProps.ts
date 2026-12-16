export enum IModelBaseProps {
    _id = '_id',
}

export enum IUserProps {
    name = 'name',
    email = 'email',
    apiPath = 'apiPath',
    userType = 'userType',
    password = 'password',
    gitUrlWithCredentials = 'gitUrlWithCredentials',
    gitCommitUserEmail = 'gitCommitUserEmail',
    gitBranch = 'gitBranch',
}

export enum IApiUserProps {
    guid = 'guid',
    name = 'name',
    username = 'username',
    user = 'user',
    password = 'password',
}

export enum ISandboxDependencyProps {
    name = 'name',
    version = 'version',
}

export enum IAmEventProps {
    guid = 'guid',
    user = 'user',
    name = 'name',
    triggerOnApis = 'triggerOnApis',
    apiCategory = 'apiCategory',

    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    instanceApiName = 'instanceApiName',

    customApiName = 'customApiName',

    systemApiName = 'systemApiName',
}

export enum IEngineHooksProps {
    user = 'user',
    name = 'name',
    hookUrl = 'hookUrl',
    hookAccessToken = 'hookAccessToken',
    hookSecret = 'hookSecret',
    allowDowngrade = 'allowDowngrade',
    active = 'active',
}

export enum IHookAllowedIPProp {
    _id = '_id',
    hookAllowedIP = 'hookAllowedIP',
}

export enum ITriggerOnApiProps {
    apiCategory = 'apiCategory',
    instance = 'instance',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    apiName = 'apiName',
    // systemApiId = 'systemApiId',
    // functionId = 'functionId',
    // value = 'value',
}

export enum IAmEventListenerProps {
    name = 'name',
    apiCodeStr = 'apiCodeStr',
    apiCodeStrJS = 'apiCodeStrJS',
    apiCodeStrMap = 'apiCodeStrMap',
    eventListenerTimeoutInMinutes = 'eventListenerTimeoutInMinutes',
    runOnNativeProcess = 'runOnNativeProcess',
}

export enum IApiVersionProps {
    version = 'version',
    apiCodeStr = 'apiCodeStr',
    apiCodeStrJS = 'apiCodeStrJS',
}

export enum ICustomApiProps {
    guid = 'guid',
    user = 'user',
    name = 'name',
    path = 'path',
    functionCode = 'functionCode',
    functionCodeJS = 'functionCodeJS',
    functionBasicInfo = 'functionBasicInfo',
    functionBasicInfoJS = 'functionBasicInfoJS',
    // label = 'label',
    apiDocs = 'apiDocs',
    apiAccessType = 'apiAccessType',
    enableCaching = 'enableCaching',
    acceptOnlyEncryptedData = 'acceptOnlyEncryptedData',
    requestMethod = 'requestMethod',
    reqBodySchema = 'reqBodySchema',
    reqQueryParametersSchema = 'reqQueryParametersSchema',
    resetCacheOnModificationOf = 'resetCacheOnModificationOf',
    runOnNativeProcess = 'runOnNativeProcess',
    separateSandboxSettings = 'separateSandboxSettings',
    fileUpload = 'fileUpload',
    authProviders = 'authProviders',
    customApiTimeoutInSeconds = 'customApiTimeoutInSeconds',
}

export enum IGroupProps {
    guid = 'guid',
    user = 'user',
    name = 'name',
}

export enum IInstanceApiSettingsProps {
    guid = 'guid',
    name = 'name',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    apiId = 'apiId',
    user = 'user',
    apiAccessType = 'apiAccessType',
    enableCaching = 'enableCaching',
    acceptOnlyEncryptedData = 'acceptOnlyEncryptedData',
    authProviders = 'authProviders',
    instanceApiSettingCode = 'instanceApiSettingCode',
    instanceApiSettingCodeJS = 'instanceApiSettingCodeJS',
}

export enum IInstanceApiHooksProps {
    guid = 'guid',
    name = 'name',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    apiId = 'apiId',
    user = 'user',
}

export enum IInstanceHooksProps {
    guid = 'guid',
    name = 'name',
    instanceName = 'instanceName',
    user = 'user',
}

export enum IDatabaseHooksProps {
    name = 'name',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    user = 'user',
    guid = 'guid',
}

export enum ICollectionHooksProps {
    guid = 'guid',
    name = 'name',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    user = 'user',
}

export enum IInstanceProps {
    _id = '_id',
    guid = 'guid',
    user = 'user',
    name = 'name',
    label = 'label',
    type = 'type',
    username = 'username',
    password = 'password',
    privilege = 'privilege',
    maxPoolConnections = 'maxPoolConnections',
    active = 'active',
    connectionString = 'connectionString',
    connectionStringSandbox = 'connectionStringSandbox',
}

export enum ISchemaProps {
    guid = 'guid',
    name = 'name',
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    propertiesCode = 'propertiesCode',
    user = 'user',
}

export enum ISchedulerProps {
    guid = 'guid',
    user = 'user',
    name = 'name',
    collectionName = 'collectionName',
    // label = 'label',
    schedulerCode = 'schedulerCode',
    schedulerTimeoutInMinutes = 'schedulerTimeoutInMinutes',
    active = 'active',
    isActive = 'isActive',
    runOnNativeProcess = 'runOnNativeProcess',
    runOn = 'runOn',
}

export enum IIntervalArrProps {
    timeInterval = 'timeInterval',
    timeZone = 'timeZone',
    active = 'active',
}

export enum ISecretProps {
    user = 'user',
    name = 'name',
    keysCode = 'keysCode',
    isDefault = 'isDefault',
}

export enum ISystemApiSettingsProps {
    guid = 'guid',
    user = 'user',
    sysApiSettingCode = 'sysApiSettingCode',
    apiId = 'apiId',
    enableCaching = 'enableCaching',
    acceptOnlyEncryptedData = 'acceptOnlyEncryptedData',
    apiAccessType = 'apiAccessType',
    authProviders = 'authProviders',
}

export enum ISystemApiHooksProps {
    guid = 'guid',
    user = 'user',
    apiId = 'apiId',
}

export enum IGroupPermissionProps {
    instanceName = 'instanceName',
    databaseName = 'databaseName',
    collectionName = 'collectionName',
    apiName = 'apiName',
}

export enum IDatabaseProps {
    db = 'db'
}

export enum ISupportedAPIParamProps {
    name = 'name',
    id = 'id',
    _id = '_id',
    nameId = 'nameId',
    readonlyKey = 'readonlyKey',
    readonlyValue = 'readonlyValue',
}

export enum IPrePostHookProps {
    _id = '_id',
    name = 'name',
    hookCode = 'hookCode',
    hookCodeJS = 'hookCodeJS',
    hookCodeMap = 'hookCodeMap',
    isActive = 'isActive',
    runOnNativeProcess = 'runOnNativeProcess',
    groupNames = 'groupNames',
}

export enum IArrayOperationBodyProps {
    find = 'find',
    operations = 'operations',
}

export enum IArrayOperationProps {
    operation = 'operation',
    path = 'path',
    dataToPush = 'dataToPush',
    dataToPull = 'dataToPull',
    queryToRemove = 'queryToRemove',
    direction = 'direction',
    position = 'position',
    slice = 'slice',
    sort = 'sort',
    dataToSet = 'dataToSet',
    arrayFilters = 'arrayFilters',
    upsert = 'upsert',
}

export enum IApiTestingStateProps {
    guid = 'guid',
    name = 'name',
    user = 'user',
    kind = 'kind',
    scope = 'scope',
    apiCategory = 'apiCategory',
    targetKey = 'targetKey',
    apiGuid = 'apiGuid',
    apiName = 'apiName',
    isFavorite = 'isFavorite',
    response = 'response',
    code = 'code'
}

export enum IAuthProviderProps {
    guid = 'guid',
    user = 'user',
    name = 'name',
    dbTokenGeneratorCode = 'dbTokenGeneratorCode',
    dbTokenGeneratorJS = 'dbTokenGeneratorJS',
    dbTokenGeneratorMap = 'dbTokenGeneratorMap',
    fieldsGeneratorFunCode = 'fieldsGeneratorFunCode',
    fieldsGeneratorFunJS = 'fieldsGeneratorFunJS',
    fieldsGeneratorFunMap = 'fieldsGeneratorFunMap',
    runOnNativeProcess = 'runOnNativeProcess',
    generatorType = 'generatorType',
    customTokenGeneratorFunCode = 'customTokenGeneratorFunCode',
    customTokenGeneratorFunJS = 'customTokenGeneratorFunJS',
    customTokenGeneratorFunMap = 'customTokenGeneratorFunMap',
    customTokenValidatorFunCode = 'customTokenValidatorFunCode',
    customTokenValidatorFunJS = 'customTokenValidatorFunJS',
    customTokenValidatorFunMap = 'customTokenValidatorFunMap',
    apiAccessType = 'apiAccessType',
    instance = 'instance',
    database = 'database',
    collection = 'collection',
    table = 'table',
    usernameColumn = 'usernameColumn',
    passwordColumn = 'passwordColumn',
    passwordChangedAtColumn = 'passwordChangedAtColumn',
    groupsColumn = 'groupsColumn',
    countOfUsersForTesting = 'countOfUsersForTesting',
    condition = 'condition',
    sortUsersForTesting = 'sortUsersForTesting',
    select = 'select',
    expiresInSeconds = 'expiresInSeconds',

    // AWS
    cognitoUserPoolId = 'cognitoUserPoolId',
    region = 'region',
    tokenUse = 'tokenUse',
    tokenExpiration = 'tokenExpiration',

    // Azure AD
    appId = 'appId',
    tenant = 'tenant',
    audience = 'audience',
    issuer = 'issuer',
    maxRetries = 'maxRetries',

    // Google
    clientId = 'clientId',

    // Groups properties (shared across AWS / Azure / Google)
    sourceFieldOfUniqueId = 'sourceFieldOfUniqueId',
    groupsDataSource = 'groupsDataSource',

    testObj = 'testObj',
}

export enum IUtilityClassesProps {
    guid = 'guid',
    name = 'name',
    user = 'user',
    utilityClassCode = 'utilityClassCode',
    folderPath = 'folderPath'
}

export enum ILogProfileProps {
    guid = 'guid',
    user = 'user',
    name = 'name'
}

export enum IIndexCreateLogsProps {
    user = 'user',
    name = 'name',
    instanceName = 'instanceName',
    databaseNameEnv = 'databaseNameEnv',
    collectionName = 'collectionName',
    indexOperation = 'indexOperation',
    indexOperationDate = 'indexOperationDate',
}

export enum IDBMigrationProps {
    guid = 'guid',
    name = 'name',
    user = 'user',
    order = 'order',
    label = 'label',
    dbMigrationScriptCode = 'dbMigrationScriptCode',
}

export enum IProcessInitializerProps {
    guid = 'guid',
    name = 'name',
    user = 'user',
    order = 'order',
    label = 'label',
    processInitializerCode = 'processInitializerCode',
}

export enum IAdminDashboardsProps {
    user = 'user'
}

export enum IAuthTokenAMProps {
    u = 'u',
    p = 'p',
}

export enum IRefreshTokenAMProps {
    refresh_token = 'refresh_token',
}

export enum IAuthTokenAMDBProps {
    name = 'name',
    instance = 'instance',
    database = 'database',
    collection = 'collection',
    table = 'table',
    usernameColumn = 'usernameColumn',
    passwordColumn = 'passwordColumn',
    passwordChangedAtColumn = 'passwordChangedAtColumn',
    countOfUsersForTesting = 'countOfUsersForTesting',
    condition = 'condition',
    sortUsersForTesting = 'sortUsersForTesting',
    select = 'select',
}

export enum IGeneralProps {
    COLUMN_NAME = 'COLUMN_NAME',
    SCHEMA_NAME = 'SCHEMA_NAME',
    CONSTRAINT_NAME = 'CONSTRAINT_NAME',
    TABLE_NAME = 'TABLE_NAME',
    hostName = 'hostName',
    id = 'id',
    _id = '_id',
    text = 'text',
    name = 'name',
}

export enum IOrderByProps {
    asc = 'asc',
    desc = 'desc'
}

export enum IGitStatusProps {
    filePath = 'filePath',
    gitStatus = 'gitStatus',
    filePathOriginal = 'filePathOriginal',
}

export enum IEmitEventProps {
    name = 'name',
}

export enum IWebSocketEventsProps {
    id = 'id', // used in group saving. // user friendly id
    name = 'name',
    guid = 'guid',
    apiCategory = 'apiCategory',
    user = 'user',
    canUserConnectViaWSCode = 'canUserConnectViaWSCode',
    authProviders = 'authProviders',
}

export enum IAmTestCasesProps {
    guid = 'guid',
    name = 'name',
    testCaseType = 'testCaseType',
    user = 'user'
}

export enum IGroupsDataSourceProps {
    instance = 'instance',
    database = 'database',
    collection = 'collection',
    table = 'table',
    targetFieldForUniqueId = 'targetFieldForUniqueId',
    groupsColumn = 'groupsColumn',
    select = 'select',
}

export enum IAuthInfoObjectsProps {
    authAMDBGroups = 'authAMDBGroups',
    authGoogleGroups = 'authGoogleGroups',
    authAWSGroups = 'authAWSGroups',
    authAzureGroups = 'authAzureGroups',
    authCustomGroups = 'authCustomGroups',

}

export enum ISupportedAPIProps {
    collectionId = 'collectionId',
    name = 'name',
}

export enum IKTreeBaseItemProps {
    name = 'name',
    nameId = 'nameId',
}

export enum ILocalClientSyncTokensProps {
    syncToken = 'syncToken',
}

export enum ISecurityReportProps {
    guid = 'guid',
    name = 'name',
    user = 'user',
    formatVersion = 'formatVersion',
    findings = 'findings',
    skipped = 'skipped',
    actionLog = 'actionLog',
    history = 'history',
}
