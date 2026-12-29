/* eslint-disable */
// What the tours work out by themselves (src/app/shared/c/product-tour/tour-logic.ts) : the next step, how far a person
// is, which steps ticked themselves, the table later steps use, when a step turns look-only, and what the tour suggests.
//
//   node --test tests/product-tour/tour-logic.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { load } = require('../support/loader');

const logic = load('src/app/shared/c/product-tour/tour-logic.ts');

const step = (id, more = {}) => ({ id, title: id, what: '', doIt: ['one', 'two'], ...more });
const sections = [
    { id: 's1', title: 'One', sub: '', icon: '', steps: [step('a'), step('b'), step('c')] },
    { id: 's2', title: 'Two', sub: '', icon: '', steps: [step('d'), step('e')] },
    { id: 'r', title: 'Root', sub: '', icon: '', root: true, steps: [step('z')] },
];
const count = (own, sample = 0) => ({ own, sample });

/** Facts of an account which only has the sample data. */
const sampleOnly = () => ({
    launchpad: false,
    instances: [{ id: '1', name: 'mongodb', type: 'MONGO_DB', sample: true }],
    tables: [
        { instance: 'mongodb', database: 'shop', table: 'categories', sample: true, relations: true },
        { instance: 'mongodb', database: 'shop', table: 'products', sample: true, relations: true },
        { instance: 'mongodb', database: 'shop', table: 'orders', sample: true, relations: true },
    ],
    counts: { tables: count(0, 5), customApis: count(0, 18), groups: count(1), testCases: count(0), securityReports: count(0), utilityClasses: count(0, 1) },
    gitConnected: false,
    sampleItems: 33,
});

/** Facts of an empty account. */
const empty = () => ({ launchpad: false, instances: [], tables: [], counts: { groups: count(1) }, gitConnected: false, sampleItems: 0 });

/** Facts of an account with its own data. */
const own = () => ({
    ...sampleOnly(),
    instances: [{ id: '2', name: 'mine', type: 'POSTGRES', sample: false }, { id: '1', name: 'mongodb', type: 'MONGO_DB', sample: true }],
    tables: [{ instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false }, ...sampleOnly().tables],
    counts: { ...sampleOnly().counts, tables: count(12, 5), customApis: count(4, 18) },
});

test('the next step is the one the person left, else the first open one', () => {
    assert.equal(logic.nextStep(sections, {}).id, 'a');
    assert.equal(logic.nextStep(sections, { steps: { a: 'DONE' } }).id, 'b');
    assert.equal(logic.nextStep(sections, { steps: { a: 'DONE', b: 'SKIPPED' } }).id, 'c', 'a skipped step is out of the way');
    assert.equal(logic.nextStep(sections, { current: 'e', steps: { a: 'DONE' } }).id, 'e');
    assert.equal(logic.nextStep(sections, { current: 'a', steps: { a: 'DONE' } }).id, 'b', 'a finished current step does not hold the person');
    assert.equal(logic.nextStep([sections[0]], { steps: { a: 'DONE', b: 'DONE', c: 'DONE' } }), undefined);
});

test('a goal leads the way : its first open step comes next', () => {
    const goal = { id: 'g', title: '', sub: '', icon: '', steps: ['e', 'b'] };
    assert.equal(logic.nextStep(sections, {}, goal).id, 'e');
    assert.equal(logic.nextStep(sections, { steps: { e: 'DONE' } }, goal).id, 'b');
    assert.deepEqual(logic.stepsOfPath(goal, sections).map((one) => one.id), ['e', 'b']);
    assert.equal(logic.nextStep(sections, { steps: { e: 'DONE', b: 'DONE' } }, goal).id, 'a', 'a finished goal goes back to the order of the tour');
});

test('progress counts what is done and what was skipped', () => {
    const steps = sections[0].steps;
    assert.deepEqual(logic.progressOf(steps, {}), { done: 0, total: 3, percent: 0 });
    assert.deepEqual(logic.progressOf(steps, { steps: { a: 'DONE', b: 'SKIPPED' } }), { done: 2, total: 3, percent: 67 });
    assert.deepEqual(logic.progressOf([], {}), { done: 0, total: 0, percent: 0 });
});

