import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'GEN DB IN CUSTOM APIS',
    settings: {
        ins: ['mongodb'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 1911,
                    Id: '1',
                    TestName: 'Save Custom API sys.db.gen.aggregate',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1073']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genAggregateMethod");
                        expect(resp.data.name).eql("genAggregateMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1912,
                    Id: '2',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genAggregateMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.aggre[0].first_name).eql('JENNIFER');`,
                    // @formatter:on
                },
                {
                    No: 1913,
                    Id: '3',
                    TestName: 'Save Custom API sys.db.gen.distinct',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1074']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genDistinctMethod");
                        expect(resp.data.name).eql("genDistinctMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1914,
                    Id: '4',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genDistinctMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let i = 0; i < ((resp.data.distValue.length) - 1); i++) {
                          if (resp.data.distValue[i].pincode < resp.data.distValue[i+1].pincode) expect().false;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 1915,
                    Id: '5',
                    TestName: 'Save Custom API sys.db.gen.getAll',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1075']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genGetAllMethod");
                        expect(resp.data.name).eql("genGetAllMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1916,
                    Id: '6',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genGetAllMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.distValue.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 1917,
                    Id: '7',
                    TestName: 'Save Custom API sys.db.gen.getAllByStream',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1076']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genGetAllByStreamMethod");
                        expect(resp.data.name).eql("genGetAllByStreamMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1918,
                    Id: '8',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genGetAllByStreamMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.arr.length).gt(0);`,
                    // @formatter:on
                },
                {
                    No: 1919,
                    Id: '9',
                    TestName: 'Save Custom API sys.db.gen.getById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1077']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genGetByIdMethod");
                        expect(resp.data.name).eql("genGetByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1920,
                    Id: '10',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genGetByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.pincode).eql(100050);`,
                    // @formatter:on
                },
                {
                    No: 1921,
                    Id: '11',
                    TestName: 'Save Custom API sys.db.gen.query',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1078']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genQueryMethod");
                        expect(resp.data.name).eql("genQueryMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1922,
                    Id: '12',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genQueryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getValue[0].pincode).eql(100050);
                        expect(resp.data.getValue[0].customer_id).to.have.key('_id', 'name', 'owner_id' );
                    `,
                    // @formatter:on
                },
                {
                    No: 1923,
                    Id: '13',
                    TestName: 'Save Custom API sys.db.gen.saveSingleOrMultiple',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1079']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genSaveSingleOrMultipleMethod");
                        expect(resp.data.name).eql("genSaveSingleOrMultipleMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1924,
                    Id: '14',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genSaveSingleOrMultipleMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.dbcall.first_name).eql('INK');`,
                    // @formatter:on
                },
                {
                    No: 1925,
                    Id: '17',
                    TestName: 'Save Custom API sys.db.gen.masterSave',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1081']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genMasterSaveMethod");
                        expect(resp.data.name).eql("genMasterSaveMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1926,
                    Id: '18',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genMasterSaveMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue.customer_id).eql(565);`,
                    // @formatter:on
                },
                {
                    No: 1927,
                    Id: '19',
                    TestName: 'Save Custom API sys.db.gen.removeByQuery',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1082']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genRemoveByQueryMethod");
                        expect(resp.data.name).eql("genRemoveByQueryMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1928,
                    Id: '20',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genRemoveByQueryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.getValue.deletedRowsCount).eql(1);
                        expect(resp.data.getValue.ids.length).eql(1);
                    `,
                    // @formatter:on
                },
                {
                    No: 1929,
                    Id: '25',
                    TestName: 'Save Custom API sys.db.gen.updateMany',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1085']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genUpdateManyMethod");
                        expect(resp.data.name).eql("genUpdateManyMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1930,
                    Id: '26',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genUpdateManyMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addValue.length).gt(0);
                        expect(resp.data.updateValue.updatedRowsCount).eql(2);
                        expect(resp.data.removeAbove.deletedRowsCount).eql(2);
                        expect(resp.data.getDel.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 1931,
                    Id: '27',
                    TestName: 'Save Custom API sys.db.gen.replaceById',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1086']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.path).eql("/genReplaceByIdMethod");
                        expect(resp.data.name).eql("genReplaceByIdMethod");
                    `,
                    // @formatter:on
                },
                {
                    No: 1932,
                    Id: '28',
                    TestName: 'Use above api',
                    Url: '/custom-api/$admin_path/genReplaceByIdMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.addValue.customer_id).eql(5588);
                        expect(resp.data.replaceValue.first_name).eql('XYZ');
                        expect(resp.data.replaceValue.pincode).eql(123456);
                        expect(resp.data.removeAbove.customer_id).eql(5588);
                        expect(resp.data.getDel.length).eql(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 1933,
                    Id: '29',
                    TestName: 'sys.db.gen.distinctQuery method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1127']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('genDistinctQueryMethod');`,
                    // @formatter:on
                },
                {
                    No: 1934,
                    Id: '30',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/genDistinctQueryMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue[0].category_id).eql(56572);`,
                    // @formatter:on
                },
                {
                    No: 1935,
                    Id: '31',
                    TestName: 'sys.db.gen.count method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1128']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('genCountMethod');`,
                    // @formatter:on
                },
                {
                    No: 1936,
                    Id: '32',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/genCountMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.getValue).gt(1);`,
                    // @formatter:on
                },
                {
                    No: 1937,
                    Id: '33',
                    TestName: 'sys.db.gen.arrayOperations method',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1129']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('genArrayOperationsMethod');`,
                    // @formatter:on
                },
                {
                    No: 1938,
                    Id: '34',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/genArrayOperationsMethod',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.pushTest[0].forEach((op) => {
                          expect(op.attributes.color).to.include("YELLOW");
                          expect(op.attributes.color).to.include("SKY_BLUE");
                        });
                        resp.data.pullTest[0].forEach((op) => {
                          expect(op.attributes.color).to.not.include("YELLOW");
                          expect(op.attributes.color).to.not.include("SKY_BLUE");
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 1939,
                    Id: '35',
                    TestName: 'sys.db.gen.removeById method with multiple method at same custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1130']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('genRemoveByIdWithMultipleMethods');`,
                    // @formatter:on
                },
                {
                    No: 1940,
                    Id: '36',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/genRemoveByIdWithMultipleMethods',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.setValue.customer_id).eql(78899);
                        expect(resp.data.removeValue.customer_id).eql(78899);
                        expect(resp.data.getValue).eql(null);
                    `,
                    // @formatter:on
                },
                {
                    No: 1941,
                    Id: '37',
                    TestName: 'sys.db.gen.replaceById method with multiple method at same custom API',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1131']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.name).eql('genReplaceByIdWithMultipleMethods');`,
                    // @formatter:on
                },
                {
                    No: 1942,
                    Id: '38',
                    TestName: 'Use above API',
                    Url: '/custom-api/$admin_path/genReplaceByIdWithMultipleMethods',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.setValue.customer_id).eql(78899);
                        expect(resp.data.replaceValue.first_name).eql("JETHALAL");
                        expect(resp.data.replaceValue.last_name).eql("GADA");
                        expect(resp.data.removeValue.customer_id).eql(78899);
                        expect(resp.data.getValue).eql(null);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                ins: 'mongodb',
                col: 'customers',
                method: 'get',
            },
            tests: [],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [],
        },
    ],
};

export default data;
