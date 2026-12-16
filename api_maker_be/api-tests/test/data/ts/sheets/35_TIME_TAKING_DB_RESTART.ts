import { ISheetFileFormat, ISheetFileTab } from '../../../interfaces/ISheetFileFormat';

/**
 * A database server which goes away and comes back (ticket 239), against real servers : every kind of database has a
 * server of its own for this sheet, a docker container (test/Utils/DbRestartTestUtils.ts), which it stops and starts. The
 * databases everything else on the machine uses are not touched.
 *
 * - While the server is down an API answers an error which says what went wrong, and never a password. It does not wait
 *   for the server : its answer comes.
 * - Once the server is back, the connections the pool of the instance held were cut : the APIs work again by themselves,
 *   without a save or a restart of anything.
 *
 * The last tab is ticket 405 : a scheduler which runs past its timeout takes the sandbox down with it, and the APIs of the
 * account are answered all the while.
 */

// language=JavaScript
const U = `const U = ST.ML.m.DbRestartTestUtils;`;
// language=JavaScript
const SET_USER = `body.user = ST.g.adminUser._id.toString();`;
// language=JavaScript
const ADMIN_PATH = `finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`;

/** The body of POST /sites/functions. */
const customApiOf = (name: string, path: string, code: string) => ({
    functionBasicInfo: `import * as T from 'types';\nlet main: T.ICustomApiSettingsTypes = {\n    name: '${name}',\n    label: '${name}',\n    path: '${path}',\n    enableCaching: false,\n    requestMethod: T.ERequestMethod.POST,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n};\nmodule.exports = main;`,
    functionCode: `import * as T from 'types';\n\nasync function main(g: T.IAMGlobal) {\n${code}\n}\nmodule.exports = main;`,
    apiDocs: '',
    user: '',
});

const READ = `    const { instanceName, table } = g.req.body;
    return await g.sys.db.getAll({ instance: instanceName, database: 'inventory', collection: table, sort: 'city_id' });`;

/** The read of the table until it works : what an application which waits for its database does. */
const WAIT = `    const { instanceName, table } = g.req.body;
    for (let tries = 1; tries <= 120; tries++) {
        try {
            const rows = await g.sys.db.getAll({ instance: instanceName, database: 'inventory', collection: table });
            return { rows: rows.length, tries };
        } catch (e) {
            await new Promise(resolve => setTimeout(resolve, 1000));
        }
    }
    throw new Error('the database did not come back');`;

/** The rows of an answer of the table, in the order of the ids. */
const THE_CITIES = `expect(resp.data.map(o => o.city_name)).eql(['Ahmedabad', 'Surat']);`;

/** What an API says while the server is down : an error of its own, and nothing of the connection string. */
const SAYS_WHAT_WENT_WRONG = `
    expect(resp.errors.length).gte(1);
    expect(resp.errors[0].message).to.be.a('string').and.not.empty;
    expect(JSON.stringify(resp)).not.to.contain(ST.ML.m.DbRestartTestUtils.password);
`;