test('steps show by the pages of the person', () => {
    const pages = ['Servers', 'Dev Account', 'Custom API'];
    const admin = { root: false, pages: ['Dev Account', 'Custom API'] };
    const developer = { root: false, pages: ['Custom API'] };
    const hidden = step('servers', { covers: ['Servers'] });
    const dev = step('dev', { covers: ['Dev Account'] });
    const plain = step('plain');
    const tool = step('tool', { covers: ['System Logs'] });
    assert.equal(logic.stepShows(hidden, admin, pages), false, 'a hidden page hides its step');
    assert.equal(logic.stepShows(dev, developer, pages), false, 'a developer sees no Dev Account step');
    assert.equal(logic.stepShows(dev, admin, pages), true);
    assert.equal(logic.stepShows(plain, admin, pages), true, 'a step of no page shows');
    assert.equal(logic.stepShows(tool, developer, pages), true, 'an item of the top bar is no page');
    const installs = step('installs', { selfUpdate: true });
    assert.equal(logic.stepShows(installs, admin, pages), true);
    assert.equal(logic.stepShows(installs, { ...admin, container: true }, pages), false, 'no page of a container installs a version');
    assert.equal(logic.stepShows(plain, { ...admin, container: true }, pages), true);
});

test('the root user sees its own section alone', () => {
    const shown = (root) => logic.sectionsFor(sections, { root, pages: [] }, []).map((section) => section.id);
    assert.deepEqual(shown(false), ['s1', 's2']);
    assert.deepEqual(shown(true), ['r']);
    const ofRoot = [{ id: 'r', title: '', sub: '', icon: '', root: true, steps: [step('x', { covers: ['Analytics'] })] }];
    assert.equal(logic.sectionsFor(ofRoot, { root: true, pages: [] }, ['Analytics'])[0].steps.length, 1, 'a page root does not have in the registry keeps its step');
    const gone = [{ id: 's', title: '', sub: '', icon: '', steps: [step('x', { covers: ['Hidden'] })] }];
    assert.deepEqual(logic.sectionsFor(gone, { root: false, pages: [] }, ['Hidden']), [], 'a section with no step left is gone');
});

test('what the account holds ticks by itself', () => {
    const steps = [
        step('clean', { tick: { kind: 'fact', fact: 'noSample' } }),
        step('table', { tick: { kind: 'fact', fact: 'anyTable' } }),
        step('own', { tick: { kind: 'fact', fact: 'ownCustomApi' } }),
        step('connect', { tick: { kind: 'call', call: '/test-instance', fact: 'ownInstance' } }),
        step('hand'),
    ];
    const earned = (facts, state = {}) => logic.earnedByFacts(steps, facts, state).map((one) => one.id);
    assert.deepEqual(earned(empty()), ['clean']);
    assert.deepEqual(earned(sampleOnly()), [], 'Clean start can still remove the sample');
    assert.deepEqual(earned(sampleOnly(), { steps: { clean: 'DONE', 'clean-start': 'DONE' } }), ['table'], 'the person kept it');
    assert.deepEqual(earned(own()), ['table', 'own', 'connect']);
    assert.deepEqual(earned(own(), { steps: { table: 'DONE' } }), ['own', 'connect'], 'what is marked is not earned twice');
    assert.deepEqual(earned(own(), { steps: { table: 'SKIPPED' } }), ['table', 'own', 'connect'], 'a skipped step can still tick');
    assert.deepEqual(earned(undefined), [], 'nothing without facts');
});

