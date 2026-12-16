import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

const data: ISheetFileFormat = {
    name: 'VIRTUAL FIELD',
    settings: {
        ins: ['mysql_8', 'mongodb', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'branches',
                method: 'post',
            },
            tests: [
                {
                    No: 3261,
                    Id: '1',
                    TestName: 'Query for get data to fetch deep in VF of branches collection',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8020']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.id === item.cp.branch_id).to.be.true;
                            expect(item.id === item.csc.branch_id).to.be.true;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3262,
                    Id: '2',
                    TestName: 'Query for get data to fetch deep in VF of branches collection, isMultiple: true',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8021']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            for (let c of item.cp) expect(item.id === c.branch_id).to.be.true;
                            for (let c of item.csc) expect(item.id === c.branch_id).to.be.true;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3263,
                    Id: '3',
                    TestName: 'Deep VF using getAll',
                    Collection: 'branches',
                    Method: 'GET',
                    QueryParams: {
                        deep: '[{"s_key": "cp"},{"s_key": "csc"}]',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.id === item.cp.branch_id).to.be.true;
                            expect(item.id === item.csc.branch_id).to.be.true;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3264,
                    Id: '4',
                    TestName: 'Deep VF using getAll, isMultiple:true',
                    Collection: 'branches',
                    Method: 'GET',
                    QueryParams: {
                        deep: '[{"s_key": "cp","isMultiple":true},{"s_key": "csc","isMultiple":true}]',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            for (let c of item.cp) expect(item.id === c.branch_id).to.be.true;
                            for (let c of item.csc) expect(item.id === c.branch_id).to.be.true;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3265,
                    Id: '5',
                    TestName: 'Multi level deep with isMultiple:true',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8022']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                for (let item of resp.data) {
                                    expect(item.id === item.cp.branch_id).to.be.true;
                                    if(item.csc?.length) for (let c of item.csc) expect(item.cp.id === c.cp_id).to.be.true;
                                }
                            `,
                    // @formatter:on
                },
                {
                    TestName: 'Save update data',
                },
                {
                    No: 3266,
                    Id: '6',
                    TestName: 'Save new branch, cp, csc details',
                    Collection: 'branches',
                    Params: '/master-save?deep=cp,+csc',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8023']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.id === item.cp.branch_id).to.be.true;
                            expect(item.id === item.csc.branch_id).to.be.true;
                            expect(item.cp.id === item.csc.cp_id).to.be.true;
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3267,
                    Id: '7',
                    TestName: 'Update above branch, cp, csc details',
                    Collection: 'branches',
                    Params: '/master-save?deep=cp,+csc',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8024']();`,
                    // @formatter:on
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.id === item.cp.branch_id).to.be.true;
                            expect(item.id === item.csc.branch_id).to.be.true;
                            expect(item.cp.id === item.csc.cp_id).to.be.true;
                            if (item.id === 622) {
                                expect(item.name === 'Mumbai1').to.be.true;
                                expect(item.cp.name === 'Tinesh1').to.be.true;
                                expect(item.csc.name === 'Andheri1').to.be.true;
                            }
                            if (item.id === 611) {
                                expect(item.name === 'Banglore1').to.be.true;
                                expect(item.cp.name === 'Nimesh1').to.be.true;
                                expect(item.csc.name === 'North1').to.be.true;
                            }
                        }
                    `,
                    // @formatter:on
                },
                {
                    TestName: 'For single level deep',
                },
                {
                    No: 3268,
                    Id: '8',
                    TestName: 'Query for get data to fetch deep in VF of CPs collection',
                    Collection: 'cps',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8025']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                                for (let item of resp.data) {
                                    if (item.csc) expect(item.id === item.csc.cp_id).to.be.true;
                                }
                            `,
                    // @formatter:on
                },
                {
                    No: 3269,
                    Id: '9',
                    TestName: 'Query for get data to fetch deep in VF of CPs collection, with isMultiple:true',
                    Collection: 'cps',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8026']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            if (item.csc) {
                                for (let csc of item.csc) {
                                    expect(item.id === csc.cp_id).to.be.true;
                                }
                            }
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3270,
                    Id: '10',
                    TestName: 'Query for get data to fetch deep without VF of CSC collection',
                    Collection: 'cscs',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8027']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.cp_id).to.have.any.keys("name");
                            expect(item.branch_id).to.have.any.keys("name");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3271,
                    Id: '11',
                    TestName: 'Query for get data to fetch deep without VF of CSC collection and isMultiple: true',
                    Collection: 'cscs',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8028']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.cp_id[0]).to.have.any.keys("name");
                            expect(item.branch_id[0]).to.have.any.keys("name");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3272,
                    Id: '12',
                    TestName: 'Query for get data to fetch deep with VF and select the fields. If we do not pass branch_id in select it will not give in response',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8029']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item).to.not.include(['cp', 'csc']);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3273,
                    Id: '13',
                    TestName: 'Query for get data to fetch deep with VF and select the fields. If we pass branch_id in select it will give in response',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8030']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item).to.have.any.keys("cp", "csc");
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3274,
                    Id: '14',
                    TestName: 'Query get VF data with isMultiple and limit:1',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8031']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.cp.length).eql(1);
                            expect(item.csc.length).eql(1);
                        }
                    `,
                    // @formatter:on
                },
                {
                    No: 3275,
                    Id: '15',
                    TestName: 'Query get VF data with multilevel deep',
                    Collection: 'branches',
                    Params: '/query',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body8').default['8032']();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        for (let item of resp.data) {
                            expect(item.cp.branch_id.name === item.name);
                            expect(item.csc.branch_id.name === item.name);
                        }
                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
