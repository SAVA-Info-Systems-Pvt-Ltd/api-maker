import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

/**
 * `find` is written as MongoDB writes a filter, on each of the four kinds of database : every query operator of
 * MongoDB, the lists `$and`, `$or` and `$nor` inside each other, `null`, and regular expressions.
 *
 * A row of this sheet does not name the rows its filter has to find. It reads every row of the table through the
 * same API and keeps the ones `matches` says yes to : `matches` is JavaScript about one row, `r`, which says what
 * the filter means. The same check holds on MongoDB, MySQL, MariaDB and PostgreSQL, whatever the tables hold when
 * the sheet runs. (The `status` of a product is a boolean in MongoDB and 0 or 1 in the tables :
 * `matches` asks whether it is set, `!!r.status`.)
 *
 * With `some`, the filter has to find some rows and leave some out : a filter which finds nothing, or everything,
 * would pass with any answer.
 */
function finds(matches: string, key = 'id', some = true): string {
    return `
        const everything = (await ST.ML.m.TestUtils.hitAPIForTestingOnly(test, 'post', testGlobals.token, testGlobals.urlBase + '/query', {}, { find: {}, limit: 5000 })).resp.data;
        const keys = (rows) => rows.map((r) => r.${key}).sort((a, b) => a - b);
        const wanted = keys(everything.filter((r) => ${matches}));
        expect(resp.errors || []).eql([]);
        expect(keys(resp.data)).eql(wanted);
        ${some ? 'expect(wanted.length).gt(0); expect(wanted.length).lt(everything.length);' : ''}
    `;
}

/** [`finds`] for the customers : one of them has no `shipping_id` (`NULL` in a table, no field in MongoDB). */
function findsCustomers(matches: string, some = true): string {
    return finds(matches, 'customer_id', some);
}

/**
 * [`findsCustomers`] for a filter which negates (`$ne`, `$nin`, `$not`, `$nor`) : MongoDB finds the customer without
 * a `shipping_id` too, and for a SQL instance a comparison with `NULL` is not true, so that customer is left out.
 * `matches` says what the filter means for a customer which has one.
 */
function negates(matches: string): string {
    return `
        const everything = (await ST.ML.m.TestUtils.hitAPIForTestingOnly(test, 'post', testGlobals.token, testGlobals.urlBase + '/query', {}, { find: {}, limit: 5000 })).resp.data;
        const keys = (rows) => rows.map((r) => r.customer_id).sort((a, b) => a - b);
        const withValue = everything.filter((r) => r.shipping_id != null && (${matches}));
        const without = everything.filter((r) => r.shipping_id == null);
        expect(without.length).gt(0);
        expect(withValue.length).gt(0);
        expect(resp.errors || []).eql([]);
        expect(keys(resp.data)).eql(keys(tab.tabSettings.ins === 'mongodb' ? withValue.concat(without) : withValue));
    `;
}

/** What a SQL instance answers an operator no table answers, and what `onMongodb` checks on MongoDB. */
function onlyMongodb(operator: string, onMongodb: string): string {
    return `
        if (tab.tabSettings.ins === 'mongodb') { ${onMongodb} }
        else {
            expect(resp.success).eql(false);
            expect(resp.errors[0].message).eql("Error on building query. Unknown Operator '${operator}' found.");
        }
    `;
}

/** The same call on the generated API of the table (`/api/gen`), which has no schema to convert values with. */
const GEN = `finalUrl = finalUrl.replace('/schema/', '/gen/');`;