test('a step started again is open : it counts as not done, and the account does not tick it back', () => {
    const steps = sections[0].steps;
    const again = { steps: { a: 'OPEN', b: 'DONE', c: 'SKIPPED' } };
    assert.equal(logic.isSettled(steps[0], again), false);
    assert.equal(logic.isOpenAgain(steps[0], again), true);
    assert.equal(logic.isOpenAgain(steps[1], again), false);
    assert.deepEqual(logic.progressOf(steps, again), { done: 2, total: 3, percent: 67 });
    assert.equal(logic.marksOf(steps, again), 2, 'an open step has no tick to take away');
    assert.equal(logic.nextStep(sections, again).id, 'a', 'the first step started again comes next');
    assert.equal(logic.minutesLeft(steps, again), logic.minutesOf(steps[0]));

    const ticked = [
        step('table', { tick: { kind: 'fact', fact: 'anyTable' } }),
        step('connect', { tick: { kind: 'call', call: '/test-instance', fact: 'ownInstance' } }),
    ];
    const earned = (state) => logic.earnedByFacts(ticked, own(), state).map((one) => one.id);
    assert.deepEqual(earned({ steps: { table: 'OPEN', connect: 'OPEN' } }), [], 'what the person made does not tick a step started again');
    assert.deepEqual(earned({ steps: { table: 'OPEN' } }), ['connect']);
    assert.deepEqual(
        logic.earnedByFacts([ticked[0]], sampleOnly(), { steps: { 'clean-start': 'OPEN' } }).map((one) => one.id),
        [],
        'Clean start started again can still remove the sample',
    );
});

test('a step started again whose fact holds walks its lines : it does not tick at once', () => {
    const connect = step('connect', { tick: { kind: 'call', call: '/test-instance', fact: 'ownInstance' } });
    const hand = step('hand');
    assert.equal(logic.startsAgainHeld(connect, own(), { steps: { connect: 'OPEN' } }), true);
    assert.equal(logic.startsAgainHeld(connect, own(), { steps: { connect: 'DONE' } }), false, 'Do it again ticks at once, and says why');
    assert.equal(logic.startsAgainHeld(connect, own(), {}), false, 'a first time ticks as before');
    assert.equal(logic.startsAgainHeld(connect, own(), { steps: { connect: 'SKIPPED' } }), false);
    assert.equal(logic.startsAgainHeld(connect, empty(), { steps: { connect: 'OPEN' } }), false, 'the fact is not there : it ticks once it is');
    assert.equal(logic.startsAgainHeld(hand, own(), { steps: { hand: 'OPEN' } }), false, 'a step of Mark done has no fact');
});

test('the password of the API user default ticks its step once it is set', () => {
    const password = step('password', { tick: { kind: 'fact', fact: 'apiPassword' } });
    const earned = (apiPassword) => logic.earnedByFacts([password], { ...empty(), apiPassword }, {}).map((one) => one.id);
    const path = 'common.apiUserPasswords.default';
    assert.deepEqual(earned(undefined), [], 'an older server says nothing : the person does it');
    assert.deepEqual(earned({ user: true, path, set: false }), [], 'a new account leaves it empty');
    assert.deepEqual(earned({ user: false, path: '', set: false }), [], 'no API user default');
    assert.deepEqual(earned({ user: true, path, set: true }), ['password'], 'already set : already done');
    assert.equal(
        logic.factSays('apiPassword', { ...empty(), apiPassword: { user: true, path, set: true } }),
        'The API user default has a password. It is in your Default secret, at common.apiUserPasswords.default.',
    );
});

test('a tick says why', () => {
    assert.equal(logic.factSays('anyTable', own(), { table: 'orders' }), 'You have 12 tables. We use orders.');
    assert.equal(logic.factSays('anyTable', sampleOnly(), { table: 'products' }), 'You have 5 tables. We use products.');
    assert.equal(logic.factSays('ownInstance', own()), 'You have 1 database connection. We use mine.');
    assert.equal(logic.factSays('ownCustomApi', own()), 'You have 4 custom APIs of your own.');
    assert.equal(logic.factSays('noSample', empty()), 'No sample item is left on this account.');
});

test('the pick uses what is there', () => {
    assert.deepEqual(logic.pickOf(own(), {}), { instance: 'mine', database: 'app', table: 'orders' }, 'the first own table');
    assert.deepEqual(logic.pickOf(sampleOnly(), {}), { instance: 'mongodb', database: 'shop', table: 'products' }, 'only the sample : products');
    assert.equal(logic.pickOf(empty(), {}), undefined, 'nothing exists');
    const chosen = { instance: 'mongodb', database: 'shop', table: 'orders' };
    assert.deepEqual(logic.pickOf(own(), { pick: chosen }), chosen, 'what the person chose stays');
    const gone = { instance: 'x', database: 'y', table: 'gone' };
    assert.deepEqual(logic.pickOf(own(), { pick: gone }), { instance: 'mine', database: 'app', table: 'orders' }, 'a table which went falls back');
});

