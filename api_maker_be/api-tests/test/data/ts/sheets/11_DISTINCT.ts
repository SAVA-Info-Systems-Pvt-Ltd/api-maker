import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'DISTINCT',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 714,
                    Id: '1',
                    Doc: 'Y',
                    TestName: 'Simply All Distinct with fields and order',
                    Params: '/distinct/phone/1',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).greaterThan(1);
                        expect(resp.data).to.eql(_.uniq(resp.data));
                        expect(resp.data).to.eql(_.sortBy(resp.data,'phone'));
                    `,
                    // @formatter:on
                },
                {
                    No: 715,
                    Id: '2',
                    Doc: 'NA',
                    TestName: 'get all data and set in variable to check',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        let phones = [];
                        resp.data.forEach((re)=>{
                            delete re.customer_id; delete re.first_name;
                            delete re.last_name;  delete re.last_update;
                            delete re.pincode;   delete re.shipping_id;
                            delete re._id;    phones.push(re);
                        });
                        this.temp['phones'] = phones;
                    `,
                    // @formatter:on
                },
                {
                    No: 716,
                    Id: '3',
                    Doc: 'Y',
                    TestName: 'only field given',
                    Params: '/distinct/phone/',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).to.eql(this.temp['phones'].length);
                        Object.keys(resp.data[0]).length === 1;
                    `,
                    // @formatter:on
                },
                {
                    No: 717,
                    Id: '4',
                    Doc: 'Y',
                    TestName: 'Given multiple fields name',
                    Params: '/distinct/phone,first_name',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((re)=>{
                            expect(re).to.have.property('phone');
                            expect(re).to.have.property('first_name');
                        });
                    `,
                    // @formatter:on
                },
                {
                    No: 718,
                    Id: '5',
                    Doc: 'Y',
                    TestName: 'Order descending',
                    Params: '/distinct/phone/-1',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).greaterThan(1);
                        expect(resp.data).to.eql(_.uniq(resp.data));
                        expect(resp.data).to.eql(_.sortBy(resp.data,'phone').reverse());
                    `,
                    // @formatter:on
                },
                {
                    No: 719,
                    Id: '6',
                    Doc: 'Y',
                    TestName: 'Multiple fields with multiple order respectively',
                    Collection: 'products',
                    Params: '/distinct/price,owner_id/1,-1',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        let oldObj = [];
                        resp.data.forEach((re)=>{
                            if (re.price === 42187) {oldObj.push(re);}
                        });
                        for (let i = 0; i < oldObj.length - 1; i++) {
                            if (oldObj[i].owner_id > oldObj[i+1].owner_id) {expect(true).to.be.true;
                            } else {expect(false).to.be.false;}
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 720,
                    Id: '7',
                    TestName: 'x-am-response-case: camelCase',
                    Params: '/distinct/phone,first_name',
                    Headers: {
                        'x-am-response-case': 'camelCase',
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0]).to.have.any.keys('firstName');`,
                    // @formatter:on
                },
                {
                    No: 721,
                    Id: '8',
                    TestName: 'x-am-meta:true NOTE: It will not work when caching enabled.',
                    Params: '/distinct/phone,first_name',
                    Headers: {
                        'x-am-meta': 'true',
                        'x-am-cache-control': 'reset_cache',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.have.property('meta');`,
                    // @formatter:on
                },
                {
                    No: 722,
                    Id: '9',
                    TestName: 'x-am-content-type-response',
                    Params: '/distinct/phone,first_name',
                    Headers: {
                        'x-am-content-type-response': 'text/xml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain(['<?xml']);`,
                    // @formatter:on
                },
                {
                    No: 723,
                    Id: '10',
                    TestName: 'x-am-content-type-response: text/yaml',
                    Params: '/distinct/phone,first_name',
                    Headers: {
                        'x-am-content-type-response': 'text/yaml',
                    },
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp).to.contain('first_name: PENELOPE');`,
                    // @formatter:on
                },
                {
                    No: 724,
                    Id: '11',
                    Doc: 'NA',
                    TestName: 'Save empty string city_name',
                    Collection: 'cities',
                    Method: 'post',
                    Params: '/save-single-or-multiple',
                    Body: {
                        id: 1011,
                        state_id: 2011,
                        city_name: '',
                    },
                    StatusCode: 201,
                    Success: true,
                },
                {
                    No: 725,
                    Id: '12',
                    Doc: 'Y',
                    TestName: 'Find above empty string data',
                    Collection: 'cities',
                    Params: '/distinct/city_name,id/?find=&city_name=',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data[0].city_name).eql('');`,
                    // @formatter:on
                },
                {
                    No: 726,
                    Id: '101',
                    Doc: 'NA',
                    TestName: 'Get all customers to test above test',
                    Collection: 'customers',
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
                {
                    No: 727,
                    Id: '102',
                    Doc: 'NA',
                    TestName: 'Get all products to test above test',
                    Collection: 'products',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.id).not.to.be.gt(15);
                        });
                        expect(resp.data.length).eql(15);
                    `,
                    // @formatter:on
                },
                {
                    No: 728,
                    Id: '103',
                    Doc: 'NA',
                    TestName: 'Delete extra data from cities table',
                    Collection: 'cities',
                    Method: 'post',
                    Params: '/query/delete',
                    Body: {
                        find: {
                            id: {
                                $gt: 123,
                            },
                        },
                    },
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.deletedRowsCount).gt(0);
                    `,
                    // @formatter:on
                },
                {
                    No: 729,
                    Id: '104',
                    Doc: 'NA',
                    TestName: 'Get all cities to test above test',
                    Collection: 'cities',
                    Method: 'get',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        resp.data.forEach((ele)=>{
                            expect(ele.id).not.to.be.gt(123);
                        });
                        expect(resp.data.length).eql(23);
                    `,
                    // @formatter:on
                },
            ],
        },
        {
            id: 'NEGATIVE_TESTING',
            tabSettings: {
                col: 'customers',
                method: 'get',
            },
            tests: [
                {
                    No: 730,
                    Id: '1',
                    TestName: 'Give wrong field name',
                    Params: '/distinct/first_namee/',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [first_namee] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 731,
                    Id: '2',
                    TestName: 'Give wrong order value',
                    Params: '/distinct/first_name/asd',
                    StatusCode: 200,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.length).gte(1);
                        expect(resp.data[0]).to.have.property("first_name");
                    `,
                    // @formatter:on
                },
                {
                    No: 732,
                    Id: '3',
                    TestName: 'Do not give field and order value',
                    Params: '/distinct//',
                    StatusCode: 400,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).equals('Please provide field for distinct API. You can also provide multiple fields separated by comma.');`,
                    // @formatter:on
                },
                {
                    No: 733,
                    Id: '4',
                    TestName: 'Given wrong multiple fields name',
                    Params: '/distinct/phonee,first_namee',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [phonee, first_namee] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 734,
                    Id: '5',
                    TestName: 'One wrong, one correct fields name',
                    Params: '/distinct/phonee,first_name',
                    StatusCode: 500,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).contains("Unable to find [phonee] columns in schema of");`,
                    // @formatter:on
                },
                {
                    No: 735,
                    Id: '101',
                    TestName: 'Get all customers to test above test',
                    Collection: 'customers',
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
    ],
};

export default data;
