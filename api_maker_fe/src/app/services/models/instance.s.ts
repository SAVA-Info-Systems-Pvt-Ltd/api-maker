import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import * as _ from 'lodash';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { EApiPaths, IAPIResponse } from '../../../assets/schema-types/types';
import { IDefaultContentQuery_P } from '../../interfaces/shared/IDefaultContent';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { EModelApiPaths } from '../../enums/shared/EAPIId';
import { ICollection } from '../../interfaces/shared/db/ICollection';
import { IDatabase } from '../../interfaces/shared/db/IDatabase';
import { IDatabaseCompactReport, IInstanceCompactReport } from '../../interfaces/shared/db/IDatabaseCompact';
import { ICollectionHooks, ICollectionHooks_P, ICollectionHooks_S } from '../../interfaces/shared/models/ICollectionHooks';
import { IDatabaseHooks, IDatabaseHooks_P, IDatabaseHooks_S } from '../../interfaces/shared/models/IDatabaseHooks';
import { IInstance } from '../../interfaces/shared/models/IInstance';
import { IInstanceApiHooks, IInstanceApiHooks_P, IInstanceApiHooks_S } from '../../interfaces/shared/models/IInstanceApiHooks';
import { IInstanceHooks, IInstanceHooks_P, IInstanceHooks_S } from '../../interfaces/shared/models/IInstanceHooks';
import { IApiHook } from '../../interfaces/shared/models/IApiVersion';
import { IUser } from '../../interfaces/shared/models/IUser';
import { ISupportedAPI } from '../../interfaces/shared/pages/api-list/ISupportedAPI';
import { BaseServiceS } from './base-service.s';
import { CollectionHooksS } from './collection-hooks-s';
import { DatabaseHooksS } from './database-hooks-s';
import { InstanceApiHooksS } from './instance-api-hooks-s';
import { InstanceHooksS } from './instance-hooks-s';
import { IRecordRequest } from './migration-recorder.s';
import {
    IAltered,
    IDatabaseDescription,
    IDesignerMeta,
    IDropAnswer,
    IGenerated,
    IRecordedInto,
    IScriptProblem,
    IScriptReport,
    IScriptStatementView,
    ISchemaSyncAnswer,
    ISyncStatus,
    ITableDescription,
} from '../../modules/api-info/db-cell/table-designer/table-designer-model';

declare let show_loading: Function;
declare let hide_loading: Function;

@Injectable({ providedIn: 'root' })
export class InstanceS extends BaseServiceS {
    constructor(public http: HttpClient,
                public instanceHooksS: InstanceHooksS,
                public databaseHooksS: DatabaseHooksS,
                public collectionHooksS: CollectionHooksS,
                public instanceApiHooksS: InstanceApiHooksS,
                public authCS: AuthCS<IUser>) {
        super(http, EModelApiPaths.INSTANCE);
    }