test('a step which writes turns look-only on the own table', () => {
    const writes = step('w', { writes: true, lookOnly: 'Only look.' });
    const reads = step('r');
    const mine = { instance: 'mine', database: 'app', table: 'orders' };
    const sample = { instance: 'mongodb', database: 'shop', table: 'products' };
    assert.equal(logic.isLookOnly(writes, mine, own()), true);
    assert.equal(logic.isLookOnly(writes, sample, own()), false);
    assert.equal(logic.isLookOnly(reads, mine, own()), false);
    assert.equal(logic.isLookOnly(writes, undefined, empty()), false, 'no table, nothing to protect');
});

test('a table without a relation gets the sample table, when there is one', () => {
    const mine = { instance: 'mine', database: 'app', table: 'orders' };
    assert.deepEqual(logic.tableWithRelation(mine, own()), { instance: 'mongodb', database: 'shop', table: 'categories' });
    const sample = { instance: 'mongodb', database: 'shop', table: 'orders' };
    assert.deepEqual(logic.tableWithRelation(sample, own()), sample);
    assert.equal(logic.tableWithRelation(mine, { ...own(), tables: [own().tables[0]] }), undefined);
});

/** Facts of an account with tour data on its PostgreSQL instance, with a table of its own or not. */
const withTourData = (ownTable = true) => {
    const base = own();
    const names = ['categories', 'customers', 'products', 'orders', 'order_items', 'reviews'];
    const tour = names.map((name) => ({ instance: 'pg', database: 'tour_shop', table: `public.${name}`, sample: false, relations: name !== 'customers', tour: true }));
    return {
        ...base,
        instances: [{ id: '3', name: 'pg', type: 'POSTGRE_SQL_DB', sample: false }, ...base.instances],
        tables: [...(ownTable ? [base.tables[0]] : []), ...tour, ...sampleOnly().tables],
        tourData: [{ instance: 'pg', type: 'POSTGRE_SQL_DB', label: 'PostgreSQL', database: 'tour_shop', tables: tour.map((table) => table.table), made: true }],
    };
};

test('the tour data is a table to write on : after the own tables, before the sample', () => {
    const tour = { instance: 'pg', database: 'tour_shop', table: 'public.customers' };
    assert.deepEqual(logic.pickOf(withTourData(), {}), { instance: 'mine', database: 'app', table: 'orders' }, 'the own table first');
    assert.deepEqual(logic.pickOf(withTourData(false), {}), tour, 'then the customers of the tour data, which point at nothing');
    const writes = step('w', { writes: true, lookOnly: 'Only look.' });
    assert.equal(logic.isLookOnly(writes, tour, withTourData()), false, 'the tour made it : a step writes on it');
    assert.equal(logic.isLookOnly(writes, { instance: 'mine', database: 'app', table: 'orders' }, withTourData()), true, 'the own table stays look-only');
    assert.equal(logic.isTourPick(tour, withTourData()), true);
    assert.equal(logic.isTourPick({ instance: 'mine', database: 'app', table: 'orders' }, withTourData()), false);
    assert.deepEqual(logic.tourTable(withTourData(), 'reviews'), { instance: 'pg', database: 'tour_shop', table: 'public.reviews' });
    assert.equal(logic.tourTable(own(), 'reviews'), undefined);
});

test('a step about relations runs on the orders of the tour data, before the sample', () => {
    const mine = { instance: 'mine', database: 'app', table: 'orders' };
    assert.deepEqual(logic.tableWithRelation(mine, withTourData()), { instance: 'pg', database: 'tour_shop', table: 'public.orders' });
    assert.equal(logic.baseOf('dbo.order_items'), 'order_items');
    assert.equal(logic.baseOf('orders'), 'orders');
    assert.equal(logic.baseOf(undefined), '');
});

test('tour data ticks its step and says where it is', () => {
    assert.equal(logic.factHolds('tourData', withTourData()), true);
    assert.equal(logic.factHolds('tourData', own()), false);
    assert.equal(logic.factSays('tourData', withTourData()), 'Tour data is on pg : 6 tables in tour_shop.');
});

