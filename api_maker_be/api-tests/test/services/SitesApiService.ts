import S from '../../Settings';
import ST from '../../SettingsTest';
import { EModelApiPaths } from '../../src/app/enums/shared/EAPIId';
import { IApiUser } from '../../src/app/interfaces/shared/models/IApiUser';
import { ICustomApi } from '../../src/app/interfaces/shared/models/ICustomApi';
import { IAuthProvider } from '../../src/app/interfaces/shared/models/IAuthProvider';
import { IGroup } from '../../src/app/interfaces/shared/models/IGroup';
import { IInstance } from '../../src/app/interfaces/shared/models/IInstance';
import { ISchema, ISchema_P, ISchemaOverride } from '../../src/app/interfaces/shared/models/ISchema';
import { ISecret } from '../../src/app/interfaces/shared/models/ISecret';
import { IUser } from '../../src/app/interfaces/shared/models/IUser';
import { IMongoSchemaRes } from '../../src/app/interfaces/shared/plugins/mongodb-schema/IMongoSchemaRes';
import { EApiPaths, ERequestMethod, IDataValidation, IGetTokenRequest, IQueryFormat } from '../../src/assets/schema-types/types';

class SitesApiService {
    public isLoaded: boolean = true;

    async createAdminUser(dataJson: IUser): Promise<IUser> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/users`, undefined, undefined, undefined, dataJson, undefined, undefined, false, true);
    }

    async findAdminUserByEmail(email: string): Promise<IUser[]> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.GET, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/users?email=${email}`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
    }

    async deleteById(collection: string, id: string) {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.DELETE, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/${collection}/${id}`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
    }

    async findById(collection: string, id: string) {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.GET, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/${collection}/${id}`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
    }

    async createInstances(instances: IInstance[]): Promise<IInstance[]> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites${EModelApiPaths.INSTANCE}`, undefined, undefined, undefined, instances, undefined, undefined, false, true);
    }

    async createApiUser(dataJson: IApiUser): Promise<IApiUser> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/api-users`, undefined, undefined, undefined, dataJson, undefined, undefined, false, true);
    }

    async createTestSecret(dataJson: ISecret): Promise<ISecret> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/secrets`, undefined, undefined, undefined, dataJson, undefined, undefined, false, true);
    }

    async createGroup(dataJson: IGroup): Promise<IGroup> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/groups`, undefined, undefined, undefined, dataJson, undefined, undefined, false, true);
    }

    async getSchemaOfTable(instance: IInstance, databaseName: string, collectionName: string, apiPath: string): Promise<IMongoSchemaRes> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.GET, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/instances/${apiPath}/${instance.name}/${databaseName}/${collectionName}/get-schema`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
    }

    async getSchema(adminUser: IUser, instance: IInstance, databaseName: string, collectionName: string): Promise<ISchema> {
        const find: ISchema = <any><ISchema_P>{
            instance: <any>instance._id,
            databaseName,
            collectionName,
            user: <any>adminUser._id,
        };
        const query: IQueryFormat = {
            find,
            limit: 1,
        };
        const data = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/schemas/query`, undefined, undefined, undefined, query, undefined, undefined, false, true);
        return data[0];
    }

    async saveOrUpdateSchema(adminUser: IUser, instance: IInstance, databaseName: string, collectionName: string, schemaRes: IMongoSchemaRes, overrides: ISchemaOverride[], validations: IDataValidation[]): Promise<ISchema> {
        try {
            const existingSchema = await this.getSchema(adminUser, instance, databaseName, collectionName);
            if (existingSchema) return this.updateSchema(existingSchema, overrides);
            else {
                const schemaToSave: ISchema = <any><ISchema_P>{
                    instance: <any>instance._id,
                    instanceName: instance.name,
                    databaseName,
                    collectionName,
                    propertiesCode: schemaRes.fieldsString,
                    user: <any>adminUser._id,
                    overrides: overrides || [],
                    validations,
                };
                return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/schemas?__runningFromTestCase=true`, undefined, undefined, undefined, schemaToSave, undefined, undefined, false, true);
            }
        } catch (e) {
            S.logger.warn(`Schema generation error : ${instance.name} -> ${databaseName} -> ${collectionName}`);
            throw e;
        }
    }

    async updateSchema(existingSchema: ISchema, overrides: ISchemaOverride[]): Promise<ISchema> {
        try {
            return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.PUT, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/schemas/${existingSchema._id}`, undefined, undefined, undefined, existingSchema, undefined, undefined, false, true);
        } catch (e) {
            S.logger.warn(`Schema update error : ${existingSchema.instanceName} -> ${existingSchema.databaseName} -> ${existingSchema.collectionName}`);
            throw e;
        }
    }

    async getToken(apiUser: IApiUser): Promise<string> {
        const data = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}${EApiPaths.SYSTEM_API}/${ST.g.adminUser.apiPath}${EApiPaths.GET_TOKEN}`, undefined, undefined, undefined, <IGetTokenRequest>{
            u: apiUser.username,
            p: '12345',
        }, undefined, undefined, false, true);
        return data.token;
    }

    async createCustomApi(customApi: ICustomApi): Promise<IInstance[]> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites${EModelApiPaths.CUSTOM_APIS}`, undefined, undefined, undefined, customApi, undefined, undefined, false, true);
    }

    async createTokenGenerator(dataJson: IAuthProvider): Promise<IAuthProvider> {
        return await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites${EModelApiPaths.TOKEN_GENERATORS}`, undefined, undefined, undefined, dataJson, undefined, undefined, false, true);
    }

    async deleteTokenGeneratorsByUser(userId: string): Promise<void> {
        await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites${EModelApiPaths.TOKEN_GENERATORS}/query/delete`, undefined, undefined, undefined, { user: userId }, undefined, undefined, false, false);
    }
}

const temp = new SitesApiService();
export default temp;
