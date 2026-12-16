import S from '../../../Settings';
import ST from '../../../SettingsTest';
import { IFunctionJSON } from '../../../src/app/interfaces/shared/be-utils/IFunctionJSON';
import { IInstance } from '../../../src/app/interfaces/shared/models/IInstance';
import { ISchemaOverride } from '../../../src/app/interfaces/shared/models/ISchema';
import { EDataValidationType, EType, IPropertyValidation, ISchemaProperty } from '../../../src/assets/schema-types/types';

class MysqlMariaTestDataUtils {
    public isLoaded: boolean = true;

    async setFullDatabase(mode: 'mysql' | 'maria') {
        if (mode === 'mysql') await this.setFullDatabasePrivate(mode, ST.g.instances.mysql_8);
        else if (mode === 'maria') await this.setFullDatabasePrivate(mode, ST.g.instances.mariadb);
    }

    private async setFullDatabasePrivate(mode, instance: IInstance) {
        try {
            if (mode === 'mysql') await S.ML.m.MysqlUtils.executeQuery(instance, await S.resolveFile('test/data/sql/mysql_create.sql'), false);
            else if (mode === 'maria') await S.ML.m.MysqlUtils.executeQuery(instance, await S.resolveFile('test/data/sql/maria_create.sql'), false);

            await Promise.allSettled([
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.customers, <ISchemaOverride[]>[
                    {
                        path: 'customer_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: instance.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.orders,
                            column: 'customer_id',
                        },
                    },
                    {
                        path: 'shipping_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: instance.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.orders,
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
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.customers_strs, [], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.products, <ISchemaOverride[]>[
                    {
                        path: 'owner_id',
                        value: {},
                    },
                    {
                        path: 'owner_id.__type',
                        value: EType.number,
                    },
                    {
                        path: 'owner_id.instance',
                        value: instance.name,
                    },
                    {
                        path: 'owner_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'owner_id.collection',
                        value: ST.tables.customers,
                    },
                    {
                        path: 'owner_id.column',
                        value: 'customer_id',
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.customer_profile_image_maps, [], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.orders, [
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
                            instance: instance.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.products,
                            column: 'id',
                        },
                    },
                    {
                        path: 'customer_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            instance: instance.name,
                            database: ST.databases.inventory,
                            collection: ST.tables.customers,
                            column: 'customer_id',
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.cities, <ISchemaOverride[]>[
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
                        value: instance.name,
                    },
                    {
                        path: 'state_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'state_id.collection',
                        value: ST.tables.states,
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
                                    hash: '36751303245346228',
                                    code: `(str) => {
                                            if (str && ['ABROAD', 'INSIDE'].includes(str)) throw new Error("You can not save city_name as '"+ str+ "'");
                                            else return true;}`,
                                },
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.states, <ISchemaOverride[]>[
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
                        value: instance.name,
                    },
                    {
                        path: 'country_id.database',
                        value: ST.databases.inventory,
                    },
                    {
                        path: 'country_id.collection',
                        value: ST.tables.countries,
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
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.countries, <ISchemaOverride[]>[
                    {
                        path: 'country_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: <IPropertyValidation>{
                                validatorFun: <any><IFunctionJSON>{
                                    hash: '367513034526228',
                                    code: `(str) => {
                                            if (str && ['AHMEDABAD', 'SURAT'].includes(str)) throw new Error("You can not save country_name as '"+ str+ "'");
                                            else return true;}`,
                                },
                            },
                            conversions: {
                                // The timer only has to prove an async conversionFun is awaited, so keep it tiny - every save touching this column pays it.
                                conversionFun: <any><IFunctionJSON>{
                                    hash: '895120044',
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
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.customer_products, [], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.users, [
                    {
                        path: 'user_name',
                        value: <ISchemaProperty>{
                            __type: EType.string,
                            validations: {
                                minLength: 5,
                                maxLength: 15,
                                validatorFun: <any><IFunctionJSON>{
                                    hash: '701766429',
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
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.managers, <ISchemaOverride[]>[
                    {
                        path: 'manager_id',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            collection: ST.tables.managers,
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.branches, <ISchemaOverride[]>[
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
                            collection: 'cps',
                        },
                    },
                    {
                        path: 'csc',
                        value: <ISchemaProperty>{
                            __type: EType.number,
                            isVirtualField: true,
                            s_columnVirtualLinker: 'id',
                            t_columnVirtualLinker: 'branch_id',
                            collection: 'cscs',
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.cps, <ISchemaOverride[]>[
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
                            collection: 'cscs',
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.cscs, <ISchemaOverride[]>[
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
                            table: 'branches',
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
                            table: 'cps',
                            column: 'id',
                            validations: <IPropertyValidation>{
                                required: true,
                            },
                        },
                    },
                ], null),
                ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, instance, ST.databases.inventory, ST.tables.all_types, [], null),
            ]);
        } catch (e) {
            S.logger.error(e);
            throw e;
        }
    }

    async cleanFullDatabase(mode: 'mysql' | 'maria') {
        if (mode === 'mysql') await S.ML.m.MysqlUtils.executeQuery(ST.g.instances.mysql_8, await S.resolveFile('test/data/sql/mysql_clean.sql'), false);
        else if (mode === 'maria') await S.ML.m.MysqlUtils.executeQuery(ST.g.instances.mariadb, await S.resolveFile('test/data/sql/maria_clean.sql'), false);
    }

    async cleanSpecificDatabase(mode: 'mysql' | 'maria', db: string) {
        await this.cleanFullDatabase(mode);
    }
}

const temp = new MysqlMariaTestDataUtils();
export default temp;