/** The tab of a kind of database : its server started, stopped and started again, each time through the APIs. */
const tabOf = (kind: string, ins: string, label: string, first: number): ISheetFileTab => {
    const instance = `restart_${kind}`;
    // The body of the custom APIs : the instance and the table of the kind.
    const callBody = `body.instanceName = '${instance}'; body.table = ST.ML.m.DbRestartTestUtils.servers['${kind}'].table;`;
    // language=JavaScript
    const tableUrl = `finalUrl = \`http://127.0.0.1:\${S.am.port}/api\${ST.ML.m.DbRestartTestUtils.tableUrl('${kind}')}\`;`;

    return {
        id: `${kind.toUpperCase()}_RESTART`,
        tabSettings: {
            ins,
            col: 'customers',
            method: 'post',
        },
        tests: [
            {
                TestName: `${label} : a server of its own, stopped and started while the APIs are called`,
            },
            {
                No: first + 0,
                Id: '1',
                TestName: `Start a ${label} server with its data, and make the instance ${instance} on it`,
                Url: '/sites/instances',
                Method: 'post',
                Body: [],
                StatusCode: 200,
                Success: true,
                // @formatter:off
                // language=JavaScript
                PreHook: `
                    ${U}
                    await U.startFresh('${kind}');
                    body = [U.instanceBody('${kind}')];
                `,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                PostHook: `this.temp['restart_instance_${kind}'] = resp.data[0];`,
                // @formatter:on
            },
            {
                No: first + 1,
                Id: '2',
                TestName: `Make the schema of its table : the API of the table reads its rows, a connection of the pool is open now`,
                Method: 'get',
                StatusCode: 200,
                Success: true,
                QueryParams: {
                    sort: 'city_id',
                },
                // @formatter:off
                // language=JavaScript
                PreHook: `
                    ${U}
                    await ST.ML.m.TestUtils.generateSchemaAndSaveOrUpdate(ST.g.adminUser, this.temp['restart_instance_${kind}'], U.database, U.servers['${kind}'].table, [], []);
                    ${tableUrl}
                `,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: THE_CITIES,
                // @formatter:on
            },
            {
                No: first + 2,
                Id: '3',
                TestName: 'A custom API reads the same table',
                Url: '/custom-api/$admin_path/db-restart-read',
                StatusCode: 200,
                Success: true,
                // @formatter:off
                // language=JavaScript
                PreHook: `${ADMIN_PATH} ${callBody}`,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: THE_CITIES,
                // @formatter:on
            },
            {
                No: first + 3,
                Id: '4',
                TestName: 'The server goes away : the API of the table says what went wrong',
                Method: 'get',
                StatusCode: 500,
                Success: false,
                // @formatter:off
                // language=JavaScript
                PreHook: `
                    ${U}
                    await U.stop('${kind}');
                    ${tableUrl}
                `,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: SAYS_WHAT_WENT_WRONG,
                // @formatter:on
            },
            {
                No: first + 4,
                Id: '5',
                TestName: 'While it is away, a custom API says what went wrong too',
                Url: '/custom-api/$admin_path/db-restart-read',
                StatusCode: 500,
                Success: false,
                // @formatter:off
                // language=JavaScript
                PreHook: `${ADMIN_PATH} ${callBody}`,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: SAYS_WHAT_WENT_WRONG,
                // @formatter:on
            },
            {
                No: first + 5,
                Id: '6',
                TestName: 'The server comes back : a custom API which waits for it finds it',
                Url: '/custom-api/$admin_path/db-restart-wait',
                StatusCode: 200,
                Success: true,
                // @formatter:off
                // language=JavaScript
                PreHook: `
                    ${U}
                    await U.start('${kind}');
                    ${ADMIN_PATH} ${callBody}
                `,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: `expect(resp.data.rows).eql(2);`,
                // @formatter:on
            },
            {
                No: first + 6,
                Id: '7',
                TestName: 'The API of the table works again by itself, its rows are there',
                Method: 'get',
                StatusCode: 200,
                Success: true,
                QueryParams: {
                    sort: 'city_id',
                },
                // @formatter:off
                // language=JavaScript
                PreHook: tableUrl,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: THE_CITIES,
                // @formatter:on
            },
            {
                No: first + 7,
                Id: '8',
                TestName: 'So does the custom API',
                Url: '/custom-api/$admin_path/db-restart-read',
                StatusCode: 200,
                Success: true,
                // @formatter:off
                // language=JavaScript
                PreHook: `${ADMIN_PATH} ${callBody}`,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                Validate: THE_CITIES,
                // @formatter:on
            },
            {
                No: first + 8,
                Id: '9',
                TestName: `Remove the instance and the server of ${label}`,
                Url: '/sites/instances/$id',
                Method: 'delete',
                StatusCode: 200,
                Success: true,
                // @formatter:off
                // language=JavaScript
                PreHook: `finalUrl = finalUrl.replace('$id', this.temp['restart_instance_${kind}']._id);`,
                // @formatter:on
                // @formatter:off
                // language=JavaScript
                PostHook: `await ST.ML.m.DbRestartTestUtils.removeContainers('${kind}');`,
                // @formatter:on
            },
        ],
    };
};