test('a database of the person without tour data suggests it first', () => {
    const steps = [step('tour-data'), step('test-cases')];
    const all = [{ id: 's', title: '', sub: '', icon: '', steps }];
    const connected = { ...own(), instances: [{ id: '3', name: 'pg', type: 'POSTGRE_SQL_DB', sample: false }, ...own().instances] };
    assert.deepEqual(logic.suggestion(all, connected, {}), { id: 'tour-data', step: steps[0], why: 'Your PostgreSQL instance pg is connected, with no tour data yet.' });
    assert.equal(logic.suggestion(all, connected, { steps: { 'tour-data': 'SKIPPED' } }).step.id, 'test-cases', 'a skipped step is not asked again');
    assert.equal(logic.suggestion(all, withTourData(), {}).step.id, 'test-cases', 'there is tour data already');
    assert.equal(logic.suggestion(all, sampleOnly(), {}), undefined, 'the sample instance asks for nothing');
    assert.deepEqual(logic.instanceForTourData(connected), { name: 'pg', label: 'PostgreSQL' });
    assert.equal(logic.instanceForTourData(own()), undefined, 'a kind the tour data is not made on');
});

test('the values of the pick reach the text, the address and the call', () => {
    const pick = { instance: 'my db', database: 'shop', table: 'orders' };
    assert.equal(logic.withPick('Read {{table}} of {{database}}.', pick), 'Read orders of shop.');
    assert.equal(logic.withPick('Read {{table}}.', undefined), 'Read your table.');
    const facts = { ...own(), instances: [{ id: 'abc', name: 'my db', type: '', sample: false }] };
    const route = logic.routeOf(step('x', { route: '/t?i={{instanceId}}&d={{instance}}:{{database}}&c={{table}}' }), pick, facts);
    assert.equal(route, '/t?i=abc&d=my%20db:shop&c=orders');
    assert.equal(logic.routeOf(step('x'), pick), undefined);
    assert.equal(logic.routeOf(step('x', { route: '/t?c={{table}}' }), undefined), '/t', 'without a table the page opens as it is');
    const call = logic.callPattern('/api/(schema|gen)/[^/]+/{{instance}}/{{database}}/{{table}}', { instance: 'a.b', database: 'shop', table: 'orders' });
    assert.ok(call.test('http://x/api/schema/admin/a.b/shop/orders?limit=1'));
    assert.ok(!call.test('http://x/api/schema/admin/aXb/shop/orders'), 'a dot of a name is a dot');
});

test('the tour suggests from what the person built, never from the sample', () => {
    const steps = [step('test-cases'), step('security-report'), step('git'), step('shared-code')];
    const all = [{ id: 's', title: '', sub: '', icon: '', steps }];
    assert.equal(logic.suggestion(all, sampleOnly(), {}), undefined, 'the sample suggests nothing');
    const facts = own();
    assert.deepEqual(logic.suggestion(all, facts, {}), { id: 'test-cases', step: steps[0], why: 'You have 4 custom APIs and no test case yet.' });
    assert.equal(logic.suggestion(all, facts, { steps: { 'test-cases': 'DONE' } }).step.id, 'security-report');
    const done = { steps: { 'test-cases': 'DONE', 'security-report': 'DONE', git: 'DONE', 'shared-code': 'DONE' } };
    assert.equal(logic.suggestion(all, facts, done), undefined);
    const closed = logic.suggestion(all, facts, { dismissed: { 'test-cases': true } });
    assert.equal(closed.id, 'security-report-apis', 'a closed suggestion gives way to the next');
    const both = { dismissed: { 'test-cases': true, 'security-report-apis': true } };
    assert.equal(logic.suggestion(all, facts, both).id, 'security-report-tables', 'the same step, another suggestion');
    assert.equal(logic.suggestion(all, facts, { dismissed: { ...both.dismissed, 'security-report-tables': true } }).id, 'git');
});

