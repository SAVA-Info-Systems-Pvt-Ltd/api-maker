import { Model } from 'mongoose';
import S from '../../../Settings';
import ST from '../../../SettingsTest';
import { IFunctionJSON } from '../../../src/app/interfaces/shared/be-utils/IFunctionJSON';
import { ISchemaOverride } from '../../../src/app/interfaces/shared/models/ISchema';
import { EDataValidationType, EType, IPropertyValidation, ISchemaProperty } from '../../../src/assets/schema-types/types';
import ArrayOperationsTest from '../../mongoose-models/ArrayOperationsTest';
import City from '../../mongoose-models/City';
import Country from '../../mongoose-models/Country';
import Customer from '../../mongoose-models/Customer';
import CustomerStr from '../../mongoose-models/CustomerStr';
import Managers from '../../mongoose-models/Managers';
import Mobile from '../../mongoose-models/Mobile';
import MobileCompany from '../../mongoose-models/MobileCompany';
import MobileStore from '../../mongoose-models/MobileStore';
import Order from '../../mongoose-models/Order';
import Product from '../../mongoose-models/Products';
import State from '../../mongoose-models/State';
import Users from '../../mongoose-models/Users';
import Branch from '../../mongoose-models/Branch';
import Cp from '../../mongoose-models/Cp';
import Csc from '../../mongoose-models/Csc';
import AllTypes from '../../mongoose-models/AllTypes';

class MongodbTestDataUtils {
    public isLoaded: boolean = true;

    async setFullDatabase() {
        try {
            await this.loadMongooseModels();
            await this.fillDatabaseWithData();
        } catch (e) {
            S.logger.log(e);
            throw e;
        }
    }

    async cleanFullDatabase() {
        const collections = await ST.mongooseConnection.db.listCollections().toArray();
        for (const col of collections) await ST.mongooseConnection.dropCollection(col.name);
    }

    async cleanSpecificDatabase(db: string) {
        await this.cleanFullDatabase();
    }

    private async loadMongooseModels() {
        await Promise.allSettled([
            Customer.load(),
            Product.load(),
            CustomerStr.load(),
            Order.load(),
            ArrayOperationsTest.load(),
            City.load(),
            State.load(),
            Country.load(),
            Mobile.load(),
            MobileCompany.load(),
            MobileStore.load(),
            Users.load(),
            Managers.load(),
            Branch.load(),
            Cp.load(),
            Csc.load(),
            AllTypes.load(),
        ]);
    }