const data: ISheetFileFormat = {
    name: 'TIME TAKING DB RESTART',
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
                    TestName: 'For ticket 239 : the custom APIs every tab calls',
                },
                {
                    No: 5687,
                    Id: '1',
                    TestName: 'The default secret names the servers of the sheet, and a custom API reads a table',
                    Url: '/sites/functions',
                    Body: customApiOf('dbRestartRead', '/db-restart-read', READ),
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        await ST.ML.m.DbRestartTestUtils.setUp();
                        ${SET_USER}
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_restart_read'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5688,
                    Id: '2',
                    TestName: 'A custom API which waits until the table can be read',
                    Url: '/sites/functions',
                    Body: customApiOf('dbRestartWait', '/db-restart-wait', WAIT),
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: SET_USER,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_restart_wait'] = resp.data._id;`,
                    // @formatter:on
                },
            ],
        },
        tabOf('mongo', 'mongodb', 'MongoDB', 5698),
        tabOf('mysql', 'mysql_8', 'MySQL', 5707),
        tabOf('mariadb', 'mariadb', 'MariaDB', 5716),
        tabOf('pg', 'postgresql', 'PostgreSQL', 5725),
        {
            id: 'SCHEDULER_TIMEOUT',
            tabSettings: {
                col: 'customers',
                method: 'post',
            },
            tests: [
                {
                    TestName: 'For ticket 405 : a scheduler which runs past its timeout, while the APIs of the account are called',
                },
                {
                    No: 5689,
                    Id: '1',
                    TestName: 'A custom API which answers at once',
                    Url: '/sites/functions',
                    Body: customApiOf('dbRestartPing', '/db-restart-ping', `    return { pong: true };`),
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: SET_USER,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_restart_ping'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5690,
                    Id: '2',
                    TestName: 'A scheduler every 20 seconds : its code takes 5 minutes, its timeout is a minute',
                    Url: '/sites/schedulers',
                    Body: {
                        name: 'dbRestartSlowScheduler',
                        label: 'dbRestartSlowScheduler',
                        schedulerTimeoutInMinutes: 1,
                        isActive: true,
                        user: '',
                        intervalArr: [
                            {
                                timeZone: 'Asia/Calcutta',
                                timeInterval: '*/20 * * * * *',
                                customInterval: null,
                                active: true,
                            },
                        ],
                        schedulerCode: `import * as T from 'types';\nasync function main(g: T.IAMGlobal) {\n    await new Promise(resolve => setTimeout(resolve, 5 * 60 * 1000));\n    return { hello: 'world' };\n}\nmodule.exports = main;`,
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: SET_USER,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['db_restart_scheduler'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 5691,
                    Id: '3',
                    TestName: 'SLEEP 25000',
                },
                {
                    No: 5692,
                    Id: '4',
                    TestName: 'While its run waits, the API is answered',
                    Url: '/custom-api/$admin_path/db-restart-ping',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: ADMIN_PATH,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.pong).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5693,
                    Id: '5',
                    TestName: 'SLEEP 70000',
                },
                {
                    No: 5694,
                    Id: '6',
                    TestName: 'Its runs ended by the timeout are told : the panel reads them',
                    Url: '/sites/schedulers/run-info',
                    Body: {
                        schedulerId: '',
                    },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.schedulerId = this.temp['db_restart_scheduler'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.recentRuns.length).gte(1);
                        expect(resp.data.recentRuns.some(run => run.success === false && /didn't respond in 60000ms/.test(run.errorMessage))).eql(true);
                    `,
                    // @formatter:on
                },
                {
                    No: 5695,
                    Id: '7',
                    TestName: 'Its sandbox was replaced meanwhile : the API is answered',
                    Url: '/custom-api/$admin_path/db-restart-ping',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: ADMIN_PATH,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.pong).eql(true);`,
                    // @formatter:on
                },
                {
                    No: 5696,
                    Id: '8',
                    TestName: 'Remove the scheduler',
                    Url: '/sites/schedulers/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['db_restart_scheduler']);`,
                    // @formatter:on
                },
                {
                    No: 5697,
                    Id: '9',
                    TestName: 'Remove the custom APIs of the sheet, and its servers ; the default secret is what it was',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['db_restart_ping']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        const remove = id => ST.ML.m.TestUtils.commonSitesApiServiceCall('DELETE', \`http://127.0.0.1:\${S.am.port}/api/sites/functions/\${id}\`, undefined, undefined, undefined, undefined, undefined, undefined, false, true);
                        await remove(this.temp['db_restart_read']);
                        await remove(this.temp['db_restart_wait']);
                        await ST.ML.m.DbRestartTestUtils.cleanUp();
                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