test('a search finds a step by its words, the title first', () => {
    const all = [{ id: 's', title: '', sub: '', icon: '', steps: [
        step('one', { title: 'Run code', what: 'A cron line runs it.' }),
        step('two', { title: 'Use cron lines', what: '' }),
        step('three', { title: 'Other', what: 'Nothing.', covers: ['Schedulers'] }),
    ] }];
    assert.deepEqual(logic.searchSteps(all, 'cron').map((one) => one.id), ['two', 'one']);
    assert.deepEqual(logic.searchSteps(all, 'schedulers').map((one) => one.id), ['three'], 'what a step covers counts');
    assert.deepEqual(logic.searchSteps(all, 'cron line').map((one) => one.id), ['two', 'one']);
    assert.deepEqual(logic.searchSteps(all, ''), []);
});

test('steps of a page are the ones which cover it', () => {
    const all = [{ id: 's', title: '', sub: '', icon: '', steps: [step('a', { covers: ['Schedulers'] }), step('b')] }];
    assert.deepEqual(logic.stepsOfPage(all, 'Schedulers').map((one) => one.id), ['a']);
    assert.deepEqual(logic.stepsOfPage(all, undefined), []);
});

test('a server Launchpad started has its own words', () => {
    const made = step('c', { what: 'Paste.', onLaunchpad: { what: 'Press Create instance.', doIt: ['Go back to Launchpad.'] } });
    assert.equal(logic.stepFor(made, { ...empty(), launchpad: true }).what, 'Press Create instance.');
    assert.equal(logic.stepFor(made, empty()).what, 'Paste.');
});

test('an account with no instance is told to make one', () => {
    const made = step('c', {
        what: 'Test it.',
        noInstance: { what: 'Add an instance.' },
        onLaunchpad: { what: 'Press Create instance.' },
    });
    assert.equal(logic.stepFor(made, empty()).what, 'Add an instance.');
    assert.equal(logic.stepFor(made, own()).what, 'Test it.', 'an instance of its own');
    assert.equal(logic.stepFor(made, { ...empty(), instances: [{ id: '1', name: 'mongodb', type: 'MONGO_DB', sample: true }] }).what, 'Test it.', 'the sample instance');
    assert.equal(logic.stepFor(made, { ...empty(), launchpad: true }).what, 'Press Create instance.', 'Launchpad wins');
    assert.equal(logic.stepFor(made, undefined).what, 'Test it.', 'facts not read yet');
});

test('links and times read well', () => {
    assert.equal(logic.videoUrl('table-designer'), 'https://apimaker.dev/videos/table-designer');
    assert.equal(logic.docsUrl('v4/docs/schema/schema'), 'https://docs.apimaker.dev/v4/docs/schema/schema.html');
    assert.equal(logic.docsUrl('v4/docs/logs/logs-and-dashboards#er-diagram'), 'https://docs.apimaker.dev/v4/docs/logs/logs-and-dashboards.html#er-diagram');
    assert.equal(logic.lengthOf(185), '3:05');
    assert.equal(logic.lengthOf(0), '');
    assert.equal(logic.minutesOf(step('a')), 3);
    assert.equal(logic.minutesLeft(sections[0].steps, { steps: { a: 'DONE' } }), 6);
});

test('the way to a page goes by the dashboard, then the box of the page', () => {
    const boxes = [
        { label: 'Custom API', menu: 'APIs & Logic', route: '/api-info/custom-api' },
        { label: 'API Testing', menu: 'APIs & Logic', route: '/api-info/api-testing/testing' },
    ];
    const home = '/dashboard/welcome';
    const way = logic.wayOf('/api-info/api-testing/testing?at_collection=a:b:c', boxes, home);
    assert.deepEqual(way.crumbs, ['Dashboard', 'APIs & Logic', 'API Testing']);
    assert.equal(way.box, '/api-info/api-testing/testing', 'the box is found by the page, not by the table');
    assert.equal(way.route, '/api-info/api-testing/testing?at_collection=a:b:c', 'the step keeps its own address');
    assert.deepEqual(logic.wayOf(home, boxes, home).crumbs, ['Dashboard'], 'the dashboard is its own way');
    assert.equal(logic.wayOf('/utility/git/main', boxes, home), undefined, 'a page without a box has no way : the tour opens it');
    assert.equal(logic.wayOf(undefined, boxes, home), undefined);
    const root = logic.wayOf('/dashboard/analytics', [{ label: 'Analytics', menu: 'Dashboard', route: '/dashboard/analytics' }], '/dashboard/root');
    assert.deepEqual(root.crumbs, ['Dashboard', 'Analytics'], 'the menu named Dashboard is said once');
});