    private async fillDatabaseWithData() {
        await Promise.allSettled([
            ST.mongooseModels.customers.deleteMany({}),
            ST.mongooseModels.products.deleteMany({}),
            ST.mongooseModels.customersStrs.deleteMany({}),
            ST.mongooseModels.orders.deleteMany({}),
            ST.mongooseModels.arrayOperationsTests.deleteMany({}),
            ST.mongooseModels.cities.deleteMany({}),
            ST.mongooseModels.states.deleteMany({}),
            ST.mongooseModels.countries.deleteMany({}),
            ST.mongooseModels.mobiles.deleteMany({}),
            ST.mongooseModels.mobileCompanies.deleteMany({}),
            ST.mongooseModels.mobileStores.deleteMany({}),
            ST.mongooseModels.users.deleteMany({}),
            ST.mongooseModels.managers.deleteMany({}),
            ST.mongooseModels.branches.deleteMany({}),
            ST.mongooseModels.cps.deleteMany({}),
            ST.mongooseModels.cscs.deleteMany({}),
            ST.mongooseModels.allTypes.deleteMany({}),
        ]);

        await Promise.allSettled([
            this.saveDataSequentially(ST.mongooseModels.customers, S.resolveJson5('test/data/mongodb/customers.json5')),
            this.saveDataSequentially(ST.mongooseModels.products, S.resolveJson5('test/data/mongodb/products.json5')),
            this.saveDataSequentially(ST.mongooseModels.customersStrs, S.resolveJson5('test/data/mongodb/customers_strs.json5')),
            this.saveDataSequentially(ST.mongooseModels.orders, S.resolveJson5('test/data/mongodb/orders.json5')),
            this.saveDataSequentially(ST.mongooseModels.arrayOperationsTests, S.resolveJson5('test/data/mongodb/array_operations_tests.json5')),
            this.saveDataSequentially(ST.mongooseModels.cities, S.resolveJson5('test/data/mongodb/cities.json5')),
            this.saveDataSequentially(ST.mongooseModels.states, S.resolveJson5('test/data/mongodb/states.json5')),
            this.saveDataSequentially(ST.mongooseModels.countries, S.resolveJson5('test/data/mongodb/countries.json5')),
            this.saveDataSequentially(ST.mongooseModels.mobiles, S.resolveJson5('test/data/mongodb/mobiles.json5')),
            this.saveDataSequentially(ST.mongooseModels.mobileCompanies, S.resolveJson5('test/data/mongodb/mobile_companies.json5')),
            this.saveDataSequentially(ST.mongooseModels.mobileStores, S.resolveJson5('test/data/mongodb/mobile_stores.json5')),
            this.saveDataSequentially(ST.mongooseModels.users, S.resolveJson5('test/data/mongodb/users.json5')),
            this.saveDataSequentially(ST.mongooseModels.managers, S.resolveJson5('test/data/mongodb/managers.json5')),
            this.saveDataSequentially(ST.mongooseModels.branches, S.resolveJson5('test/data/mongodb/branches.json5')),
            this.saveDataSequentially(ST.mongooseModels.cps, S.resolveJson5('test/data/mongodb/cps.json5')),
            this.saveDataSequentially(ST.mongooseModels.cscs, S.resolveJson5('test/data/mongodb/cscs.json5')),
            this.saveDataSequentially(ST.mongooseModels.allTypes, S.resolveJson5('test/data/mongodb/all_types.json5')),
        ]);

        await S.ML.m.RedisUtils.resetAutoIncrement(S.ML.m.DH.redisInternal, ST.g.adminUser.apiPath, ST.g.instances.mongodb.name, ST.databases.inventory, ST.tables.customers, ['customer_id'], 1);

        await Promise.allSettled([
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.customers, <ISchemaOverride[]>[
                {
                    path: 'customer_id.isAutoIncrementByAM',
                    value: <any>{
                        start: 11,
                        step: 1,
                    },
                },
                {
                    path: 'shipping_id',
                    value: <ISchemaProperty>{
                        __type: EType.number,
                        instance: ST.g.instances.mongodb.name,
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.products, <ISchemaOverride[]>[
                {
                    path: 'owner_id',
                    value: <ISchemaProperty>{
                        __type: EType.number,
                        instance: ST.g.instances.mongodb.name,
                        database: ST.databases.inventory,
                        collection: ST.tables.customers,
                        column: 'customer_id',
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.customers_strs, <ISchemaOverride[]>[
                {
                    path: '_id',
                    value: EType.string,
                },
                {
                    path: 'first_name',
                    value: <ISchemaProperty>{
                        __type: EType.string,
                        instance: ST.g.instances.mysql_8.name,
                        database: ST.databases.inventory,
                        collection: ST.tables.customers,
                        column: 'first_name',
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.orders, <ISchemaOverride[]>[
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
                        instance: ST.g.instances.mongodb.name,
                        database: ST.databases.inventory,
                        collection: ST.tables.products,
                        column: 'id',
                    },
                },
                {
                    path: 'customer_id',
                    value: <ISchemaProperty>{
                        __type: EType.number,
                        instance: ST.g.instances.mongodb.name,
                        database: ST.databases.inventory,
                        collection: ST.tables.customers,
                        column: 'customer_id',
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.arrayOperationsTests, <ISchemaOverride[]>[
                {
                    path: 'ages',
                    value: [
                        {
                            _id: EType.objectId,
                            age: <ISchemaProperty>{
                                __type: EType.number,
                                validations: <IPropertyValidation>{
                                    required: true,
                                },
                            },
                            birth_year: <ISchemaProperty>{
                                __type: EType.number,
                                validations: <IPropertyValidation>{
                                    required: true,
                                },
                            },
                            country_id: <ISchemaProperty>{
                                __type: EType.string,
                                collection: 'countries',
                                column: '_id',
                            },
                        },
                    ],
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.cities, <ISchemaOverride[]>[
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
                    value: ST.g.instances.mongodb.name,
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
                                hash: '36751304621561651',
                                code: `(str) => {
                                            if (str && ['ABROAD', 'INSIDE'].includes(str)) throw new Error("You can not save city_name as '"+ str+ "'");
                                            else return true;}`,
                            },
                        },
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.states, <ISchemaOverride[]>[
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
                    value: ST.g.instances.mongodb.name,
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.countries, <ISchemaOverride[]>[
                {
                    path: 'country_name',
                    value: <ISchemaProperty>{
                        __type: EType.string,
                        validations: <IPropertyValidation>{
                            validatorFun: <any><IFunctionJSON>{
                                hash: '2776129397',
                                // language=JS
                                code: `(str) => {
                                    if (str && ['AHMEDABAD', 'SURAT'].includes(str)) throw new Error("You can not save country_name as '" + str + "'");
                                    else return true;
                                }`,
                            },
                        },
                        conversions: {
                            // The timer only has to prove an async conversionFun is awaited, so keep it tiny - every save touching this column pays it.
                            conversionFun: <any><IFunctionJSON>{
                                hash: '6463639232',
                                // language=JS
                                code: `(str) => {
                                    return new Promise((resolve) => {
                                        setTimeout(() => {
                                            if (str) resolve(str.toUpperCase());
                                            else resolve(str);
                                        }, 5);
                                    });
                                }`,
                            },
                        },
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.mobiles, <ISchemaOverride[]>[
                {
                    path: 'company_id',
                    value: <ISchemaProperty>{
                        __type: EType.objectId,
                        validations: <IPropertyValidation>{
                            required: true,
                        },
                        collection: ST.tables.mobile_companies,
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.mobile_companies, <ISchemaOverride[]>[
                {
                    path: 'store',
                    value: <ISchemaProperty>{
                        __type: EType.objectId,
                        validations: <IPropertyValidation>{
                            required: true,
                        },
                        collection: ST.tables.mobile_stores,
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.mobile_stores, <ISchemaOverride[]>[], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.users, [
                {
                    path: 'user_name',
                    value: <ISchemaProperty>{
                        __type: EType.string,
                        validations: {
                            minLength: 5,
                            maxLength: 15,
                            validatorFun: <any><IFunctionJSON>{
                                hash: '3340909146',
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.managers, <ISchemaOverride[]>[
                {
                    path: 'manager_id',
                    value: <ISchemaProperty>{
                        __type: EType.objectId,
                        collection: ST.tables.managers,
                    },
                },
            ], null),
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.branches, <ISchemaOverride[]>[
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.cps, <ISchemaOverride[]>[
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.cscs, <ISchemaOverride[]>[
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
            ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, ST.g.instances.mongodb, ST.databases.inventory, ST.tables.all_types, [], null),
        ]);
    }

    private async saveDataSequentially(model: Model<any>, dataArr: any[]) {
        for (const item of dataArr) await model.create(item);
    }
}

const temp = new MongodbTestDataUtils();
export default temp;
