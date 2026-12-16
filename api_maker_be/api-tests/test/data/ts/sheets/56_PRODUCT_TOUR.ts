import { ISheetFileFormat } from '../../../interfaces/ISheetFileFormat';

/**
 * The product tour of the admin panel : what a person keeps of the tour, what is true of its account, and the sample
 * items of the account. The sheet signs in as the administrator of the tests first (`AuthorizationOfRow`) : the tour
 * answers for the person of the token.
 *
 * The clean start has no row here : every sheet shares this account, and the route removes the sample items other
 * sheets use. `crates/am-server/tests/product_tour.rs` proves it on accounts of its own. Tour data is only listed and
 * refused here, for the same reason : `crates/am-server/tests/tour_data.rs` makes it, uses it and removes it on every
 * kind of database.
 */

/** The pre hook of a route of the account, signed in. */
const PAGE_HOOK = `test.AuthorizationOfRow = this.temp['tour_jwt']; finalUrl = finalUrl.replace('$admin_path', ST.g.adminUser.apiPath);`;

const data: ISheetFileFormat = {
    name: 'PRODUCT_TOUR',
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
                    No: 6581,
                    Id: '1',
                    TestName: 'Sign in as the administrator of the tests : the tour answers for who asks',
                    Url: '/sites/users/login',
                    // @formatter:off
                    // language=JavaScript
                    Body: `({ email: S.resolveJson5(ST.json.test_admin_user).email, password: S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(S.resolveJson5(ST.json.test_admin_user).password, S.ML.m.GeneralUtils.getCommunicationSecretAM()), captcha: ST.accessToken })`,
                    // @formatter:on
                    StatusCode: 200,
                    Success: true,
                    Validate: `expect(resp.data.accessToken).to.be.a('string');`,
                    PostHook: `this.temp['tour_jwt'] = resp.data.accessToken;`,
                },
                {
                    No: 6582,
                    Id: '2',
                    TestName: 'The state of the person, without the facts of its account',
                    Url: '/sites/product-tour/$admin_path/state',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.data.productTour).to.be.an('object'); expect(resp.data).to.not.have.property('facts');`,
                },
                {
                    No: 6583,
                    Id: '3',
                    TestName: 'The state with the facts : what the account has, its own and the sample apart',
                    Url: '/sites/product-tour/$admin_path/state',
                    Body: { facts: true },
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `
                        const facts = resp.data.facts;
                        expect(facts.launchpad).to.be.a('boolean');
                        expect(facts.gitConnected).to.be.a('boolean');
                        expect(facts.sampleItems).to.be.a('number');
                        expect(facts.instances).to.be.an('array');
                        expect(facts.tables).to.be.an('array');
                        for (const kind of ['customApis', 'hooks', 'events', 'schedulers', 'webSocketEvents', 'utilityClasses', 'groups', 'apiUsers', 'authProviders', 'migrations', 'testCases', 'websites', 'securityReports', 'developers']) {
                            expect(facts.counts[kind], kind).to.have.keys(['own', 'sample']);
                        }
                        // Tables of the tour data are counted apart : they are no table of the person's own.
                        expect(facts.counts.tables).to.have.keys(['own', 'sample', 'tour']);
                        expect(facts.tourData).to.be.an('array');
                        for (const table of facts.tables) expect(table.tour, table.table).to.be.a('boolean');
                    `,
                },
                {
                    No: 6584,
                    Id: '4',
                    TestName: 'A save writes the keys it names, each on its own',
                    Url: '/sites/product-tour/$admin_path/save',
                    Body: { ask: false, current: 'first-call', goal: 'secure-api', steps: { 'sheet-step': 'DONE', 'sheet-skip': 'SKIPPED' }, pick: { instance: 'mongodb', database: 'inventory', table: 'customers' } },
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `
                        const tour = resp.data.productTour;
                        expect(tour.ask).eql(false);
                        expect(tour.current).eql('first-call');
                        expect(tour.goal).eql('secure-api');
                        expect(tour.steps['sheet-step']).eql('DONE');
                        expect(tour.steps['sheet-skip']).eql('SKIPPED');
                        expect(tour.pick).eql({ instance: 'mongodb', database: 'inventory', table: 'customers' });
                    `,
                },
                {
                    No: 6585,
                    Id: '5',
                    TestName: 'A key the tour does not know is refused, in words',
                    Url: '/sites/product-tour/$admin_path/save',
                    Body: { password: 'nope' },
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).eql("The tour has no key 'password'.");`,
                },
                {
                    No: 6586,
                    Id: '6',
                    TestName: 'A name of a step which could reach another field is refused',
                    Url: '/sites/product-tour/$admin_path/save',
                    Body: { steps: { 'a.b': 'DONE' } },
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).eql("'a.b' is no name of a step.");`,
                },
                {
                    No: 6587,
                    Id: '7',
                    TestName: 'A step is DONE, SKIPPED or OPEN',
                    Url: '/sites/product-tour/$admin_path/save',
                    Body: { steps: { 'first-call': 'BUSY' } },
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).eql("A step is DONE, SKIPPED or OPEN : 'first-call' is not.");`,
                },
                {
                    No: 6588,
                    Id: '8',
                    TestName: 'A person asks for its own state : the path of another account is refused',
                    Url: '/sites/product-tour/another_account_of_nobody/state',
                    Body: {},
                    StatusCode: 403,
                    Success: false,
                    PreHook: `test.AuthorizationOfRow = this.temp['tour_jwt'];`,
                    Validate: `expect(resp.errors[0].message).to.contain('another account');`,
                },
                {
                    No: 6589,
                    Id: '9',
                    TestName: 'The sample items of the account, counted as each is : the list never changes anything',
                    Url: '/sites/product-tour/$admin_path/sample-data',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `
                        expect(resp.data.items).to.be.an('array');
                        for (const part of ['same', 'changed', 'kept']) expect(resp.data[part], part).to.be.a('number');
                        expect(resp.data.items.length).eql(resp.data.same + resp.data.changed + resp.data.kept);
                    `,
                },
                {
                    No: 6607,
                    Id: '11',
                    TestName: 'What tour data would be : the instances it can go on, six tables and their rows, the tour data of the account',
                    Url: '/sites/product-tour/$admin_path/tour-data',
                    Body: {},
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `
                        const plan = resp.data;
                        expect(plan.instances).to.be.an('array');
                        expect(plan.found).to.be.an('array');
                        expect(plan.rows).eql(166);
                        for (const one of plan.instances) expect(one).to.include.keys(['name', 'type', 'label', 'sample', 'hasTourData']);
                        if (plan.instance) {
                            expect(plan.tables.map((table) => table.base)).eql(['categories', 'customers', 'products', 'orders', 'order_items', 'reviews']);
                            expect(plan.tables.reduce((all, table) => all + table.rows, 0)).eql(166);
                            expect(plan.notes).to.have.length(3);
                            expect(plan.reachable).to.be.a('boolean');
                        }
                    `,
                },
                {
                    No: 6608,
                    Id: '12',
                    TestName: 'Tour data needs an instance named',
                    Url: '/sites/product-tour/$admin_path/add-tour-data',
                    Body: {},
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).eql('Name the instance to put tour data on.');`,
                },
                {
                    No: 6609,
                    Id: '13',
                    TestName: 'Tour data goes only on an instance of the account, of a kind it is made on',
                    Url: '/sites/product-tour/$admin_path/add-tour-data',
                    Body: { instance: 'no_instance_of_this_account' },
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).to.contain("No instance 'no_instance_of_this_account' takes tour data");`,
                },
                {
                    No: 6610,
                    Id: '14',
                    TestName: 'A name of a database every kind takes : refused before anything is made',
                    Url: '/sites/product-tour/$admin_path/add-tour-data',
                    Body: { instance: 'mongodb', database: 'tour-shop; drop' },
                    StatusCode: 400,
                    Success: false,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.errors[0].message).to.contain('letters, digits and _');`,
                },
                {
                    No: 6611,
                    Id: '15',
                    TestName: 'Removing tour data of an instance which has none removes nothing',
                    Url: '/sites/product-tour/$admin_path/remove-tour-data',
                    Body: { instance: 'no_instance_of_this_account' },
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.data).eql({ removed: [], failed: [] });`,
                },
                {
                    No: 6590,
                    Id: '10',
                    TestName: 'What the sheet saved is taken back : the keys go to null, the marks of its steps stay out of the way',
                    Url: '/sites/product-tour/$admin_path/save',
                    Body: { current: null, goal: null, pick: null },
                    StatusCode: 200,
                    Success: true,
                    PreHook: PAGE_HOOK,
                    Validate: `expect(resp.data.productTour.current).eql(null); expect(resp.data.productTour.pick).eql(null);`,
                },
            ],
        },
    ],
};

export default data;
