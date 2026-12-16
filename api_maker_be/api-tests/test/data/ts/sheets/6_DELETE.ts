import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'DELETE',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'delete',
            },
            tests: [
                {
                    No: 378,
                    Id: '1',
                    Doc: 'NA',
                    TestName: 'save multiple data',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1013']();`,
                    // @formatter:on
                    StatusCode: 201,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            this.temp.first_obj_id = resp.data[0]._id;
                            this.temp.second_obj_id = resp.data[1]._id;
                        }
                        this.temp.first_objId = resp.data[0].customer_id;
                    `,
                    // @formatter:on
                },
                {
                    No: 379,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Delete By ID with select in return',
                    QueryParams: {
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/" + this.temp.first_obj_id;
                        } else {
                            finalUrl = finalUrl + "/" + this.temp.first_objId
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(!!resp.data.first_name).equals(true);
                        expect(!!resp.data.last_name).equals(false);
                        expect(Object.keys(resp.data).length).equals(2);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp.first_obj_id;
                        delete this.temp.second_obj_id;
                        delete this.temp.first_objId;
                    `,
                    // @formatter:on
                },
                {
                    No: 380,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'Delete By ID with custom primaryKey',
                    Params: '/Brook/first_name',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.first_name).equals('Brook');`,
                    // @formatter:on
                },
                {
                    No: 381,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'save data to delete',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        first_name: 'Ashley',
                        last_name: 'Joelle',
                        phone: '9945044660',
                        last_update: '2021-09-11T23:07:35.362Z',
                        pincode: 90189,
                        shipping_id: 37297,
                    },
                    StatusCode: 201,
                },
                {
                    No: 382,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'id as Alphabet and primary key',
                    Params: '/Joelle/last_name',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.last_name).equal('Joelle');`,
                    // @formatter:on
                },
                {
                    TestName: '5-6-7 for single test',
                },
                {
                    No: 383,
                    Id: '6',
                    Doc: 'NA',
                    TestName: 'save multiple data',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1014']();`,
                    // @formatter:on
                    StatusCode: 201,
                },
                {
                    No: 384,
                    Id: '7',
                    Doc: 'Y',
                    TestName: 'Delete only one while we have multiple match of last_name',
                    Params: '/Roslyn1789/last_name',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.last_name).equal('Roslyn1789');`,
                    // @formatter:on
                },
                {
                    No: 385,
                    Id: '8',
                    Doc: 'NA',
                    TestName: 'Get all and check we do not delete all match',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let count = 0;
                        resp.data.forEach((res) => {
                            if (res.last_name === 'Roslyn1789') count++;
                        });
                        if (tab.tabSettings.ins !== "postgresql") expect(count).gt(0);
                        else expect(count===0).to.be.true;
                    `,
                    // @formatter:on
                },
                {
                    // @formatter:off
                    // language=JavaScript
                    Validate: `console.log(resp);`,
                    // @formatter:on
                },
                {
                    No: 386,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'Delete extra data from customers table',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            customer_id: {
                                $gt: 10,
                            },
                        },
                    },
                    StatusCode: 200,
                },
                {
                    No: 387,
                    Id: '105',
                    Doc: 'NA',
                    TestName: 'Get all customers to test above test',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.customer_id).not.to.be.gt(10);
                        });
                        expect(resp.data.length).eql(10);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'MONGODB',
            tabSettings: {
                col: 'customers',
                method: 'delete',
                ins: 'mongodb',
            },
            tests: [
                {
                    No: 388,
                    Id: '1',
                    Doc: 'NA',
                    TestName: 'save multiple data',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body1').default['1013']();`,
                    // @formatter:on
                    StatusCode: 201,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            this.temp.first_obj_id = resp.data[0]._id;
                            this.temp.second_obj_id = resp.data[1]._id;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 389,
                    Id: '2',
                    Doc: 'Y',
                    TestName: 'Delete By ID with select in return',
                    QueryParams: {
                        select: 'first_name',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        if (tab.tabSettings.ins === "mongodb") {
                            finalUrl = finalUrl + "/" + this.temp.first_obj_id;
                        }
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(!!resp.data.first_name).equals(true);
                        expect(!!resp.data.last_name).equals(false);
                        expect(Object.keys(resp.data).length).equals(2);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        delete this.temp.first_obj_id;
                        delete this.temp.second_obj_id;
                    `,
                    // @formatter:on
                },
                {
                    TestName: '3,4 tests for ticket 355',
                },
                {
                    No: 390,
                    Id: '3',
                    TestName: 'In DB _id type is string, so when we try to removeById it will delete string "1", not delete number 1 data',
                    Collection: 'customers_strs',
                    Params: '/1',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data._id).eql('1');`,
                    // @formatter:on
                },
                {
                    No: 391,
                    Id: '4',
                    Doc: 'NA',
                    TestName: 'get all',
                    Collection: 'customers_strs',
                    Method: 'get',
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let foundObj = {_id:1,first_name:'Tom',last_name:'Cruise'};
                        expect(resp.data).to.deep.includes(foundObj);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'delete',
            },
            tests: [
                {
                    No: 392,
                    Id: '2',
                    TestName: 'give alphabetic as ID',
                    Params: '/werf',
                    StatusCode: 400,
                },
                {
                    No: 393,
                    Id: '3',
                    TestName: 'Try to delete ID which is not in db',
                    Params: '/899999',
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        if (tab.tabSettings.ins==="mongodb") { expect(resp.errors[0].message).eql("Unable to convert '899999' to objectId based on your schema type.");}
                        else {expect(resp.data).eql(null);}
                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
