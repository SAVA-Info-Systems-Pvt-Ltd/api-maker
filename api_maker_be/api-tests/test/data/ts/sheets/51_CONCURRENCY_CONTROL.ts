import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

/**
 * Concurrency control of a table : a column of its schema marked `isConcurrencyControlField` says which version of a
 * row somebody read. An update by id or a replace by id is only taken with the version the row has now ; the schema
 * gives the row a new version at every save. Calls from the code of the account skip the check unless they ask for it.
 *
 * The table is `occ_tickets` of the database `occ_tests` of MongoDB, made by the sheet and removed at its end. The
 * bodies are in test/data/ts/Body10.ts.
 */
const MISMATCH = "Concurrency version mismatch in 'version'. This row/document is already updated.";

const data: ISheetFileFormat = {
    name: 'CONCURRENCY_CONTROL',
    settings: {
        ins: ['mongodb'],
        db: 'occ_tests',
    },
    tabs: [
        {
            id: 'COMMON',
            tabSettings: {
                col: 'occ_tickets',
                method: 'post',
            },
            tests: [
                {
                    No: 3608,
                    Id: '1',
                    TestName: 'Save the schema of the tickets : its version column is the one of the concurrency control',
                    Url: '/sites/schemas',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body10').default.ticketsWithAVersion();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.calculated.concurrencyControlField).eql('version');`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_schema_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3609,
                    Id: '2',
                    TestName: 'A ticket is saved : the schema gives it its first version',
                    Params: '/save-single-or-multiple',
                    Body: { title: 'Printer is out of paper', priority: 1 },
                    StatusCode: 201,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.title).eql('Printer is out of paper');
                        expect(resp.data.version).gt(0);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['occ_id'] = resp.data._id;
                        this.temp['occ_version'] = resp.data.version;
                    `,
                    // @formatter:on
                },
                {
                    No: 3610,
                    Id: '3',
                    TestName: 'An update by id without the version is refused : nothing is written',
                    Params: '/update-by-id/$id',
                    Method: 'put',
                    Body: { priority: 2 },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0]).eql({ type: 'invalidValue', field: 'version', message: ${JSON.stringify(MISMATCH)}, code: 400 });`,
                    // @formatter:on
                },
                {
                    No: 3611,
                    Id: '4',
                    TestName: 'With the version the row was read with, the update is taken and the row gets a new version',
                    Params: '/update-by-id/$id',
                    Method: 'put',
                    Body: { priority: 2 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['occ_id']);
                        body.version = this.temp['occ_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.priority).eql(2);
                        expect(resp.data.version).gt(0);
                        expect(resp.data.version).not.eql(this.temp['occ_version']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `
                        this.temp['occ_old_version'] = this.temp['occ_version'];
                        this.temp['occ_version'] = resp.data.version;
                    `,
                    // @formatter:on
                },
                {
                    No: 3612,
                    Id: '5',
                    TestName: 'Somebody who still holds the version of before is refused : nothing is overwritten silently',
                    Params: '/update-by-id/$id',
                    Method: 'put',
                    Body: { priority: 4 },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['occ_id']);
                        body.version = this.temp['occ_old_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).eql('version');
                        expect(resp.errors[0].message).eql(${JSON.stringify(MISMATCH)});
                    `,
                    // @formatter:on
                },
                {
                    No: 3613,
                    Id: '6',
                    TestName: 'The row is as the update which was taken left it',
                    Params: '/get-by-id/$id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.priority).eql(2);
                        expect(resp.data.version).eql(this.temp['occ_version']);
                    `,
                    // @formatter:on
                },
                {
                    No: 3614,
                    Id: '7',
                    TestName: 'A version written as a text is not the version of the row : the values are compared as they are',
                    Params: '/update-by-id/$id',
                    Method: 'put',
                    Body: { priority: 4 },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['occ_id']);
                        body.version = String(this.temp['occ_version']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql(${JSON.stringify(MISMATCH)});`,
                    // @formatter:on
                },
                {
                    No: 3615,
                    Id: '8',
                    TestName: 'A replace by id is checked the same way : refused with the version of before',
                    Params: '/replace-by-id/$id',
                    Method: 'put',
                    Body: { title: 'Printer is fixed', priority: 5 },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['occ_id']);
                        body.version = this.temp['occ_old_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.errors[0].message).eql(${JSON.stringify(MISMATCH)});`,
                    // @formatter:on
                },
                {
                    No: 3616,
                    Id: '9',
                    TestName: 'A replace by id with the version of the row is taken',
                    Params: '/replace-by-id/$id',
                    Method: 'put',
                    Body: { title: 'Printer is fixed', priority: 5 },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$id', this.temp['occ_id']);
                        body.version = this.temp['occ_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.title).eql('Printer is fixed');
                        expect(resp.data.version).not.eql(this.temp['occ_version']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_version'] = resp.data.version;`,
                    // @formatter:on
                },
                {
                    No: 3617,
                    Id: '10',
                    TestName: 'An update of many rows asks for no version',
                    Params: '/update-many',
                    Method: 'put',
                    Body: { find: { title: 'Printer is fixed' }, updateData: { priority: 3 } },
                    StatusCode: 200,
                    Success: true,
                },
                {
                    No: 3618,
                    Id: '10.1',
                    TestName: 'The rows an update of many rows changed got a new version from the schema, like at any save',
                    Params: '/get-by-id/$id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.priority).eql(3);
                        expect(resp.data.version).gt(0);
                        expect(resp.data.version).not.eql(this.temp['occ_version']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_version'] = resp.data.version;`,
                    // @formatter:on
                },
                {
                    No: 3619,
                    Id: '11',
                    TestName: 'A master save of a row which is there is an update of it : refused without its version',
                    Params: '/master-save',
                    Body: { priority: 4 },
                    StatusCode: 400,
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body._id = this.temp['occ_id'];`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.errors[0].field).eql('version');
                        expect(resp.errors[0].message).eql(${JSON.stringify(MISMATCH)});
                    `,
                    // @formatter:on
                },
                {
                    No: 3620,
                    Id: '12',
                    TestName: 'A master save with the version of the row is taken, and the row gets a new version',
                    Params: '/master-save',
                    Body: { priority: 4 },
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        body._id = this.temp['occ_id'];
                        body.version = this.temp['occ_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.priority).eql(4);
                        expect(resp.data.version).not.eql(this.temp['occ_version']);
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_version'] = resp.data.version;`,
                    // @formatter:on
                },
                {
                    No: 3621,
                    Id: '13',
                    TestName: 'A master save without a key inserts a row : there is no version to check',
                    Params: '/master-save',
                    Body: { title: 'Scanner is offline', priority: 2 },
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(resp.data.title).eql('Scanner is offline');
                        expect(resp.data.version).gt(0);
                        expect(String(resp.data._id)).not.eql(String(this.temp['occ_id']));
                    `,
                    // @formatter:on
                },
                {
                    No: 3622,
                    Id: '20',
                    TestName: 'Save a custom API which changes a ticket from code',
                    Url: '/sites/functions',
                    // @formatter:off
                    // language=JavaScript
                    Body: `require('../data/ts/Body10').default.updateTicketFromCode();`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `body.user = ST.g.adminUser._id.toString();`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_api_id'] = resp.data._id;`,
                    // @formatter:on
                },
                {
                    No: 3623,
                    Id: '21',
                    TestName: 'From code an update by id skips the check of the version : the code of the account decides',
                    Url: '/custom-api/$admin_path/occ_update',
                    Body: { updateData: { priority: 1 } },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.id = this.temp['occ_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.priority).eql(1);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    PostHook: `this.temp['occ_version'] = resp.data.version;`,
                    // @formatter:on
                },
                {
                    No: 3624,
                    Id: '22',
                    TestName: 'From code with skipConcurrencyControl false the version is checked : none sent, the update is refused',
                    Url: '/custom-api/$admin_path/occ_update',
                    Body: { updateData: { priority: 5 }, checked: true },
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.id = this.temp['occ_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.errors)).contains('Concurrency version mismatch');`,
                    // @formatter:on
                },
                {
                    No: 3625,
                    Id: '23',
                    TestName: 'From code with skipConcurrencyControl false and the version of the row the update is taken',
                    Url: '/custom-api/$admin_path/occ_update',
                    Body: { updateData: { priority: 5 }, checked: true },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.id = this.temp['occ_id'];
                        body.updateData.version = this.temp['occ_version'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.priority).eql(5);`,
                    // @formatter:on
                },
                {
                    No: 3626,
                    Id: '24',
                    TestName: 'From code a master save changes the row whatever its version is',
                    Url: '/custom-api/$admin_path/occ_update',
                    Body: { updateData: { priority: 2 }, master: true },
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.id = this.temp['occ_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `
                        expect(String(resp.data._id)).eql(String(this.temp['occ_id']));
                        expect(resp.data.priority).eql(2);
                    `,
                    // @formatter:on
                },
                {
                    No: 3627,
                    Id: '25',
                    TestName: 'From code a master save which asks for the check is refused without the version of the row',
                    Url: '/custom-api/$admin_path/occ_update',
                    Body: { updateData: { priority: 3 }, master: true, checked: true },
                    Success: false,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.id = this.temp['occ_id'];
                    `,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(JSON.stringify(resp.errors)).contains('Concurrency version mismatch');`,
                    // @formatter:on
                },
                {
                    No: 3628,
                    Id: '26',
                    TestName: 'The row is as the last change which was taken left it',
                    Params: '/get-by-id/$id',
                    Method: 'get',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_id']);`,
                    // @formatter:on
                    // @formatter:off
                    // language=JavaScript
                    Validate: `expect(resp.data.priority).eql(2);`,
                    // @formatter:on
                },
                {
                    No: 3629,
                    Id: '30',
                    TestName: 'Remove the custom API again',
                    Url: '/sites/functions/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_api_id']);`,
                    // @formatter:on
                },
                {
                    No: 3630,
                    Id: '31',
                    TestName: 'Remove the schema of the tickets again',
                    Url: '/sites/schemas/$id',
                    Method: 'delete',
                    StatusCode: 200,
                    Success: true,
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `finalUrl = finalUrl.replace('$id', this.temp['occ_schema_id']);`,
                    // @formatter:on
                },
                {
                    No: 3631,
                    Id: '32',
                    TestName: 'Remove the database of the sheet',
                    Url: '/sites/instances/$admin_path/remove-database',
                    Body: { database: 'occ_tests' },
                    // @formatter:off
                    // language=JavaScript
                    PreHook: `
                        finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);
                        body.instanceName = ST.g.instances.mongodb.name;
                    `,
                    // @formatter:on
                },
            ],
        },
    ],
};

export default data;