    /**
     * instances = It can be array of instance ids or array of instance objects.
     */
    getDatabases<T>(instances: string[] | IInstance[]) {
        const apiPath = this.authCS.getUserPath();

        const instanceIds: string[] = [];
        for (const instance of instances) {
            if (typeof instance === 'string') instanceIds.push(instance);
            else if (typeof instance === 'object') instanceIds.push(instance._id);
        }
        const requestObj = {
            instanceIds,
        };

        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-databases`, requestObj);
    }

    // Collection services.
    getCollections<T>(databases: IDatabase[]) {
        const apiPath = this.authCS.getUserPath();

        const postData = [];
        for (const db of databases) {
            postData.push({
                instanceName: db.instanceName,
                database: db.db,
            });
        }

        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-collections`, postData);
    }

    getIndexes<T>(body: any[]) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-indexes`, body).toPromise();
    }

    getTableCount<T>(body: any[]) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-table-count`, body).toPromise();
    }

    createIndexes<T>(body: any[]) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/create-indexes`, body).toPromise();
    }

    dropIndexes<T>(body: any[]) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/drop-indexes`, body).toPromise();
    }

    getIndexFields<T>(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-index-fields`, body).toPromise();
    }

    createDatabase<T>(instance: IInstance, body: T) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${instance.name}/databases`, body);
    }

    dropDatabase<T>(instance: IInstance, database: string) {
        const apiPath = this.authCS.getUserPath();
        const body: any = {
            instanceName: instance.name,
            databaseName: database,
        };
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/remove-database`, body);
    }

    /** Per collection storage numbers of a database, without changing anything on the server. */
    getDatabaseCompactStats(instanceName: string, database: string) {
        const apiPath = this.authCS.getUserPath();
        const body = {
            instanceName,
            database,
        };
        return this.http.post<IAPIResponse<IDatabaseCompactReport>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-database-compact-stats`, body).toPromise();
    }

    /** Runs compact on every collection of a database and returns the before/after storage report. */
    compactDatabase(instanceName: string, database: string) {
        const apiPath = this.authCS.getUserPath();
        const body = {
            instanceName,
            database,
        };
        return this.http.post<IAPIResponse<IDatabaseCompactReport>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/compact-database`, body).toPromise();
    }

    /** Per collection storage numbers of every database of a MongoDB instance, without changing anything on the server. */
    getInstanceCompactStats(instanceName: string) {
        const apiPath = this.authCS.getUserPath();
        const body = {
            instanceName,
        };
        return this.http.post<IAPIResponse<IInstanceCompactReport>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-instance-compact-stats`, body).toPromise();
    }

    /** Runs compact on every collection of every database of a MongoDB instance and returns the before/after storage report. */
    compactInstance(instanceName: string) {
        const apiPath = this.authCS.getUserPath();
        const body = {
            instanceName,
        };
        return this.http.post<IAPIResponse<IInstanceCompactReport>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/compact-instance`, body).toPromise();
    }

    testInstance<T>(instance: IInstance) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/test-instance`, instance);
    }

    createCollection<T>(instance: IInstance, database: string, body: T) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${instance.name}/${database}/collections`, body);
    }

    dropCollection<T>(instance: IInstance, database: string, collection: string) {
        const apiPath = this.authCS.getUserPath();
        return this.http.delete<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${instance.name}/${database}/collections/${collection}`);
    }

    renameCollection<T>(instance: IInstance, database: string, body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${instance.name}/${database}/collections`, body);
    }

    // Table designer : what a kind of database offers, the script of a design, a script split and run.

    private designerPath(instanceName: string, page: string) {
        const apiPath = this.authCS.getUserPath();
        return environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/table-designer/${encodeURIComponent(instanceName)}/${page}`;
    }

    /** The types, the features and the suggestions of the kind of database of an instance. */
    getTableDesignerMeta(instanceName: string) {
        return this.http.get<IAPIResponse<IDesignerMeta>>(this.designerPath(instanceName, 'meta')).toPromise();
    }

    /** The script of a design of a table, or what is wrong with it. Nothing runs. */
    generateTableScript(instanceName: string, design: any) {
        return this.http.post<IAPIResponse<IGenerated>>(this.designerPath(instanceName, 'generate'), { design }).toPromise();
    }

    /** The script of a design of a database (its password as stars), or what is wrong with it. Nothing runs. */
    generateDatabaseScript(instanceName: string, design: any) {
        return this.http.post<IAPIResponse<IGenerated>>(this.designerPath(instanceName, 'database-script'), { design }).toPromise();
    }

    /** The statements of a script, as they would run. Nothing runs. */
    splitScript(instanceName: string, script: string) {
        return this.http.post<IAPIResponse<{ statements: IScriptStatementView[]; problem: IScriptProblem | null }>>(this.designerPath(instanceName, 'split'), { script }).toPromise();
    }

    /** Runs a script on a database of an instance : what became of each statement. */
    runScript(instanceName: string, body: { database: string; script: string; stopOnError: boolean; atomic: boolean; record?: IRecordRequest }) {
        return this.http.post<IAPIResponse<IScriptReport>>(this.designerPath(instanceName, 'run-script'), body).toPromise();
    }

    /** A table there is, as the designer edits it : every field filled, and what of it the designer does not show. */
    describeTable(instanceName: string, body: { database: string; table: string }) {
        return this.http.post<IAPIResponse<ITableDescription>>(this.designerPath(instanceName, 'describe'), body).toPromise();
    }

    /** The statements which change a table from the design it was read with into a new one, and what each changes. Nothing runs. */
    alterTable(instanceName: string, body: { database: string; original: any; design: any }) {
        return this.http.post<IAPIResponse<IAltered>>(this.designerPath(instanceName, 'alter'), body).toPromise();
    }

    /** The statement which removes a table, run when `run` says so. */
    removeTable(instanceName: string, body: { database: string; table: string; cascade?: boolean; ifExists?: boolean; run?: boolean; record?: IRecordRequest }) {
        return this.http.post<IAPIResponse<IDropAnswer>>(this.designerPath(instanceName, 'drop-table'), body).toPromise();
    }

    /** A database there is, with the options it was made with and its tables. */
    describeDatabase(instanceName: string, body: { database: string }) {
        return this.http.post<IAPIResponse<IDatabaseDescription>>(this.designerPath(instanceName, 'describe-database'), body).toPromise();
    }

    /** The statements which change a database into a new design, run when `run` says so ; its schemas follow a rename unless `schemas` is `keep`. */
    alterDatabase(instanceName: string, body: { database: string; original: any; design: any; run?: boolean; schemas?: 'move' | 'keep'; record?: IRecordRequest }) {
        return this.http.post<IAPIResponse<IAltered & IRecordedInto & { report?: IScriptReport; schemasMoved?: number }>>(this.designerPath(instanceName, 'alter-database'), body).toPromise();
    }

    /** The statements which remove a database and the schemas of its tables, run when `run` says so. */
    removeDatabase(instanceName: string, body: { database: string; force?: boolean; run?: boolean; record?: IRecordRequest }) {
        return this.http.post<IAPIResponse<IDropAnswer>>(this.designerPath(instanceName, 'drop-database'), body).toPromise();
    }

    /** For each schema of the tables of a database : whether its table says what it says. */
    syncStatus(instanceName: string, body: { database: string; tables?: string[] }) {
        return this.http.post<IAPIResponse<ISyncStatus[]>>(this.designerPath(instanceName, 'sync-status'), body).toPromise();
    }

    /** The code of the schema of a table changed to say what the table says. Nothing is saved. */
    syncSchema(instanceName: string, body: { database: string; table: string; renames?: { from: string; to: string }[]; renamedFrom?: string; only?: string[] }) {
        return this.http.post<IAPIResponse<ISchemaSyncAnswer>>(this.designerPath(instanceName, 'sync-schema'), body).toPromise();
    }

    async instanceAPIList<T>(collections: ICollection[], headers?: any) {
        const apiPath = this.authCS.getUserPath();
        const resp: IAPIResponse<ISupportedAPI[]> = <any>await this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/instance-api-list`, collections, { headers }).toPromise();
        for (const api of resp.data) {
            api.nameForApiListUI = api.name.replace(' - schema', '').replace(' - gen', '');
        }
        return resp;
    }

    systemAPIList<T>(headers?: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/system-api-list`, {}, { headers });
    }

    getSchemas<T>(collections: ICollection[]) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/schemas`, collections);
    }

    getSchema<T>(instance: IInstance, database: string, collection: string) {
        const apiPath = this.authCS.getUserPath();
        const idcEncoded = this.getIDCURLEncodedWithSplitter(instance.name, database, collection);
        const url = `${this.modelPath}/${apiPath}/${idcEncoded}/get-schema`;
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + url);
    }

    getSchemaByInstanceName<T>(instanceName: string, databaseName: string, collectionName: string) {
        const apiPath = this.authCS.getUserPath();
        const idcEncoded = this.getIDCURLEncodedWithSplitter(instanceName, databaseName, collectionName);
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/${idcEncoded}/get-schema`);
    }

    getIDCURLEncodedWithSplitter<T>(instanceName: string, database: string, collection: string) {
        const instanceNameEncoded = encodeURIComponent(instanceName);
        const dbNameEncoded = encodeURIComponent(database);
        const collectionEncoded = encodeURIComponent(collection);
        return `${instanceNameEncoded}/${dbNameEncoded}/${collectionEncoded}`;
    }

    resetCache<T>() {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/cache/reset`);
    }

    getInstalledPackagesAndSchemas() {
        const adminId = this.authCS.getUserId();
        const body = { adminId };
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/settings/get-installed-packages-and-schemas`, body);
    }

    getRedisKeysTree() {
        return this.http.get<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-redis-keys-tree`);
    }

    saveRedisKeys(body) {
        if (!body.keyName || !body.keyName.toString().trim()) return;
        return this.http.post<IAPIResponse<any>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/save-redis-keys`, body).toPromise();
    }

    updateRedisKeys<T>(body: T) {
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/update-redis-keys`, body).toPromise();
    }

    getRedisValue<T>(selectedKey: string) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-redis-value`, { data: selectedKey });
    }

    redisKeyPermanentDelete<T>(checkedKeys: string[]) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/redis-keys-delete`, { data: checkedKeys });
    }

    getExternalSetupStatus() {
        return this.http.get<IAPIResponse<{ isRedisSetupDone: boolean, isLogsSetupDone: boolean }>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-external-setup-status`);
    }

    generatePayloadForAPI(body: any) {
        return this.http.post<IAPIResponse<{ isRedisSetupDone: boolean, isLogsSetupDone: boolean }>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/generate-payload-for-api`, body);
    }

    dashboardData<T>() {
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/summary-dashboard`);
    }

    getFullSystemInfo<T>() {
        const apiPath = this.authCS.getUserPath() || 'root';
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-full-system-information`);
    }

    /**
     * Returns only the newest `maxLines` lines of that server's log file. The whole file is never sent
     * over this API : it can be gigabytes and would time the request out. Use the download URL for it.
     */
    getAllNativeProcessLogs<T>(serverId: string, maxLines?: number) {
        const apiPath = this.authCS.getUserPath() || 'root';
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-all-native-process-logs`, {
            serverId,
            maxLines,
        });
    }

    /**
     * Downloads the whole log file of one server. A normal API : the Authorization header the
     * interceptor adds authorizes it, so the request goes through HttpClient like any other one and
     * the file comes back as a blob.
     */
    downloadNativeProcessLogs(serverId: string) {
        const apiPath = this.authCS.getUserPath() || 'root';
        return this.http.get(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/download-native-process-logs`, {
            params: { serverId },
            responseType: 'blob',
            observe: 'response',
        });
    }

    getAllConnectedServers<T>() {
        const apiPath = this.authCS.getUserPath() || 'root';
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-all-connected-servers`, {});
    }

    clearServerLogs<T>(serverId: string) {
        const apiPath = this.authCS.getUserPath() || 'root';
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/clear-server-logs`, { serverId });
    }

    getConnectionStringSecret<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-connection-string-secret`);
    }

    /**
     * nameParams are needed only for categories which are stored with a "name" in git.
     * When given, response is { code, name } instead of the code string.
     */
    getDefaultContent<T>(hostAndPort: string, apiCategory: EAPICategory, nameParams?: IDefaultContentQuery_P) {
        const params: any = { apiCategory };
        for (const key of Object.keys(nameParams || {})) if (nameParams[key]) params[key] = nameParams[key];
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/get-default-content`, { params });
    }

    getAllAutoIncrement<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-all-auto-increment`, {});
    }

    updateAutoIncrementKey<T>(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.put<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/update-auto-increment-key`, body);
    }

    deleteAutoIncrement<T>(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/delete-auto-increment-key`, body);
    }

    executeDataMigrationScript<T>(body: T) {
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/execute-data-migration-script`, body).toPromise();
    }

    getConsoleLogs<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.get<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-console-logs`).toPromise();
    }

    clearConsoleLogs<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.delete<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/clear-console-logs`).toPromise();
    }

    getDiagramSchemas<T>(schemaIdArr?: string[] | null) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(
            environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-diagram-image`,
            { schemaIdArr },
        ).toPromise();
    }

    async restartAPICallAndUILoadingAndReloadPage() {
        const res = await this.restartAllBackendProcesses();
        const end = 15;
        for (let i = 0; i < end; i++) {
            show_loading(`Please wait for ${end - i} seconds...`);
            await this.sleep(1000);
        }
        window.location.reload();
    }

    public async sleep(ms: number) {
        await new Promise((resolve) => setTimeout(resolve, ms));
    }

    restartAllBackendProcesses<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/restart-all-backend-processes`, {}).toPromise();
    }

    restartAllSandbox<T>() {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/restart-all-sandbox`, {}).toPromise();
    }

    getGeneratedInterfaceCode<T>(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-generated-interface-code`, body).toPromise();
    }

    getAllSchemasTree<T>(body: any) {
        const apiPath = this.authCS.getUserPath();
        return this.http.post<IAPIResponse<T>>(environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/get-all-schemas-tree`, body).toPromise();
    }

    /**
     * @param deployId Correlates the live progress events the backend pushes while this deployment
     * runs. It goes on the query string rather than in the body because the .tgz upload posts
     * multipart form data straight from p-fileUpload, which has no body of ours to put it in.
     */
    deployAPIMakerURLString(deployId?: string) {
        const apiPath = this.authCS.getUserPath();
        const url = environment.BE_HOST_PORT_SITES + `${this.modelPath}/${apiPath}/deploy-api-maker`;
        return deployId ? `${url}?deployId=${encodeURIComponent(deployId)}` : url;
    }

    /**
     * `tarPath` : a package of the Node.js edition. `version` : a version of API Maker v4, each server installs the package of its own machine.
     * `uploadedPieces`, `uploadedBytes` : the bundle the page sent in pieces under `bundleId` ([`deployAPIMakerPiece`]);
     * with `askKept`, nothing is deployed : which pieces of it the servers have already.
     */
    deployAPIMakerAPICall<T>(body: { tarPath?: string; version?: string; deployId?: string; bundleId?: string; askKept?: boolean; uploadedPieces?: number; uploadedBytes?: number }) {
        return this.http.post<IAPIResponse<T>>(this.deployAPIMakerURLString(body.deployId), body).toPromise();
    }

    /**
     * One piece of a bundle the Deploy page sends in pieces : a form with `deployId`, `bundleId`, `piece` (from 0), `pieces` and
     * the piece as its file `files`. The servers keep it for an hour, until `deployAPIMakerAPICall` names the pieces.
     */
    deployAPIMakerPiece<T>(form: FormData, deployId: string) {
        return this.http.post<IAPIResponse<T>>(this.deployAPIMakerURLString(deployId), form).toPromise();
    }

    async setHooksCountInInstanceArr(instances: IInstance[], groupFilter?: string) {
        const instanceHooks = (await this.instanceHooksS.query<IInstanceHooks[]>({
            find: <IInstanceHooks_P>{
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <IInstanceHooks_S>{
                instanceName: 1,
                ...<any>{
                    'preHooks.name': 1,
                    'preHooks.groupNames': 1,
                    'postHooks.name': 1,
                    'postHooks.groupNames': 1,
                },
            },
        }).toPromise()).data;
        const hooksMap = _.keyBy(instanceHooks, <keyof IInstanceHooks>'instanceName');
        for (const item of instances) {
            const instanceHook = hooksMap[item.name];
            if (instanceHook) {
                item.preHookCount = this.countHooksForGroup(instanceHook.preHooks, groupFilter);
                item.postHookCount = this.countHooksForGroup(instanceHook.postHooks, groupFilter);
            }
        }
    }

    async setHooksCountInDatabaseArr(instanceName: string, databaseArr: IDatabase[], groupFilter?: string) {
        const databaseHooks = (await this.databaseHooksS.query<IDatabaseHooks[]>({
            find: <IDatabaseHooks_P>{
                instanceName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <IDatabaseHooks_S>{
                instanceName: 1,
                databaseName: 1,
                ...<any>{
                    'preHooks.name': 1,
                    'preHooks.groupNames': 1,
                    'postHooks.name': 1,
                    'postHooks.groupNames': 1,
                },
            },
        }).toPromise()).data;
        const hooksMap = _.keyBy(databaseHooks, <keyof IDatabaseHooks>'databaseName');
        for (const item of databaseArr) {
            const dbHook = hooksMap[item.db];
            if (dbHook) {
                item.preHookCount = this.countHooksForGroup(dbHook.preHooks, groupFilter);
                item.postHookCount = this.countHooksForGroup(dbHook.postHooks, groupFilter);
            }
        }
    }

    async setHooksCountInCollectionArr(instanceName: string, databaseName: string, collectionArr: ICollection[], groupFilter?: string) {
        const databaseHooks = (await this.collectionHooksS.query<ICollectionHooks[]>({
            find: <ICollectionHooks_P>{
                instanceName,
                databaseName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <ICollectionHooks_S>{
                instanceName: 1,
                databaseName: 1,
                collectionName: 1,
                ...<any>{
                    'preHooks.name': 1,
                    'preHooks.groupNames': 1,
                    'postHooks.name': 1,
                    'postHooks.groupNames': 1,
                },
            },
        }).toPromise()).data;
        const hooksMap = _.keyBy(databaseHooks, <keyof ICollectionHooks>'collectionName');
        for (const item of collectionArr) {
            const collectionHook = hooksMap[item.name];
            if (collectionHook) {
                item.preHookCount = this.countHooksForGroup(collectionHook.preHooks, groupFilter);
                item.postHookCount = this.countHooksForGroup(collectionHook.postHooks, groupFilter);
            }
        }
    }

    async setHooksCountInCollectionApisArr(instanceName: string, databaseName: string, collectionName: string, apisArr: ISupportedAPI[], groupFilter?: string) {
        const instanceApiHooks = (await this.instanceApiHooksS.query<IInstanceApiHooks[]>({
            find: <IInstanceApiHooks_P>{
                instanceName,
                databaseName,
                collectionName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
            select: <IInstanceApiHooks_S>{
                instanceName: 1,
                databaseName: 1,
                collectionName: 1,
                apiId: 1,
                ...<any>{
                    'preHooks.name': 1,
                    'preHooks.groupNames': 1,
                    'postHooks.name': 1,
                    'postHooks.groupNames': 1,
                },
            },
        }).toPromise()).data;
        const hooksMap = _.keyBy(instanceApiHooks, <keyof IInstanceApiHooks>'apiId');
        for (const item of apisArr) {
            const instanceApiHook = hooksMap[item.id];
            if (instanceApiHook) {
                item.preHookCount = this.countHooksForGroup(instanceApiHook.preHooks, groupFilter);
                item.postHookCount = this.countHooksForGroup(instanceApiHook.postHooks, groupFilter);
            }
        }
    }

    private countHooksForGroup(hooks: any[], groupFilter?: string): number {
        if (!hooks?.length) return 0;
        if (!groupFilter) return hooks.length;
        return hooks.filter(h => h.groupNames?.includes(groupFilter)).length;
    }

    private async getInstanceHooksDoc(instanceName: string): Promise<IInstanceHooks | null> {
        const result = await this.instanceHooksS.query<IInstanceHooks[]>({
            find: <IInstanceHooks_P>{
                instanceName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
        }).toPromise();
        return result.data?.[0] || null;
    }

    private async getDatabaseHooksDoc(instanceName: string, databaseName: string): Promise<IDatabaseHooks | null> {
        const result = await this.databaseHooksS.query<IDatabaseHooks[]>({
            find: <IDatabaseHooks_P>{
                instanceName,
                databaseName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
        }).toPromise();
        return result.data?.[0] || null;
    }

    private async getCollectionHooksDoc(instanceName: string, databaseName: string, collectionName: string): Promise<ICollectionHooks | null> {
        const result = await this.collectionHooksS.query<ICollectionHooks[]>({
            find: <ICollectionHooks_P>{
                instanceName,
                databaseName,
                collectionName,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
        }).toPromise();
        return result.data?.[0] || null;
    }

    private async getCollectionApiHooksDoc(instanceName: string, databaseName: string, collectionName: string, apiId: any): Promise<IInstanceApiHooks | null> {
        const result = await this.instanceApiHooksS.query<IInstanceApiHooks[]>({
            find: <IInstanceApiHooks_P>{
                instanceName,
                databaseName,
                collectionName,
                apiId,
                user: <any>this.authCS.getUserId(),
                active: true,
            },
        }).toPromise();
        return result.data?.[0] || null;
    }

    async getInstanceHooksDetail(instanceName: string, hookType: 'pre' | 'post') {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const doc = await this.getInstanceHooksDoc(instanceName);
        return (doc?.[field] || []) as IApiHook[];
    }

    async getDatabaseHooksDetail(instanceName: string, databaseName: string, hookType: 'pre' | 'post') {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const doc = await this.getDatabaseHooksDoc(instanceName, databaseName);
        return (doc?.[field] || []) as IApiHook[];
    }

    async getCollectionHooksDetail(instanceName: string, databaseName: string, collectionName: string, hookType: 'pre' | 'post') {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const doc = await this.getCollectionHooksDoc(instanceName, databaseName, collectionName);
        return (doc?.[field] || []) as IApiHook[];
    }

    async getCollectionApiHooksDetail(instanceName: string, databaseName: string, collectionName: string, apiId: string, hookType: 'pre' | 'post') {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const doc = await this.getCollectionApiHooksDoc(instanceName, databaseName, collectionName, apiId);
        return (doc?.[field] || []) as IApiHook[];
    }

    async saveInstanceHooks(instanceName: string, hookType: 'pre' | 'post', hooks: IApiHook[]) {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const existing = await this.getInstanceHooksDoc(instanceName);
        if (existing) {
            existing[field] = hooks;
            await this.instanceHooksS.put(existing._id, <IInstanceHooks_P>{ [field]: hooks }, { select: '_id' }).toPromise();
        } else {
            await this.instanceHooksS.post(<IInstanceHooks_P>{
                instanceName,
                preHooks: hookType === 'pre' ? hooks : [],
                postHooks: hookType === 'post' ? hooks : [],
                user: this.authCS.getUserId(),
                active: true,
            }).toPromise();
        }
    }

    async saveDatabaseHooks(instanceName: string, databaseName: string, hookType: 'pre' | 'post', hooks: IApiHook[]) {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const existing = await this.getDatabaseHooksDoc(instanceName, databaseName);
        if (existing) {
            await this.databaseHooksS.put(existing._id, <IDatabaseHooks_P>{ [field]: hooks }, { select: '_id' }).toPromise();
        } else {
            await this.databaseHooksS.post(<IDatabaseHooks_P>{
                instanceName,
                databaseName,
                preHooks: hookType === 'pre' ? hooks : [],
                postHooks: hookType === 'post' ? hooks : [],
                user: this.authCS.getUserId(),
                active: true,
            }).toPromise();
        }
    }

    async saveCollectionHooks(instanceName: string, databaseName: string, collectionName: string, hookType: 'pre' | 'post', hooks: IApiHook[]) {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const existing = await this.getCollectionHooksDoc(instanceName, databaseName, collectionName);
        if (existing) {
            await this.collectionHooksS.put(existing._id, <ICollectionHooks_P>{ [field]: hooks }, { select: '_id' }).toPromise();
        } else {
            await this.collectionHooksS.post(<ICollectionHooks_P>{
                instanceName,
                databaseName,
                collectionName,
                preHooks: hookType === 'pre' ? hooks : [],
                postHooks: hookType === 'post' ? hooks : [],
                user: this.authCS.getUserId(),
                active: true,
            }).toPromise();
        }
    }

    async saveCollectionApiHooks(instanceName: string, databaseName: string, collectionName: string, apiId: any, hookType: 'pre' | 'post', hooks: IApiHook[]) {
        const field = hookType === 'pre' ? 'preHooks' : 'postHooks';
        const existing = await this.getCollectionApiHooksDoc(instanceName, databaseName, collectionName, apiId);
        if (existing) {
            await this.instanceApiHooksS.put(existing._id, <IInstanceApiHooks_P>{ [field]: hooks }, { select: '_id' }).toPromise();
        } else {
            await this.instanceApiHooksS.post(<IInstanceApiHooks_P>{
                instanceName,
                databaseName,
                collectionName,
                apiId,
                preHooks: hookType === 'pre' ? hooks : [],
                postHooks: hookType === 'post' ? hooks : [],
                user: this.authCS.getUserId(),
                active: true,
            }).toPromise();
        }
    }
}