test('the lines of the way follow where the person is', () => {
    const way = logic.wayOf('/api-info/custom-api', [{ label: 'Custom API', menu: 'APIs & Logic', route: '/api-info/custom-api' }], '/dashboard/welcome');
    assert.equal(logic.wayLines(way, false).at, 0, 'away from the dashboard : open it first');
    assert.equal(logic.wayLines(way, true).at, 1, 'on the dashboard : click the box');
    assert.match(logic.wayLines(way, true).lines[1], /Custom API/);
    assert.equal(logic.wayLines(logic.wayOf('/dashboard/welcome', [], '/dashboard/welcome'), false).lines.length, 1);
});

test('a URL is on a page whatever view or table of it is open', () => {
    assert.equal(logic.onPageOf('/api-info/am-events/layout?x=1', '/api-info/am-events/layout-tree'), true);
    assert.equal(logic.onPageOf('/api-info/custom-api', '/api-info/am-events/layout-tree'), false);
    assert.equal(logic.onPageOf('/', '/'), false, 'no page has no head');
});

test('a step on its other way takes the words, page, controls and tick of that way, and keeps the rest', () => {
    const tick = { kind: 'call', call: '/x', method: 'GET' };
    const two = step('two', {
        route: '/first',
        tick: { kind: 'fact', fact: 'anyTable' },
        videos: ['v'],
        instead: { offer: 'o', button: 'b', back: 'k', backButton: 'kb', doIt: ['other'], route: '/other', tick, ownRows: true },
    });
    const other = logic.withInstead(two);
    assert.deepEqual(other.doIt, ['other']);
    assert.equal(other.route, '/other');
    assert.deepEqual(other.tick, tick);
    assert.deepEqual(other.videos, ['v'], 'what the way does not say stays');
    assert.equal(other.what, two.what);
    assert.equal(logic.withInstead(step('plain')).id, 'plain', 'a step without another way is itself');
    // A way without its own tick finishes as the step does.
    const same = logic.withInstead(step('three', { tick: { kind: 'fact', fact: 'anyTable' }, instead: { offer: 'o', button: 'b', back: 'k', backButton: 'kb', doIt: ['x'] } }));
    assert.deepEqual(same.tick, { kind: 'fact', fact: 'anyTable' });

    // Rows of the person : a table of its own the tour did not make. The sample, the tour data and a made table take rows.
    const facts = {
        ...own(),
        tables: [
            { instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false },
            { instance: 'mine', database: 'app', table: 'notes', sample: false, relations: false },
            { instance: 'pg', database: 'tour_shop', table: 'public.customers', sample: false, relations: false, tour: true },
            { instance: 'mongodb', database: 'shop', table: 'products', sample: true, relations: true },
        ],
    };
    const pick = (instance, database, table) => ({ instance, database, table });
    const made = ['mine/app/notes'];
    assert.deepEqual(logic.ownTableKeys(facts), ['mine/app/orders', 'mine/app/notes']);
    assert.equal(logic.holdsOwnRows(pick('mine', 'app', 'orders'), facts, made), true, 'there from before');
    assert.equal(logic.holdsOwnRows(pick('mine', 'app', 'notes'), facts, made), false, 'designed in the tour');
    assert.equal(logic.holdsOwnRows(pick('pg', 'tour_shop', 'public.customers'), facts, made), false, 'the tour data');
    assert.equal(logic.holdsOwnRows(pick('mongodb', 'shop', 'products'), facts, made), false, 'the sample');
    assert.equal(logic.holdsOwnRows(undefined, facts, made), false);
    assert.equal(logic.opensInstead(two, pick('mine', 'app', 'orders'), facts, made), true);
    assert.equal(logic.opensInstead(two, pick('mine', 'app', 'notes'), facts, made), false);
    assert.equal(logic.opensInstead(step('plain'), pick('mine', 'app', 'orders'), facts, made), false, 'a step without that way');
});
