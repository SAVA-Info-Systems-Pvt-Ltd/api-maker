import S from '../../../Settings';
import ST from '../../../SettingsTest';
import { IFunctionJSON } from '../../../src/app/interfaces/shared/be-utils/IFunctionJSON';
import { ISchemaOverride } from '../../../src/app/interfaces/shared/models/ISchema';
import { EDataValidationType, EType, IPropertyValidation, ISchemaProperty } from '../../../src/assets/schema-types/types';

class PostgreSqlTestDataUtils {
    public isLoaded: boolean = true;

    async setFullDatabase() {
        try {
            await S.ML.m.PostgreSqlUtils.executeManyQueryPlain(ST.g.instances.postgresql, null, `drop database if exists ${ST.databases.inventory}`);
            await S.ML.m.PostgreSqlUtils.executeManyQueryPlain(ST.g.instances.postgresql, null, `create database ${ST.databases.inventory}`);
            await S.ML.m.PostgreSqlUtils.executeManyQueryPlain(ST.g.instances.postgresql, ST.databases.inventory, await S.resolveFile('test/data/sql/postgresql_create.sql'));

            await Promise.allSettled([
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.customers}`, <ISchemaOverride[]>[
                    {
                        path: 'shipping_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: ST.g.instances.postgresql.name,
                            database: ST.databases.inventory,
                            collection: `${ST.tables.public.orders}`,
                            column: 'shipping_id',
                            validations: <IPropertyValidation>{
                                max: 999999999,
                            },
                        },
                    },
                    {
                        path: 'first_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: <IPropertyValidation>{
                                required: true,
                                maxLength: 45,
                            },
                        },
                    },
                    {
                        path: 'last_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: <IPropertyValidation>{
                                required: true,
                                minLength: 2,
                            },
                        },
                    },
                    {
                        path: 'pincode',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            validations: <IPropertyValidation>{
                                required: true,
                                min: 1111,
                            },
                        },
                    },
                    {
                        path: 'phone',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            validations: <IPropertyValidation>{
                                required: true,
                                unique: true,
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.customers_strs}`, [], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.products}`, <ISchemaOverride[]>[
                    {
                        path: 'owner_id.instance',
                        value: ST.g.instances.postgresql.name,
                    },
                    {
                        path: 'owner_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'owner_id.collection',
                        value: `${ST.tables.public.customers}`,
                    },
                    {
                        path: 'owner_id.column',
                        value: 'customer_id',
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.customer_profile_image_maps}`, [], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.orders}`, [
                    {
                        path: 'total',
                        value: {},
                    },
                    {
                        path: 'total.__type',
                        value: EType.number,
                    },
                    {
                        path: 'total.isAutoIncrementByAM',
                        value: <any>{
                            start: 50000,
                            step: 10,
                        },
                    },
                    {
                        path: 'product_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: ST.g.instances.postgresql.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.public.products,
                            column: 'id',
                        },
                    },
                    {
                        path: 'customer_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: ST.g.instances.postgresql.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.public.customers,
                            column: 'customer_id',
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.cities}`, <ISchemaOverride[]>[
                    {
                        path: 'state_id',
                        value: {},
                    },
                    {
                        path: 'state_id.__type',
                        value: EType.number,
                    },
                    {
                        path: 'state_id.instance',
                        value: ST.g.instances.postgresql.name,
                    },
                    {
                        path: 'state_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'state_id.collection',
                        value: `${ST.tables.public.states}`,
                    },
                    {
                        path: 'state_id.column',
                        value: 'id',
                    },
                    {
                        path: 'city_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: <IPropertyValidation>{
                                validatorFun: <any><IFunctionJSON>{
                                    hash: '36723523545130228',
                                    code: `(str) => {
                                            if (str && ['ABROAD', 'INSIDE'].includes(str)) throw new Error("You can not save city_name as '"+ str+ "'");
                                            else return true;}`,
                                },
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.states}`, <ISchemaOverride[]>[
                    {
                        path: 'country_id',
                        value: {},
                    },
                    {
                        path: 'country_id.__type',
                        value: EType.number,
                    },
                    {
                        path: 'country_id.instance',
                        value: ST.g.instances.postgresql.name,
                    },
                    {
                        path: 'country_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'country_id.collection',
                        value: `${ST.tables.public.countries}`,
                    },
                    {
                        path: 'country_id.column',
                        value: 'id',
                    },
                ], [{
                    name: 'state_name_country_id',
                    type: EDataValidationType.SUPER_KEY,
                    paths: ['state_name', 'country_id'],
                }]),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.countries}`, <ISchemaOverride[]>[
                    {
                        path: 'country_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: <IPropertyValidation>{
                                validatorFun: <any><IFunctionJSON>{
                                    hash: '4673419524',
                                    code: `(str) => {
                    if (str && ['AHMEDABAD', 'SURAT'].includes(str)) throw new Error("You can not save country_name as '"+ str+ "'");
                    else return true;}`,
                                },
                            },
                            conversions: {
                                // The timer only has to prove an async conversionFun is awaited, so keep it tiny - every save touching this column pays it.
                                conversionFun: <any><IFunctionJSON>{
                                    hash: '8967317957',
                                    // language=JS
                                    code: `(str) => {
                                    return new Promise((resolve) => {
                                        setTimeout(()=>{
                                            if(str) resolve(str.toUpperCase());
                                            else resolve(str);
                                        }, 5);
                                    });
                                }`,
                                },
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.users}`, [
                    {
                        path: 'user_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: {
                                minLength: 5,
                                maxLength: 15,
                                validatorFun: <any><IFunctionJSON>{
                                    hash: '5587685244',
                                    code: `(str) => {
                                            if (str && ['SAVA', 'APIMAKER_APIMAKER'].includes(str)) throw new Error("You can not save user_name as '"+ str+ "'");
                                            else return true;}`,
                                },
                            },
                        },
                    },
                    {
                        path: 'password',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            conversions: {
                                encryption: true,
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.managers}`, <ISchemaOverride[]>[
                    {
                        path: 'manager_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            collection: ST.tables.managers,
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.branches}`, <ISchemaOverride[]>[
                    {
                        path: 'id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                        },
                    },
                    {
                        path: 'name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                        },
                    },
                    {
                        path: 'cp',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            isVirtualField: true,
                            s_columnVirtualLinker: 'id',
                            t_columnVirtualLinker: 'branch_id',
                            collection: `${ST.tables.public.cps}`,
                        },
                    },
                    {
                        path: 'csc',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            isVirtualField: true,
                            s_columnVirtualLinker: 'id',
                            t_columnVirtualLinker: 'branch_id',
                            collection: `${ST.tables.public.cscs}`,
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.cps}`, <ISchemaOverride[]>[
                    {
                        path: 'id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                        },
                    },
                    {
                        path: 'name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                        },
                    },
                    {
                        path: 'branch_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                        },
                    },
                    {
                        path: 'csc',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            isVirtualField: true,
                            s_columnVirtualLinker: 'id',
                            t_columnVirtualLinker: 'cp_id',
                            collection: `${ST.tables.public.cscs}`,
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, `${ST.tables.public.cscs}`, <ISchemaOverride[]>[
                    {
                        path: 'id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                        },
                    },
                    {
                        path: 'name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                        },
                    },
                    {
                        path: 'branch_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            table: `${ST.tables.public.branches}`,
                            column: 'id',
                            validations: <IPropertyValidation>{
                                required: true,
                            },
                        },
                    },
                    {
                        path: 'cp_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            table: `${ST.tables.public.cps}`,
                            column: 'id',
                            validations: <IPropertyValidation>{
                                required: true,
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.postgresql, ST.databases.inventory, ST.tables.public.all_types, [], null),
            ]);
        } catch (e) {
            S.logger.error(e);
            throw e;
        }
    }

    async cleanFullDatabase() {
        await S.ML.m.PostgreSqlUtils.executeManyQueryPlain(ST.g.instances.postgresql, null, await S.resolveFile('test/data/sql/postgresql_clean.sql'));
    }

    async cleanSpecificDatabase(db: string) {
        await this.cleanFullDatabase();
    }
}

const temp = new PostgreSqlTestDataUtils();
export default temp;