const data: ISheetFileFormat = {
    name: 'FIND_OPERATORS',
    settings: {
        ins: ['mongodb', 'mysql_8', 'mariadb', 'postgresql'],
        db: 'inventory',
    },
    tabs: [
        {
            id: 'AND_OR_NOR_NOT',
            tabSettings: {
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 4449,
                    Id: '1',
                    TestName: 'Several operators of one column are all required, on every database',
                    Params: '/query',
                    Body: { find: { owner_id: { $gte: 2, $lte: 5 } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id >= 2 && r.owner_id <= 5'),
                },
                {
                    No: 4450,
                    Id: '2',
                    TestName: 'Three operators of one column, next to another column',
                    Params: '/query',
                    Body: { find: { owner_id: { $gt: 1, $lt: 9, $ne: 4 }, status: 0 } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id > 1 && r.owner_id < 9 && r.owner_id !== 4 && !r.status'),
                },
                {
                    No: 4451,
                    Id: '3',
                    TestName: '$nor : none of the conditions',
                    Params: '/query',
                    Body: { find: { $nor: [{ owner_id: 1 }, { price: { $gt: 50000 } }] } },
                    StatusCode: 200,
                    Validate: finds('!(r.owner_id === 1 || r.price > 50000)'),
                },
                {
                    No: 4452,
                    Id: '4',
                    TestName: '$nor next to a column : the conditions of one of its items belong together',
                    Params: '/query',
                    Body: { find: { status: 0, $nor: [{ owner_id: 1, price: 42187 }, { name: 'Breanne' }] } },
                    StatusCode: 200,
                    Validate: finds(`!r.status && !((r.owner_id === 1 && r.price === 42187) || r.name === 'Breanne')`),
                },
                {
                    No: 4453,
                    Id: '5',
                    TestName: '$not of a comparison',
                    Params: '/query',
                    Body: { find: { price: { $not: { $gt: 42187 } } } },
                    StatusCode: 200,
                    Validate: finds('!(r.price > 42187)'),
                },
                {
                    No: 4454,
                    Id: '6',
                    TestName: '$not of several operators : not all of them hold',
                    Params: '/query',
                    Body: { find: { price: { $not: { $gte: 20000, $lte: 50000 } } } },
                    StatusCode: 200,
                    Validate: finds('!(r.price >= 20000 && r.price <= 50000)'),
                },
                {
                    No: 4455,
                    Id: '7',
                    TestName: '$not of $in and of $nin, with values written as texts',
                    Params: '/query',
                    Body: { find: { owner_id: { $not: { $in: ['1', '2', '3'] } }, category_id: { $not: { $nin: [56572, '74408', 61764] } } } },
                    StatusCode: 200,
                    Validate: finds('![1, 2, 3].includes(r.owner_id) && [56572, 74408, 61764].includes(r.category_id)'),
                },
                {
                    No: 4456,
                    Id: '8',
                    TestName: '$and of two $or',
                    Params: '/query',
                    Body: { find: { $and: [{ $or: [{ owner_id: 1 }, { owner_id: 2 }] }, { $or: [{ status: 1 }, { price: { $lt: 50000 } }] }] } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id === 1 || r.owner_id === 2) && (!!r.status || r.price < 50000)'),
                },
                {
                    No: 4457,
                    Id: '9',
                    TestName: '$or of two $and, next to a column',
                    Params: '/query',
                    Body: {
                        find: {
                            status: 0,
                            $or: [
                                { $and: [{ owner_id: { $gte: 1 } }, { owner_id: { $lte: 2 } }] },
                                { $and: [{ price: { $gt: 30000 } }, { name: 'Ramiro' }] },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Validate: finds(`!r.status && ((r.owner_id >= 1 && r.owner_id <= 2) || (r.price > 30000 && r.name === 'Ramiro'))`),
                },
                {
                    No: 4458,
                    Id: '10',
                    TestName: 'Three levels : $nor inside $or inside $and',
                    Params: '/query',
                    Body: { find: { $and: [{ $or: [{ $nor: [{ status: 1 }, { owner_id: { $gt: 3 } }] }, { price: 83578 }] }, { id: { $ne: 1 } }] } },
                    StatusCode: 200,
                    Validate: finds('(!(!!r.status || r.owner_id > 3) || r.price === 83578) && r.id !== 1'),
                },
                {
                    No: 4459,
                    Id: '11',
                    TestName: 'Columns, $or, $and and $nor side by side : all of them are required',
                    Params: '/query',
                    Body: {
                        find: {
                            status: 0,
                            $or: [{ owner_id: { $lte: 3 } }, { price: { $gte: 50000 } }],
                            $and: [{ id: { $gt: 2 } }, { $or: [{ category_id: 56572 }, { owner_id: { $in: [1, 2, 5] } }] }],
                            $nor: [{ name: 'Blanca' }, { id: 10 }],
                        },
                    },
                    StatusCode: 200,
                    Validate: finds(`!r.status && (r.owner_id <= 3 || r.price >= 50000) && r.id > 2 && (r.category_id === 56572 || [1, 2, 5].includes(r.owner_id)) && !(r.name === 'Blanca' || r.id === 10)`),
                },
                {
                    No: 4460,
                    Id: '12',
                    TestName: 'An $or inside an $or, an $and inside an $and',
                    Params: '/query',
                    Body: {
                        find: {
                            $or: [
                                { $or: [{ id: 1 }, { id: 2 }] },
                                { $and: [{ status: 1 }, { $and: [{ owner_id: { $gte: 3 } }, { owner_id: { $lte: 4 } }] }] },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Validate: finds('r.id === 1 || r.id === 2 || (!!r.status && r.owner_id >= 3 && r.owner_id <= 4)'),
                },
                {
                    No: 4461,
                    Id: '13',
                    TestName: 'An item of $or with several columns, and one with several operators',
                    Params: '/query',
                    Body: { find: { $or: [{ owner_id: 3, status: 1 }, { price: { $gt: 16000, $lt: 21000 } }] } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id === 3 && !!r.status) || (r.price > 16000 && r.price < 21000)'),
                },
                {
                    No: 4462,
                    Id: '14',
                    TestName: 'The same lists as a query param of get all (JSON5)',
                    Method: 'get',
                    QueryParamsStr: 'find={$nor:[{owner_id:1},{price:{$gt:50000}}],$or:[{status:1},{id:{$lte:6}}]}&limit=5000',
                    StatusCode: 200,
                    Validate: finds('!(r.owner_id === 1 || r.price > 50000) && (!!r.status || r.id <= 6)'),
                },
                {
                    No: 4463,
                    Id: '15',
                    TestName: 'Count with $nor and $not',
                    Params: '/count',
                    Body: { find: { $nor: [{ owner_id: 1 }, { price: { $gt: 50000 } }], id: { $not: { $gt: 12 } } } },
                    StatusCode: 200,
                    // language=JavaScript
                    Validate: `
                        const everything = (await ST.ML.m.TestUtils.hitAPIForTestingOnly(test, 'post', testGlobals.token, testGlobals.urlBase + '/query', {}, { find: {}, limit: 5000 })).resp.data;
                        const wanted = everything.filter((r) => !(r.owner_id === 1 || r.price > 50000) && !(r.id > 12)).length;
                        expect(wanted).gt(0);
                        expect(Number(resp.data)).eql(wanted);
                    `,
                },
                {
                    No: 4464,
                    Id: '16',
                    TestName: 'Distinct with $or of $and',
                    Params: '/distinct/owner_id',
                    Body: { find: { $or: [{ $and: [{ status: 1 }, { price: { $gt: 60000 } }] }, { owner_id: { $not: { $gt: 2 } } }] } },
                    StatusCode: 200,
                    // language=JavaScript
                    Validate: `
                        const everything = (await ST.ML.m.TestUtils.hitAPIForTestingOnly(test, 'post', testGlobals.token, testGlobals.urlBase + '/query', {}, { find: {}, limit: 5000 })).resp.data;
                        const owners = everything.filter((r) => (!!r.status && r.price > 60000) || !(r.owner_id > 2)).map((r) => r.owner_id);
                        const wanted = [...new Set(owners)].sort((a, b) => a - b);
                        expect(wanted.length).gt(1);
                        expect(resp.data.map((r) => r.owner_id).sort((a, b) => a - b)).eql(wanted);
                    `,
                },
                {
                    No: 4465,
                    Id: '17',
                    TestName: 'The generated API takes the same lists',
                    Params: '/query',
                    Body: { find: { $nor: [{ owner_id: 1 }, { price: { $gt: 50000 } }], id: { $not: { $gt: 12 } }, category_id: { $gte: 40000, $lte: 60000 } } },
                    PreHook: GEN,
                    StatusCode: 200,
                    Validate: finds('!(r.owner_id === 1 || r.price > 50000) && !(r.id > 12) && r.category_id >= 40000 && r.category_id <= 60000'),
                },
            ],
        },
        {
            id: 'NOTHING_TO_MATCH',
            tabSettings: {
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 4466,
                    Id: '1',
                    TestName: '$in of no values finds no row',
                    Params: '/query',
                    Body: { find: { owner_id: { $in: [] } } },
                    StatusCode: 200,
                    Validate: `expect(resp.data).eql([]);`,
                },
                {
                    No: 4467,
                    Id: '2',
                    TestName: '$nin of no values finds every row, on every database',
                    Params: '/query',
                    Body: { find: { owner_id: { $nin: [] } }, limit: 5000 },
                    StatusCode: 200,
                    Validate: finds('true', 'id', false),
                },
                {
                    No: 4468,
                    Id: '3',
                    TestName: 'An item of $or which can match nothing is one way less to match : the others still match',
                    Params: '/query',
                    Body: { find: { $or: [{ owner_id: { $in: [] } }, { owner_id: 2 }] } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id === 2'),
                },
                {
                    No: 4469,
                    Id: '4',
                    TestName: 'An item of $nor which can match nothing keeps no row out',
                    Params: '/query',
                    Body: { find: { $nor: [{ owner_id: { $in: [] } }, { owner_id: 2 }] } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id !== 2'),
                },
                {
                    No: 4470,
                    Id: '5',
                    TestName: 'An item of $and which can match nothing leaves nothing',
                    Params: '/query',
                    Body: { find: { $and: [{ owner_id: { $in: [] } }, { status: 0 }] } },
                    StatusCode: 200,
                    Validate: `expect(resp.data).eql([]);`,
                },
                {
                    No: 4471,
                    Id: '6',
                    TestName: 'An $or whose every item can match nothing leaves nothing',
                    Params: '/query',
                    Body: { find: { $or: [{ owner_id: { $in: [] } }, { $and: [{ id: { $in: [] } }, { status: 0 }] }] } },
                    StatusCode: 200,
                    Validate: `expect(resp.data).eql([]);`,
                },
                {
                    No: 4472,
                    Id: '7',
                    TestName: 'The generated API : $in and $nin of no values inside $or and $not',
                    Params: '/query',
                    Body: { find: { $or: [{ owner_id: { $in: [] } }, { owner_id: 2 }], id: { $nin: [] }, price: { $not: { $in: [] } } } },
                    PreHook: GEN,
                    StatusCode: 200,
                    Validate: finds('r.owner_id === 2'),
                },
            ],
        },
        {
            id: 'NULL',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    No: 4473,
                    Id: '1',
                    TestName: 'null : the rows without a value (IS NULL on a SQL instance)',
                    Params: '/query',
                    Body: { find: { shipping_id: null } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null'),
                },
                {
                    No: 4474,
                    Id: '2',
                    TestName: '$eq null',
                    Params: '/query',
                    Body: { find: { shipping_id: { $eq: null } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null'),
                },
                {
                    No: 4475,
                    Id: '3',
                    TestName: '$ne null : the rows with a value',
                    Params: '/query',
                    Body: { find: { shipping_id: { $ne: null } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id != null'),
                },
                {
                    No: 4476,
                    Id: '4',
                    TestName: '$exists true',
                    Params: '/query',
                    Body: { find: { shipping_id: { $exists: true } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id != null'),
                },
                {
                    No: 4477,
                    Id: '5',
                    TestName: '$exists false, next to another operator of another column',
                    Params: '/query',
                    Body: { find: { shipping_id: { $exists: false }, customer_id: { $gt: 0 } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null'),
                },
                {
                    No: 4478,
                    Id: '6',
                    TestName: 'null among the values of $in',
                    Params: '/query',
                    Body: { find: { shipping_id: { $in: [1, null] } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id === 1 || r.shipping_id == null'),
                },
                {
                    No: 4479,
                    Id: '7',
                    TestName: 'null among the values of $nin',
                    Params: '/query',
                    Body: { find: { shipping_id: { $nin: [1, null] } } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id != null && r.shipping_id !== 1'),
                },
                {
                    No: 4480,
                    Id: '8',
                    TestName: 'null in an $or, next to a $nor',
                    Params: '/query',
                    Body: { find: { $or: [{ shipping_id: null }, { shipping_id: { $gt: 2 } }], $nor: [{ customer_id: { $in: [7, 8] } }] } },
                    StatusCode: 200,
                    Validate: findsCustomers('(r.shipping_id == null || r.shipping_id > 2) && ![7, 8].includes(r.customer_id)'),
                },
                {
                    No: 4481,
                    Id: '9',
                    TestName: '$nor of null and a comparison',
                    Params: '/query',
                    Body: { find: { $nor: [{ shipping_id: null }, { shipping_id: { $lt: 3 } }] } },
                    StatusCode: 200,
                    Validate: findsCustomers('!(r.shipping_id == null || r.shipping_id < 3)'),
                },
                {
                    No: 4482,
                    Id: '10',
                    TestName: 'A row without a value and $ne : MongoDB finds it, for SQL a comparison with NULL is not true',
                    Params: '/query',
                    Body: { find: { shipping_id: { $ne: 1 } } },
                    StatusCode: 200,
                    Validate: negates('r.shipping_id !== 1'),
                },
                {
                    No: 4483,
                    Id: '10a',
                    TestName: 'A row without a value and $not',
                    Params: '/query',
                    Body: { find: { shipping_id: { $not: { $gt: 2 } } } },
                    StatusCode: 200,
                    Validate: negates('!(r.shipping_id > 2)'),
                },
                {
                    No: 4484,
                    Id: '10b',
                    TestName: 'A row without a value and $nor, $nin',
                    Params: '/query',
                    Body: { find: { $nor: [{ shipping_id: { $in: [3, 4] } }], shipping_id: { $nin: [1] } } },
                    StatusCode: 200,
                    Validate: negates('![3, 4].includes(r.shipping_id) && r.shipping_id !== 1'),
                },
                {
                    No: 4485,
                    Id: '11',
                    TestName: 'The same for $not : ask for the rows without a value with $or',
                    Params: '/query',
                    Body: { find: { $or: [{ shipping_id: { $not: { $gt: 2 } } }, { shipping_id: null }] } },
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null || !(r.shipping_id > 2)'),
                },
                {
                    No: 4486,
                    Id: '12',
                    TestName: '$isNull of the SQL instances',
                    Params: '/query',
                    Body: { find: { shipping_id: { $isNull: true } } },
                    // language=JavaScript
                    PreHook: `if (tab.tabSettings.ins === 'mongodb') body.find = { shipping_id: null };`,
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null'),
                },
                {
                    No: 4487,
                    Id: '13',
                    TestName: 'Count the rows without a value',
                    Params: '/count',
                    Body: { find: { shipping_id: null } },
                    StatusCode: 200,
                    // language=JavaScript
                    Validate: `
                        const everything = (await ST.ML.m.TestUtils.hitAPIForTestingOnly(test, 'post', testGlobals.token, testGlobals.urlBase + '/query', {}, { find: {}, limit: 5000 })).resp.data;
                        const wanted = everything.filter((r) => r.shipping_id == null).length;
                        expect(wanted).gt(0);
                        expect(Number(resp.data)).eql(wanted);
                    `,
                },
                {
                    No: 4488,
                    Id: '14',
                    TestName: 'The generated API : null, $ne null and $in with null',
                    Params: '/query',
                    Body: { find: { $or: [{ shipping_id: null }, { shipping_id: { $in: [2, null] } }], customer_id: { $ne: null } } },
                    PreHook: GEN,
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null || r.shipping_id === 2'),
                },
                {
                    No: 4489,
                    Id: '15',
                    TestName: 'null and $exists as query params of get all',
                    Method: 'get',
                    QueryParamsStr: 'find={$or:[{shipping_id:null},{shipping_id:{$exists:true,$gt:3}}]}&limit=5000',
                    StatusCode: 200,
                    Validate: findsCustomers('r.shipping_id == null || r.shipping_id > 3'),
                },
            ],
        },
        {
            id: 'REGEX',
            tabSettings: {
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 4490,
                    Id: '1',
                    TestName: '$regex : a regular expression on every database',
                    Params: '/query',
                    Body: { find: { name: { $regex: '^Mariam' } } },
                    StatusCode: 200,
                    Validate: finds('/^Mariam/.test(r.name)'),
                },
                {
                    No: 4491,
                    Id: '2',
                    TestName: '$regex with $options i',
                    Params: '/query',
                    Body: { find: { name: { $regex: '^mariam', $options: 'i' } } },
                    StatusCode: 200,
                    Validate: finds('/^mariam/i.test(r.name)'),
                },
                {
                    No: 4492,
                    Id: '3',
                    TestName: '$regex which ends the text',
                    Params: '/query',
                    Body: { find: { name: { $regex: 'lyn$' } } },
                    StatusCode: 200,
                    Validate: finds('/lyn$/.test(r.name)'),
                },
                {
                    No: 4493,
                    Id: '4',
                    TestName: '$regex with any text in the middle, and one character of a list',
                    Params: '/query',
                    Body: { find: { $or: [{ name: { $regex: '^Ka.*n$' } }, { name: { $regex: '^[A-C]' } }] } },
                    StatusCode: 200,
                    Validate: finds('/^Ka.*n$/.test(r.name) || /^[A-C]/.test(r.name)'),
                },
                {
                    No: 4495,
                    Id: '6',
                    TestName: '$not of a regular expression',
                    Params: '/query',
                    Body: { find: { name: { $not: { $regex: '^Mariam' } } } },
                    StatusCode: 200,
                    Validate: finds('!/^Mariam/.test(r.name)'),
                },
                {
                    No: 4496,
                    Id: '7',
                    TestName: '$regex next to another operator of its column, in $or and in $nor',
                    Params: '/query',
                    Body: { find: { $or: [{ name: { $regex: '^Ka', $ne: 'Katlyn' } }, { $nor: [{ name: { $regex: 'n$' } }, { status: 0 }] }] } },
                    StatusCode: 200,
                    Validate: finds(`(/^Ka/.test(r.name) && r.name !== 'Katlyn') || !(/n$/.test(r.name) || !r.status)`),
                },
                {
                    No: 4497,
                    Id: '8',
                    TestName: 'A regular expression as a query param of get all',
                    Method: 'get',
                    QueryParamsStr: 'name=/^Mariam/&limit=5000',
                    StatusCode: 200,
                    Validate: finds('/^Mariam/.test(r.name)'),
                },
                {
                    No: 4498,
                    Id: '9',
                    TestName: 'A regular expression with a flag as a query param, next to another column',
                    Method: 'get',
                    QueryParamsStr: 'name=/^mariam/i&owner_id>=2&limit=5000',
                    StatusCode: 200,
                    Validate: finds('/^mariam/i.test(r.name) && r.owner_id >= 2'),
                },
                {
                    No: 4499,
                    Id: '10',
                    TestName: 'The generated API : $regex with $options, and $like on every database',
                    Params: '/query',
                    Body: { find: { $or: [{ name: { $regex: '^kat', $options: 'i' } }, { name: { $like: '%ria%' } }] } },
                    PreHook: GEN,
                    StatusCode: 200,
                    Validate: finds('/^kat/i.test(r.name) || /ria/.test(r.name)'),
                },
            ],
        },
        {
            id: 'OTHER_OPERATORS',
            tabSettings: {
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 4500,
                    Id: '1',
                    TestName: '$mod : the remainder of a division',
                    Params: '/query',
                    Body: { find: { owner_id: { $mod: [3, 1] } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id % 3 === 1'),
                },
                {
                    No: 4501,
                    Id: '2',
                    TestName: '$mod with numbers written as texts, next to a comparison',
                    Params: '/query',
                    Body: { find: { owner_id: { $mod: ['2', '0'], $gt: '2' } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id % 2 === 0 && r.owner_id > 2'),
                },
                {
                    No: 4502,
                    Id: '3',
                    TestName: '$bitsAllSet with the positions of the bits',
                    Params: '/query',
                    Body: { find: { owner_id: { $bitsAllSet: [0, 1] } } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id & 3) === 3'),
                },
                {
                    No: 4503,
                    Id: '4',
                    TestName: '$bitsAnySet with the bits as a number',
                    Params: '/query',
                    Body: { find: { owner_id: { $bitsAnySet: 6 } } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id & 6) !== 0'),
                },
                {
                    No: 4504,
                    Id: '5',
                    TestName: '$bitsAllClear',
                    Params: '/query',
                    Body: { find: { owner_id: { $bitsAllClear: 6 } } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id & 6) === 0'),
                },
                {
                    No: 4505,
                    Id: '6',
                    TestName: '$bitsAnyClear',
                    Params: '/query',
                    Body: { find: { owner_id: { $bitsAnyClear: [0, 1] } } },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id & 3) !== 3'),
                },
                {
                    No: 4506,
                    Id: '7',
                    TestName: '$expr : a column compared with another one, with arithmetic',
                    Params: '/query',
                    Body: { find: { $expr: { $lt: [{ $multiply: ['$owner_id', 10000] }, '$price'] } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id * 10000 < r.price'),
                },
                {
                    No: 4507,
                    Id: '8',
                    TestName: '$expr with $and, $or and $not, next to a column and inside an $or',
                    Params: '/query',
                    Body: {
                        find: {
                            $or: [
                                { $expr: { $and: [{ $gte: ['$owner_id', 2] }, { $eq: [{ $mod: ['$id', 2] }, 0] }] }, status: 0 },
                                { $expr: { $not: [{ $or: [{ $lte: ['$price', 80000] }, { $ne: [{ $add: ['$owner_id', 1] }, 5] }] }] } },
                            ],
                        },
                    },
                    StatusCode: 200,
                    Validate: finds('(r.owner_id >= 2 && r.id % 2 === 0 && !r.status) || !(r.price <= 80000 || r.owner_id + 1 !== 5)'),
                },
                {
                    No: 4508,
                    Id: '9',
                    TestName: '$comment says nothing about the rows',
                    Params: '/query',
                    Body: { find: { $comment: 'the products of the first owner', owner_id: 1 } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id === 1'),
                },
                {
                    No: 4509,
                    Id: '10',
                    TestName: '$type is for MongoDB : no table answers it',
                    Params: '/query',
                    Body: { find: { name: { $type: 'string' }, owner_id: { $type: ['int', 'long', 'double'] }, limit: 5000 } },
                    // language=JavaScript
                    PreHook: `body = { find: { name: { $type: 'string' }, owner_id: { $type: ['int', 'long', 'double'] } }, limit: 5000 };`,
                    Validate: onlyMongodb('$type', finds('true', 'id', false)),
                },
                {
                    No: 4510,
                    Id: '11',
                    TestName: '$size, $all and $elemMatch are for MongoDB',
                    Params: '/query',
                    Body: { find: { name: { $size: 2 } } },
                    Validate: onlyMongodb('$size', 'expect(resp.data).eql([]);'),
                },
                {
                    No: 4511,
                    Id: '12',
                    TestName: '$all is for MongoDB',
                    Params: '/query',
                    Body: { find: { name: { $all: ['Era'] } } },
                    Validate: onlyMongodb('$all', finds(`r.name === 'Era'`)),
                },
                {
                    No: 4512,
                    Id: '13',
                    TestName: '$elemMatch is for MongoDB',
                    Params: '/query',
                    Body: { find: { name: { $elemMatch: { $eq: 'Era' } } } },
                    Validate: onlyMongodb('$elemMatch', 'expect(resp.data).eql([]);'),
                },
                {
                    No: 4513,
                    Id: '14',
                    TestName: '$jsonSchema is for MongoDB, which is handed it as it is',
                    Params: '/query',
                    Body: { find: { $jsonSchema: { required: ['name', 'owner_id'], properties: { owner_id: { bsonType: ['int', 'long', 'double'], maximum: 3 } } } } },
                    Validate: onlyMongodb('$jsonSchema', finds('r.owner_id <= 3')),
                },
                {
                    No: 4514,
                    Id: '15',
                    TestName: '$where is for MongoDB',
                    Params: '/query',
                    Body: { find: { $where: 'this.owner_id > 3', status: 1 } },
                    Validate: onlyMongodb('$where', finds('r.owner_id > 3 && !!r.status')),
                },
                {
                    No: 4515,
                    Id: '16',
                    TestName: '$text is for MongoDB (which asks for a text index)',
                    Params: '/query',
                    Body: { find: { $text: { $search: 'Mariam' } } },
                    Validate: onlyMongodb('$text', 'expect(resp.success).eql(false); expect(resp.errors[0].message).contains("text index");'),
                },
                {
                    No: 4516,
                    Id: '17',
                    TestName: 'The generated API : $mod, the bits, $expr and $comment',
                    Params: '/query',
                    Body: {
                        find: {
                            $comment: 'odd owners',
                            owner_id: { $mod: [2, 1], $bitsAnySet: [1, 2] },
                            $expr: { $lt: [{ $multiply: ['$owner_id', 10000] }, '$price'] },
                        },
                    },
                    PreHook: GEN,
                    StatusCode: 200,
                    Validate: finds('r.owner_id % 2 === 1 && (r.owner_id & 6) !== 0 && r.owner_id * 10000 < r.price'),
                },
            ],
        },
        {
            id: 'WHAT_A_FILTER_SAYS',
            tabSettings: {
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 6691,
                    Id: '1',
                    TestName: 'A text is a text, whatever it starts with : never a column, never SQL',
                    Params: '/query',
                    Body: { find: { $or: [{ name: '~~name' }, { name: { $eq: '__:name' } }, { name: { $in: ['~~name', '@name'] } }, { owner_id: 2 }] } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id === 2'),
                },
                {
                    No: 6692,
                    Id: '2',
                    TestName: '$expr compares two columns',
                    Params: '/query',
                    Body: { find: { $expr: { $gt: ['$id', '$owner_id'] } } },
                    StatusCode: 200,
                    Validate: finds('r.id > r.owner_id', 'id', false),
                },
                {
                    No: 6693,
                    Id: '3',
                    TestName: 'A division of whole numbers keeps what is behind the point',
                    Params: '/query',
                    Body: { find: { $expr: { $eq: [{ $divide: ['$owner_id', 2] }, 1.5] } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id === 3'),
                },
                {
                    No: 6694,
                    Id: '4',
                    TestName: 'A number a column of whole numbers can not hold is a number all the same',
                    Params: '/query',
                    Body: { find: { owner_id: { $gt: 1.5, $lt: 3000000000 }, $nor: [{ owner_id: 2.5 }] } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id > 1.5'),
                },
                {
                    No: 6695,
                    Id: '5',
                    TestName: '$mod does not count what is behind the point',
                    Params: '/query',
                    Body: { find: { owner_id: { $mod: [2.9, 1.2] } } },
                    StatusCode: 200,
                    Validate: finds('r.owner_id % 2 === 1'),
                },
                {
                    No: 6696,
                    Id: '6',
                    TestName: 'Behind a backslash % and _ of $like are themselves',
                    Params: '/query',
                    Body: { find: { $or: [{ name: { $like: '100\\%' } }, { name: { $like: '%\\_%' } }, { name: { $like: 'Era' } }] } },
                    StatusCode: 200,
                    Validate: finds(`r.name === '100%' || r.name.includes('_') || r.name.toLowerCase() === 'era'`),
                },
                {
                    No: 6697,
                    Id: '7',
                    TestName: '$or without a condition finds no row of a table : MongoDB refuses it',
                    Params: '/query',
                    Body: { find: { $or: [] } },
                    Validate: `
                        if (tab.tabSettings.ins === 'mongodb') expect(resp.success).eql(false);
                        else {
                            expect(resp.errors || []).eql([]);
                            expect(resp.data).eql([]);
                        }
                    `,
                },
                {
                    No: 6698,
                    Id: '8',
                    TestName: '$and and $nor without a condition leave the rows of a table alone : MongoDB refuses them',
                    Params: '/query',
                    Body: { find: { owner_id: 2, $and: [], $nor: [] } },
                    Validate: `
                        if (tab.tabSettings.ins === 'mongodb') expect(resp.success).eql(false);
                        else { ${finds('r.owner_id === 2')} }
                    `,
                },
                {
                    No: 6699,
                    Id: '9',
                    TestName: 'A column without a condition is refused, in words : MongoDB looks for an empty object',
                    Params: '/query',
                    Body: { find: { owner_id: {} } },
                    // language=JavaScript
                    PreHook: GEN,
                    Validate: `
                        if (tab.tabSettings.ins === 'mongodb') expect(resp.data).eql([]);
                        else {
                            expect(resp.statusCode).eql(400);
                            expect(resp.errors[0].message).contains('owner_id');
                        }
                    `,
                },
                {
                    No: 6700,
                    Id: '10',
                    TestName: 'Nothing is removed by a filter which says nothing',
                    Params: '/query/delete',
                    Body: { find: { $and: [{}] } },
                    StatusCode: 500,
                    Success: false,
                    Validate: `expect(resp.errors[0].message).contains("Please provide 'find' property");`,
                },
                {
                    No: 6701,
                    Id: '11',
                    TestName: 'Count : nothing found is 0, with the operators which are for a query alone too',
                    Params: '/count',
                    Body: { find: { owner_id: { $in: [] } } },
                    StatusCode: 200,
                    Validate: 'expect(resp.data).eql(0);',
                },
            ],
        },
        {
            id: 'FROM_CODE',
            tabSettings: {
                ins: 'mongodb',
                col: 'products',
                method: 'post',
            },
            tests: [
                {
                    No: 4517,
                    Id: '1',
                    TestName: 'Save a custom API which filters with g.sys.db.query',
                    Url: '/sites/functions',
                    Body: {
                        apiDocs: '',
                        functionBasicInfo: `
                            import * as T from 'types';
                            let main: T.ICustomApiSettingsTypes = {
                                name: 'findOperators',
                                label: 'findOperators',
                                path: '/findOperators',
                                enableCaching: false,
                                requestMethod: T.ERequestMethod.POST,
                                apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
                                authProviders: [],
                            };module.exports = main;`,
                        functionCode: `
                            import * as T from 'types';
                            async function main(g: T.IAMGlobal) {
                                const out: any = {};
                                for (const instance of ['mongodb', 'mysql_8']) {
                                    const ids = async (find: any) => {
                                        const rows = await g.sys.db.query({ instance, database: 'inventory', collection: 'products', find, select: 'id', limit: 5000 });
                                        return rows.map((row: any) => row.id).sort((a: number, b: number) => a - b);
                                    };
                                    out[instance] = {
                                        everything: await g.sys.db.query({ instance, database: 'inventory', collection: 'products', find: {}, limit: 5000 }),
                                        nor: await ids({ $nor: [{ owner_id: 1 }, { price: { $gt: 50000 } }] }),
                                        range: await ids({ owner_id: { $gte: 2, $lte: 5 } }),
                                        notGreater: await ids({ price: { $not: { $gt: 42187 } } }),
                                        regex: await ids({ name: /^mariam/i }),
                                        regexOperator: await ids({ name: { $regex: /lyn$/ } }),
                                        notRegex: await ids({ name: { $not: /^Mariam/ } }),
                                        orWithNothing: await ids({ $or: [{ owner_id: { $in: [] } }, { owner_id: 2 }] }),
                                        expression: await ids({ $expr: { $lt: [{ $multiply: ['$owner_id', 10000] }, '$price'] } }),
                                    };
                                }
                                out.mongodb.regexInList = await g.sys.db.query({ instance: 'mongodb', database: 'inventory', collection: 'products', find: { name: { $in: [/^Mariam/, 'Era'] } }, select: 'id', limit: 5000 });
                                return out;
                            };
                            module.exports = main;`,
                    },
                    StatusCode: 200,
                    Success: true,
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // language=JavaScript
                    Validate: `expect(resp.data.path).eql("/findOperators");`,
                },
                {
                    No: 4518,
                    Id: '2',
                    TestName: 'Code filters with the same operators, with regular expressions as its language writes them',
                    Url: '/custom-api/$admin_path/findOperators',
                    StatusCode: 200,
                    Success: true,
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`,
                    // language=JavaScript
                    Validate: `
                        for (const instance of ['mongodb', 'mysql_8']) {
                            const of = resp.data[instance];
                            const ids = (matches) => of.everything.filter(matches).map((r) => r.id).sort((a, b) => a - b);
                            expect(of.everything.length).gt(5);
                            expect(of.nor, instance + ' $nor').eql(ids((r) => !(r.owner_id === 1 || r.price > 50000)));
                            expect(of.range, instance + ' two operators').eql(ids((r) => r.owner_id >= 2 && r.owner_id <= 5));
                            expect(of.notGreater, instance + ' $not').eql(ids((r) => !(r.price > 42187)));
                            expect(of.regex, instance + ' a regular expression').eql(ids((r) => /^mariam/i.test(r.name)));
                            expect(of.regex.length).gt(0);
                            expect(of.regexOperator, instance + ' $regex').eql(ids((r) => /lyn$/.test(r.name)));
                            expect(of.notRegex, instance + ' $not of a regular expression').eql(ids((r) => !/^Mariam/.test(r.name)));
                            expect(of.orWithNothing, instance + ' $or').eql(ids((r) => r.owner_id === 2));
                            expect(of.expression, instance + ' $expr').eql(ids((r) => r.owner_id * 10000 < r.price));
                        }
                        const everything = resp.data.mongodb.everything;
                        expect(resp.data.mongodb.regexInList.map((r) => r.id).sort((a, b) => a - b))
                            .eql(everything.filter((r) => /^Mariam/.test(r.name) || r.name === 'Era').map((r) => r.id).sort((a, b) => a - b));
                    `,
                },
            ],
        },
    ],
};

export default data;
