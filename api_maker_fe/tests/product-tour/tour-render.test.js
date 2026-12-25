/* eslint-disable */
// The real dialogs of the tour in jsdom, with the real engine and the real content (tests/render/angular.js) : the first
// question, the tour dialog with its ticks, Watch links and off switch, the clean start card, the coach and Explain mode.
//
//   node --test tests/product-tour/tour-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, text, words } = require('../render/angular');

const PRIME = ['primeng/inputswitch', 'primeng/progressbar', 'primeng/progressspinner', 'primeng/tooltip', 'primeng/dropdown', '@angular/router', 'rxjs'];

/** Facts of a new account : the sample data, nothing of its own. */
const newAccount = (more = {}) => ({
    launchpad: false,
    instances: [{ id: 'i1', name: 'mongodb', type: 'MONGO_DB', sample: true }],
    tables: [
        { instance: 'mongodb', database: 'shop', table: 'products', sample: true, relations: true },
        { instance: 'mongodb', database: 'shop', table: 'orders', sample: true, relations: true },
    ],
    counts: { tables: { own: 0, sample: 5 }, customApis: { own: 0, sample: 18 }, groups: { own: 1, sample: 0 } },
    gitConnected: false,
    sampleItems: 33,
    ...more,
});

/** The tables tour data makes on PostgreSQL. */
const TOUR_TABLES = [['categories', 8], ['customers', 12], ['products', 24], ['orders', 30], ['order_items', 72], ['reviews', 20]];

/** What the tour data would be on the PostgreSQL instance `pg`. */
const tourPlan = (found = [], more = {}) => ({
    instances: [{ name: 'pg', type: 'POSTGRE_SQL_DB', label: 'PostgreSQL', sample: false, hasTourData: found.length > 0 }],
    found,
    instance: 'pg',
    type: 'POSTGRE_SQL_DB',
    label: 'PostgreSQL',
    database: 'tour_shop',
    tables: TOUR_TABLES.map(([base, rows]) => ({ name: `public.${base}`, base, rows, about: `The ${base}.`, relations: base !== 'customers' })),
    rows: 166,
    notes: ['Keys are identity columns.', 'details and shipping are jsonb columns.', 'A check keeps the stars between 1 and 5.'],
    reachable: true,
    problem: null,
    taken: false,
    connectsTo: null,
    databases: ['app', 'postgres'],
    ...more,
});

/** The facts of an account once tour data is on `pg`. */
function withTourData(facts) {
    const tables = TOUR_TABLES.map(([base]) => ({ instance: 'pg', database: 'tour_shop', table: `public.${base}`, sample: false, relations: base !== 'customers', tour: true }));
    facts.tables = [...facts.tables.filter((table) => !table.tour), ...tables];
    facts.tourData = [{ instance: 'pg', type: 'POSTGRE_SQL_DB', label: 'PostgreSQL', database: 'tour_shop', tables: tables.map((table) => table.table), made: true }];
}

/** What the routes of the tour answer. */
function server(start = {}, facts = newAccount()) {
    const called = { saved: [], cleaned: 0, added: [], removed: [] };
    const state = { ...start };
    return {
        called,
        state,
        facts,
        api: {
            state: async () => ({ data: { productTour: { ...state }, facts: JSON.parse(JSON.stringify(facts)) } }),
            save: async (changes) => {
                called.saved.push(changes);
                Object.assign(state, changes, { steps: { ...state.steps, ...changes.steps } });
                return { data: { productTour: { ...state } } };
            },
            sampleData: async () => ({ data: {
                items: [
                    { model: 'am_utility_classes', kind: 'Utility class', name: 'DefaultUtils', state: 'changed' },
                    { model: 'am_custom_apis', kind: 'Custom API', name: 'Login', state: 'same' },
                    { model: 'am_custom_apis', kind: 'Custom API', name: 'Upload', state: 'same' },
                    { model: 'am_instances', kind: 'Instance', name: 'mongodb', state: 'kept', why: 'Something you made uses it : Schema mine.' },
                ],
                same: 2,
                changed: 1,
                kept: 1,
            } }),
            cleanStart: async () => {
                called.cleaned++;
                facts.sampleItems = 0;
                return { data: { removed: [{ kind: 'Custom API', name: 'Login', state: 'same' }], kept: [], failed: [] } };
            },
            tourData: async () => ({ data: tourPlan(facts.tourData || []) }),
            addTourData: async (body) => {
                called.added.push(body);
                withTourData(facts);
                return { data: {
                    instance: 'pg', type: 'POSTGRE_SQL_DB', label: 'PostgreSQL', database: 'tour_shop', made: true, rows: 166,
                    tables: TOUR_TABLES.map(([base, rows]) => ({ name: `public.${base}`, base, rows })),
                    pick: { instance: 'pg', database: 'tour_shop', table: 'public.customers' },
                    relationPick: { instance: 'pg', database: 'tour_shop', table: 'public.orders' },
                    millis: 600,
                } };
            },
            removeTourData: async (body) => {
                called.removed.push(body);
                facts.tables = facts.tables.filter((table) => !table.tour);
                facts.tourData = [];
                return { data: { removed: [{ instance: 'pg', database: 'tour_shop', tables: 6, databaseRemoved: true }], failed: [] } };
            },
        },
    };
}

/** Facts of an account whose PostgreSQL database answers, with no tour data yet. */
const connected = () => newAccount({
    instances: [{ id: 'i3', name: 'pg', type: 'POSTGRE_SQL_DB', sample: false }, ...newAccount().instances],
    tables: [{ instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false }, ...newAccount().tables],
    counts: { tables: { own: 1, sample: 5 }, customApis: { own: 0, sample: 18 }, groups: { own: 1, sample: 0 } },
});

/** The engines and the drawings of a test : stopped and destroyed after it, so a test which fails leaves no poll running. */
const leftOver = { engines: [], fixtures: [] };

/** The tour on a page : everything real, but what is outside the tour. */
async function setUp(backend, url = '/dashboard/welcome') {
    const { core, testing } = await angular();
    const ids = await modules(...PRIME);
    const { Subject, BehaviorSubject } = ids.rxjs;
    const { NavigationEnd } = ids['@angular/router'];
    class StandIn {}
    class Theme { theme = { value: 'DARK' }; }
    const routerEvents = new Subject();
    const router = {
        url,
        events: routerEvents,
        navigated: [],
        navigateByUrl(to) {
            this.url = to;
            this.navigated.push(to);
            routerEvents.next(new NavigationEnd(1, to, to));
            return Promise.resolve(true);
        },
    };
    const tourS = {
        state: backend.state,
        loaded: true,
        get on() { return !this.state.off; },
        open() {},
        async save(changes) {
            this.state = { ...this.state, ...changes, steps: { ...this.state.steps, ...changes.steps } };
            await backend.api.save(changes);
        },
    };
    const auth = { gUser: { userType: 'ADMIN', apiPath: 'admin' }, getUserPath: () => 'admin' };
    const stand = {
        '@angular/router': ids['@angular/router'],
        '../../../../../common/app/services/auth-c.s': { AuthCS: class AuthCS {} },
        '../../../../../common/app/services/event-center-c.s': { EventCenterCS: class EventCenterCS {} },
        '../../../../../common/app/services/panel-calls-c.s': { PanelCallsCS: class PanelCallsCS {} },
        '../../../../../common/app/services/theme-c.s': { ThemeCS: Theme },
        '../../../../../common/app/services/notification-c.s': { NotificationCS: class NotificationCS {} },
        '../../../enums/shared/EUserType': { EUserType: { ADMIN: 'ADMIN', DEVELOPER: 'DEVELOPER', ROOT: 'ROOT' } },
        '../../../services/models/product-tour.s': { ProductTourS: class ProductTourS {} },
        '../../../services/utils/auth.s': { AuthS: class AuthS {} },
        '../../../services/utils/product-tour.s': { TourStateS: class TourStateS {} },
        'src/environments/environment': { environment: { BE_HOST_PORT: 'http://server:48246' } },
    };
    const all = { ...ids };
    const engineFile = load('src/app/shared/c/product-tour/tour-engine.s.ts', all, stand);
    const standWithEngine = { ...stand, './tour-engine.s': engineFile };
    const dialog = load('src/app/shared/c/product-tour/tour-dialog.c.ts', all, standWithEngine);
    const ask = load('src/app/shared/c/product-tour/tour-ask.c.ts', all, standWithEngine);
    const coach = load('src/app/shared/c/product-tour/tour-coach.c.ts', all, standWithEngine);
    const explain = load('src/app/shared/c/product-tour/tour-explain.c.ts', all, standWithEngine);
    const finish = load('src/app/shared/c/product-tour/tour-finish.c.ts', all, standWithEngine);

    const events = { localClients: new BehaviorSubject([]) };
    const calls = { listening: false, called: new Subject() };
    const engine = new engineFile.TourEngineS(tourS, backend.api, router, auth, { backendSettings: { extensions: true } }, calls, events);
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        providers: [
            { provide: engineFile.TourEngineS, useValue: engine },
            { provide: stand['../../../services/models/product-tour.s'].ProductTourS, useValue: backend.api },
            { provide: Theme, useValue: new Theme() },
            { provide: stand['../../../../../common/app/services/notification-c.s'].NotificationCS, useValue: { showErrorMessageFromErrorObject() {} } },
            { provide: stand['../../../../../common/app/services/auth-c.s'].AuthCS, useValue: auth },
        ],
    });
    leftOver.engines.push(engine);
    const draw = async (component) => {
        const fixture = testing.TestBed.createComponent(component);
        leftOver.fixtures.push(fixture);
        fixture.detectChanges();
        await settle(fixture);
        return fixture;
    };
    return { engine, router, calls, draw, TourDialogC: dialog.TourDialogC, TourAskC: ask.TourAskC, TourCoachC: coach.TourCoachC, TourExplainC: explain.TourExplainC, TourFinishC: finish.TourFinishC };
}

test.before(async () => {
    await angular();
    // The global of node is the window here : it has none of the listeners of a window.
    const page = document.defaultView;
    global.addEventListener = page.addEventListener.bind(page);
    global.removeEventListener = page.removeEventListener.bind(page);
    global.Element.prototype.scrollIntoView = function scrollIntoView() {};
});

test.afterEach(() => {
    for (const engine of leftOver.engines.splice(0)) engine.stop();
    for (const fixture of leftOver.fixtures.splice(0)) fixture.destroy();
    // The tables made in the tour live in the tab : a test does not inherit them.
    sessionStorage.removeItem('am-tour-made-tables');
});

/**
 * Drawing rounds without waiting for the page to be stable : a step started by a click inside the page polls its facts
 * from inside it (`setInterval`), and a page with an interval of its own is never stable.
 */
async function rounds(fixture, count = 4) {
    for (let round = 0; round < count; round++) {
        await new Promise((resolve) => setTimeout(resolve, 0));
        fixture.detectChanges();
    }
}

const byTest = (fixture, name) => fixture.nativeElement.querySelector(`[data-test="${name}"]`);

test('the first question has its three answers', async () => {
    const backend = server({ ask: true });
    const tour = await setUp(backend);
    tour.engine.asking = true;
    const fixture = await tour.draw(tour.TourAskC);
    for (const name of ['tour-ask-start', 'tour-ask-later', 'tour-ask-off']) assert.ok(byTest(fixture, name), name);

    byTest(fixture, 'tour-ask-off').click();
    await settle(fixture);
    assert.deepEqual(backend.called.saved[0], { ask: false, off: true });
    assert.equal(tour.engine.asking, false);
    fixture.destroy();
});

test('not now keeps the tour on, start opens the first step', async () => {
    const later = server({ ask: true });
    let tour = await setUp(later);
    await tour.engine.answer('later');
    assert.deepEqual(later.called.saved[0], { ask: false });
    assert.equal(later.state.off, undefined);

    const start = server({ ask: true });
    tour = await setUp(start);
    await tour.engine.answer('start');
    assert.equal(tour.engine.run.step.id, 'clean-start');
    tour.engine.stop();
});

test('the dialog shows the sections, the ticks and the next step', async () => {
    const backend = server({ steps: { 'clean-start': 'DONE' } });
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    const text = words(fixture.nativeElement);
    assert.match(text, /Your first API/);
    assert.match(text, /Lock it down/);
    assert.match(text, /Start clean, or keep the sample/);
    const done = byTest(fixture, 'tour-step-clean-start');
    assert.ok(done.classList.contains('is-done'), 'a tick on what is done');
    assert.match(words(done), /Do it again/);
    const next = byTest(fixture, 'tour-step-connect-database');
    assert.ok(next.classList.contains('is-next'), 'a next mark on the suggested step');
    assert.match(words(next), /next/);
    assert.ok(!fixture.nativeElement.querySelector('[data-test="tour-section-r1"]'), 'root has the section of root');
    fixture.destroy();
});

test('a step shows Watch with its length, and links the docs', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    const watch = byTest(fixture, 'tour-watch-make-table');
    assert.equal(watch.getAttribute('href'), 'https://apimaker.dev/videos/table-designer');
    assert.equal(watch.getAttribute('target'), '_blank');
    assert.match(words(watch), /Watch \d+:\d\d/);
    const docs = byTest(fixture, 'tour-step-make-table').querySelector('.tour-docs');
    assert.equal(docs.getAttribute('href'), 'https://docs.apimaker.dev/v4/docs/schema/table-designer.html');
    fixture.destroy();
});

test('the off switch is saved in the profile, and the search finds steps', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    await tour.engine.setOff(true);
    await settle(fixture);
    assert.equal(backend.called.saved.at(-1).off, true);
    assert.match(words(fixture.nativeElement), /The tour is off/);

    fixture.componentInstance.query = 'cron';
    await settle(fixture);
    const found = fixture.nativeElement.querySelector('.tour-steps');
    assert.match(words(found), /Run code on a schedule/);
    fixture.destroy();
});

test('a goal is a short list across the sections', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    byTest(fixture, 'tour-path-secure-api').click();
    await settle(fixture);
    assert.ok(byTest(fixture, 'tour-step-roles'));
    assert.ok(!byTest(fixture, 'tour-step-make-table'));
    byTest(fixture, 'tour-goal').click();
    await settle(fixture);
    assert.equal(backend.called.saved.at(-1).goal, 'secure-api');
    assert.equal(tour.engine.next.id, 'users-groups');
    fixture.destroy();
});

test('Start again of a section asks first, clears its ticks only, and opens its first step', async () => {
    const backend = server({ steps: { 'clean-start': 'DONE', 'connect-database': 'DONE' } }, connected());
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    const [first, second] = tour.engine.sections;
    await tour.engine.skip(second.steps[0]);
    fixture.componentInstance.choose(first);
    await settle(fixture);
    assert.equal(byTest(fixture, 'tour-again-part-ask'), null, 'nothing is asked before the click');

    byTest(fixture, 'tour-again-part').click();
    await settle(fixture);
    const ask = byTest(fixture, 'tour-again-part-ask');
    assert.match(words(ask), new RegExp(`Start “${first.title}” again\\?`));
    assert.match(words(ask), /What you made stays\./);
    assert.equal(byTest(fixture, 'tour-again-part'), null, 'the question takes the place of its button : one Start again');
    fixture.componentInstance.onEscape();
    await settle(fixture);
    assert.equal(byTest(fixture, 'tour-again-part-ask'), null, 'Escape takes the question back');
    assert.equal(tour.engine.dialogOpen, true, 'and leaves the dialog open');

    byTest(fixture, 'tour-again-part').click();
    await settle(fixture);
    byTest(fixture, 'tour-again-yes').click();
    await rounds(fixture, 6);
    for (const step of first.steps) assert.equal(backend.state.steps[step.id], 'OPEN', step.id);
    assert.equal(backend.state.steps[second.steps[0].id], 'SKIPPED', 'another section keeps its marks');
    assert.equal(tour.engine.run.step.id, first.steps[0].id, 'the first step opens in the coach');
    assert.equal(tour.engine.dialogOpen, false);

    tour.engine.stop();
    await tour.engine.refresh();
    assert.equal(backend.state.steps['connect-database'], 'OPEN', 'the instance there does not tick it back');
    fixture.destroy();
});

test('Start the tour again clears every tick, switches the tour on, and opens the first step', async () => {
    const backend = server({ off: true, steps: { 'clean-start': 'DONE' } });
    const tour = await setUp(backend);
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    const last = tour.engine.sections.at(-1).steps.at(-1);
    await tour.engine.skip(last);
    await settle(fixture);

    byTest(fixture, 'tour-again-all').click();
    await settle(fixture);
    const marks = Object.values(backend.state.steps).filter((mark) => mark !== 'OPEN').length;
    assert.ok(marks >= 2);
    assert.match(words(byTest(fixture, 'tour-again-all-ask')), new RegExp(`Start the whole tour again\\? All ${marks} ticks go\\.`));
    assert.equal(byTest(fixture, 'tour-explain'), null, 'the question takes the place of the bar');
    byTest(fixture, 'tour-again-no').click();
    await settle(fixture);
    assert.ok(byTest(fixture, 'tour-explain'), 'Cancel brings the bar back');

    byTest(fixture, 'tour-again-all').click();
    await settle(fixture);
    byTest(fixture, 'tour-again-yes').click();
    await rounds(fixture, 6);
    assert.equal(backend.state.off, false);
    for (const step of tour.engine.sections.flatMap((one) => one.steps)) assert.equal(backend.state.steps[step.id], 'OPEN', step.id);
    assert.equal(backend.state.percent, 0);
    assert.equal(tour.engine.run.step.id, tour.engine.sections[0].steps[0].id);
    tour.engine.stop();
    fixture.destroy();
});

test('a step started again walks its lines though the account holds its fact', async () => {
    const backend = server({ steps: { 'connect-database': 'OPEN' } }, connected());
    const tour = await setUp(backend);
    await tour.engine.refresh();
    assert.equal(backend.state.steps['connect-database'], 'OPEN');
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'connect-database'));
    const fixture = await tour.draw(tour.TourCoachC);
    // The person follows the way to the page of the step.
    if (tour.engine.run.way) await tour.router.navigateByUrl(tour.engine.run.way.route);
    await rounds(fixture, 6);
    assert.equal(byTest(fixture, 'tour-coach-done'), null, 'no tick at once');
    for (let line = 0; line < tour.engine.run.step.doIt.length; line++) byTest(fixture, 'tour-coach-next').click();
    await rounds(fixture, 4);
    assert.equal(backend.state.steps['connect-database'], 'DONE');
    tour.engine.stop();
    fixture.destroy();
});

test('the finish card does its section again', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.refresh();
    const first = tour.engine.sections[0];
    tour.engine.finished = first;
    const fixture = await tour.draw(tour.TourFinishC);
    byTest(fixture, 'tour-finish-again').click();
    await rounds(fixture, 6);
    for (const step of first.steps) assert.equal(backend.state.steps[step.id], 'OPEN', step.id);
    assert.equal(tour.engine.finished, undefined);
    assert.equal(tour.engine.run.step.id, first.steps[0].id);
    tour.engine.stop();
    fixture.destroy();
});

test('the tour suggests from what the account holds', async () => {
    const facts = newAccount({ counts: { tables: { own: 3, sample: 0 }, customApis: { own: 4, sample: 0 }, groups: { own: 1, sample: 0 } }, sampleItems: 0, tables: [{ instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false }] });
    const tour = await setUp(server({}, facts));
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    assert.match(words(byTest(fixture, 'tour-suggested')), /You have 4 custom APIs and no test case yet\./);
    fixture.destroy();
});

test('the page the person came from has its help', async () => {
    const tour = await setUp(server(), '/api-info/schedulers/scheduler-layout');
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    assert.match(words(byTest(fixture, 'tour-page-help')), /Schedulers/);
    fixture.destroy();
});

test('the clean start card names what goes, what was edited and what stays, then removes in one click', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps[0]);
    const fixture = await tour.draw(tour.TourCoachC);
    await settle(fixture);
    assert.match(words(byTest(fixture, 'tour-clean-changed')), /DefaultUtils/);
    assert.match(words(byTest(fixture, 'tour-clean-kept')), /Something you made uses it/);
    assert.match(text(byTest(fixture, 'tour-clean-kept')), / Something you made uses it/, 'a space between the name and the reason');
    assert.match(words(byTest(fixture, 'tour-clean-card')), /3 sample items/);
    assert.match(words(byTest(fixture, 'tour-clean-card')), /2 Custom API/);

    byTest(fixture, 'tour-clean-remove').click();
    await settle(fixture, 6);
    assert.equal(backend.called.cleaned, 1, 'no second question');
    assert.ok(byTest(fixture, 'tour-coach-done'), 'the step ticked');
    assert.match(words(byTest(fixture, 'tour-coach-done')), /No sample item is left/);
    tour.engine.stop();
    fixture.destroy();
});

test('Do it opens the page and the coach walks the lines', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.refresh();
    const step = tour.engine.sections[0].steps.find((one) => one.id === 'call-from-outside');
    await tour.engine.start(step);
    const fixture = await tour.draw(tour.TourCoachC);
    assert.equal(tour.engine.run.step.id, 'call-from-outside');
    assert.match(words(byTest(fixture, 'tour-curl-card')), /http:\/\/server:48246\/api\/schema\/admin\/mongodb\/shop\/products/);
    assert.equal(words(byTest(fixture, 'tour-coach-next')), 'Next');
    byTest(fixture, 'tour-coach-next').click();
    byTest(fixture, 'tour-coach-next').click();
    await settle(fixture);
    assert.equal(words(byTest(fixture, 'tour-coach-next')), 'Mark done');
    byTest(fixture, 'tour-coach-next').click();
    await settle(fixture);
    assert.equal(backend.state.steps['call-from-outside'], 'DONE');
    assert.ok(byTest(fixture, 'tour-coach-done'));
    tour.engine.stop();
    fixture.destroy();
});

test('the API password comes before the call from outside, and is done when the secret holds it', async () => {
    const path = 'common.apiUserPasswords.default';
    const ids = (tour) => tour.engine.sections[0].steps.map((one) => one.id);

    // A new account : the password is empty, the step waits and the curl card says so.
    const empty = await setUp(server({}, newAccount({ apiPassword: { user: true, path, set: false } })));
    await empty.engine.refresh();
    assert.equal(ids(empty).indexOf('api-password') + 1, ids(empty).indexOf('call-from-outside'));
    assert.notEqual(empty.engine.tourS.state.steps?.['api-password'], 'DONE');
    await empty.engine.start(empty.engine.sections[0].steps.find((one) => one.id === 'api-password'));
    let fixture = await empty.draw(empty.TourCoachC);
    await settle(fixture);
    assert.equal(byTest(fixture, 'tour-coach-done'), null, 'the step waits for the password');
    assert.match(words(byTest(fixture, 'tour-coach')), /Set the API password/);
    empty.engine.stop();
    await empty.engine.start(empty.engine.sections[0].steps.find((one) => one.id === 'call-from-outside'));
    await settle(fixture);
    assert.match(words(byTest(fixture, 'tour-curl-no-password')), /No password yet/);
    assert.equal(byTest(fixture, 'tour-curl-password'), null);
    assert.match(words(byTest(fixture, 'tour-curl-import')), /Postman/);
    empty.engine.stop();
    fixture.destroy();

    // The password is set already : the step ticked itself, and shows it is done.
    const backend = server({}, newAccount({ apiPassword: { user: true, path, set: true } }));
    const set = await setUp(backend);
    await set.engine.refresh();
    assert.equal(backend.state.steps['api-password'], 'DONE', 'earned at once');
    await set.engine.start(set.engine.sections[0].steps.find((one) => one.id === 'api-password'));
    fixture = await set.draw(set.TourCoachC);
    await settle(fixture, 4);
    assert.match(words(byTest(fixture, 'tour-coach-done')), /The API user default has a password/);
    set.engine.stop();
    await set.engine.start(set.engine.sections[0].steps.find((one) => one.id === 'call-from-outside'));
    await settle(fixture);
    assert.match(words(byTest(fixture, 'tour-curl-password')), /common\.apiUserPasswords\.default/);
    assert.equal(byTest(fixture, 'tour-curl-no-password'), null);
    set.engine.stop();
    fixture.destroy();
});

test('a step on the own table turns look-only and shows no line to do', async () => {
    const facts = newAccount({ tables: [{ instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false }], instances: [{ id: 'i2', name: 'mine', type: 'POSTGRES', sample: false }] });
    const tour = await setUp(server({}, facts));
    await tour.engine.refresh();
    const step = tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'write-apis');
    await tour.engine.start(step);
    // The person opens API Testing from its box : the tour then picks the table there.
    await tour.router.navigateByUrl('/api-info/api-testing/testing');
    const fixture = await tour.draw(tour.TourCoachC);
    assert.match(words(byTest(fixture, 'tour-look-only')), /writes nothing here/);
    assert.ok(!fixture.nativeElement.querySelector('.tc-lines'));
    assert.match(tour.router.url, /at_collection=mine:app:orders/);
    assert.match(tour.router.url, /at_instance=i2/);
    tour.engine.stop();
    fixture.destroy();
});

test('the first call saves a sample row on the own table, then reads it back with Get all', async () => {
    const facts = newAccount({ tables: [{ instance: 'mine', database: 'app', table: 'orders', sample: false, relations: false }], instances: [{ id: 'i2', name: 'mine', type: 'POSTGRES', sample: false }] });
    // The person designed it in the step before.
    sessionStorage.setItem('am-tour-made-tables', 'mine/app/orders');
    const tour = await setUp(server({}, facts));
    await tour.engine.refresh();
    const step = tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'first-call');
    await tour.engine.start(step);
    await tour.router.navigateByUrl('/api-info/api-testing/testing');
    const run = tour.engine.run;
    assert.equal(run.lookOnly, false, 'the table the person just made gets a row');
    assert.match(tour.router.url, /at_api=SCHEMA_POST_BULK_INSERT/, 'it opens on the save API');
    const table = '/api/schema/admin/mine/app/orders';
    tour.calls.called.next({ method: 'GET', url: table });
    assert.equal(run.done, false, 'a read before the save does not finish the step');
    await tour.engine.nextLine();
    await tour.engine.nextLine();
    assert.equal(run.line, 2, 'at SEND of the save');
    tour.calls.called.next({ method: 'POST', url: '/api/schema/admin/mine/app/customers' });
    assert.equal(run.line, 2, 'a save on another table moves nothing');
    tour.calls.called.next({ method: 'POST', url: table });
    assert.equal(run.line, 3, 'the save worked : the ring goes to the list of APIs, for Get all');
    tour.calls.called.next({ method: 'GET', url: table });
    assert.equal(run.done, true, 'Get all after the save finishes the step');
    tour.engine.stop();
});

test('a step on another page shows the way there, and the person opens it', async () => {
    const tour = await setUp(server(), '/utility/git/main');
    await tour.engine.refresh();
    const step = tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'first-custom-api');
    await tour.engine.start(step);
    assert.equal(tour.router.url, '/utility/git/main', 'the tour does not open the page');
    assert.deepEqual(tour.router.navigated, []);
    assert.deepEqual(tour.engine.run.way.crumbs, ['Dashboard', 'Development', 'Custom API']);

    // Away from the dashboard : the logo first.
    let fixture = await tour.draw(tour.TourCoachC);
    let way = byTest(fixture, 'tour-way');
    assert.match(words(way), /First, open Custom API/);
    assert.match(words(way), /Dashboard.*Development.*Custom API/);
    assert.match(words(way.querySelector('.tc-line.is-now')), /Click the logo/);
    assert.match(words(way), /Or open the Development menu at the top/);
    assert.ok(!byTest(fixture, 'tour-coach-next'), 'no Next before the page is open');
    fixture.destroy();

    // On the dashboard : the box of the page.
    await tour.router.navigateByUrl('/dashboard/welcome');
    assert.ok(tour.engine.run.way, 'still on the way');
    fixture = await tour.draw(tour.TourCoachC);
    way = byTest(fixture, 'tour-way');
    assert.match(words(way.querySelector('.tc-line.is-now')), /Click Custom API on the Dashboard/);
    assert.doesNotMatch(words(way), /menu at the top/, 'the dashboard has no menus at the top');
    fixture.destroy();

    // The person clicked the box : the step goes on there.
    await tour.router.navigateByUrl('/api-info/custom-api');
    assert.equal(tour.engine.run.way, undefined);
    fixture = await tour.draw(tour.TourCoachC);
    assert.ok(!byTest(fixture, 'tour-way'));
    assert.ok(byTest(fixture, 'tour-coach-next'));
    tour.engine.stop();
    fixture.destroy();
});

test('the dialog says where the page of each step is', async () => {
    const tour = await setUp(server());
    await tour.engine.openDialog('first-custom-api');
    const fixture = await tour.draw(tour.TourDialogC);
    assert.match(words(byTest(fixture, 'tour-way-first-custom-api')), /Dashboard.*Development.*Custom API/);
    tour.engine.closeDialog();
    fixture.destroy();
});

test('a step survives a reload of the page, on the page the person is on', async () => {
    const backend = server();
    const tour = await setUp(backend, '/utility/git/main');
    await tour.engine.refresh();
    const step = tour.engine.sections[0].steps[4];
    await tour.engine.start(step);
    assert.equal(sessionStorage.getItem('am-tour-running-step'), step.id);

    const after = await setUp(backend, '/somewhere/else');
    await after.engine.resume(step.id);
    assert.equal(after.engine.run.step.id, step.id);
    assert.equal(after.router.url, '/somewhere/else', 'the page stays');
    after.engine.stop();
    assert.equal(sessionStorage.getItem('am-tour-running-step'), null, 'a closed coach does not come back');
    tour.engine.stop();
});

test('a finished section shows its card and offers the next step', async () => {
    const backend = server({ steps: { 'clean-start': 'DONE', 'connect-database': 'DONE', 'make-table': 'DONE', 'first-call': 'DONE', 'api-password': 'DONE' } });
    const tour = await setUp(backend);
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps.at(-1));
    await tour.engine.finish();
    await tour.engine.goOn();
    assert.equal(tour.engine.finished.id, 'p1');
    const fixture = await tour.draw(tour.TourFinishC);
    assert.match(words(fixture.nativeElement), /One table\. Every API ready\. No code\./);
    assert.ok(byTest(fixture, 'tour-finish-next'));
    fixture.destroy();
});

test('Explain mode marks the controls of the page and says what they do', async () => {
    const backend = server();
    const tour = await setUp(backend);
    await tour.engine.refresh();
    const page = document.createElement('div');
    page.innerHTML = '<button id="one" data-tip="Add a thing">+</button><button id="two" aria-label="Remove it"></button><a href="/x">Docs</a><input placeholder="Name"/>';
    document.body.appendChild(page);
    const realBox = HTMLElement.prototype.getBoundingClientRect;
    HTMLElement.prototype.getBoundingClientRect = () => ({ top: 10, left: 10, width: 20, height: 20 });
    tour.engine.explaining = true;
    const fixture = await tour.draw(tour.TourExplainC);
    await new Promise((resolve) => setTimeout(resolve, 5));
    await settle(fixture);
    const marks = fixture.nativeElement.querySelectorAll('[data-test="tour-mark"]');
    assert.equal(marks.length, 4, 'a mark on every control');
    // A control with a name and a tooltip is called by its name and says its tooltip (tour-dom.ts `sayOf`).
    assert.equal(words(byTest(fixture, 'tour-explain-title')), '+');
    assert.equal(words(byTest(fixture, 'tour-explain-say')), 'Add a thing');
    byTest(fixture, 'tour-explain-next').click();
    await settle(fixture);
    assert.equal(words(byTest(fixture, 'tour-explain-title')), 'Remove it');
    assert.equal(backend.state.steps['explain-page'], 'DONE', 'Explain mode ran : its step ticks');
    HTMLElement.prototype.getBoundingClientRect = realBox;
    page.remove();
    fixture.destroy();
});

test('the tour data card says what it makes and where, makes it in one click, and the step ticks', async () => {
    const backend = server({}, connected());
    const tour = await setUp(backend);
    await tour.engine.refresh();
    const ids = tour.engine.sections[0].steps.map((one) => one.id);
    assert.equal(ids.indexOf('tour-data'), ids.indexOf('connect-database') + 1, 'right after the database answers');
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'tour-data'));
    const fixture = await tour.draw(tour.TourCoachC);
    await settle(fixture, 4);
    const card = byTest(fixture, 'tour-data-card');
    assert.match(words(byTest(fixture, 'tour-data-tables')), /A small shop : 6 tables, 166 rows/);
    assert.match(words(byTest(fixture, 'tour-data-tables')), /72 order_items/);
    assert.match(words(byTest(fixture, 'tour-data-notes')), /jsonb/);
    assert.match(words(card), /Find, select and sort 24 products/);
    assert.ok(byTest(fixture, 'tour-data-database'), 'a new database, or one the person has');
    assert.ok(byTest(fixture, 'tour-coach').classList.contains('is-wide'));
    assert.ok(!fixture.nativeElement.querySelector('.tc-lines'), 'the card answers the step : no lines, no Next');
    assert.ok(!byTest(fixture, 'tour-coach-next'));

    byTest(fixture, 'tour-data-add').click();
    await settle(fixture, 6);
    assert.deepEqual(backend.called.added, [{ instance: 'pg', database: 'tour_shop', existing: false }]);
    assert.ok(byTest(fixture, 'tour-coach-done'), 'the step ticked');
    assert.match(words(byTest(fixture, 'tour-coach-done')), /Tour data is on pg, in a new database tour_shop : 166 rows in 6 tables\./);
    assert.equal(backend.state.steps['tour-data'], 'DONE');
    assert.equal(tour.engine.facts.tourData.length, 1, 'the facts were read again');
    tour.engine.stop();
    fixture.destroy();
});

test('a connection string which names a database : the card offers that one alone, and says so', async () => {
    const card = async (more) => {
        const backend = server({}, connected());
        backend.api.tourData = async () => ({ data: tourPlan([], { taken: true, ...more }) });
        const tour = await setUp(backend);
        await tour.engine.refresh();
        await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'tour-data'));
        const fixture = await tour.draw(tour.TourCoachC);
        await settle(fixture, 4);
        return { backend, tour, fixture };
    };
    const { backend, tour, fixture } = await card({ database: 'app', connectsTo: 'app', databases: ['app'] });
    assert.equal(words(byTest(fixture, 'tour-data-in')), 'A database you have : app');
    assert.ok(!byTest(fixture, 'tour-data-database'), 'nothing to choose');
    assert.match(words(byTest(fixture, 'tour-data-connects-to')), /of pg names the database app, so every call works in that one\. The tour data goes there, next to your tables\./);
    assert.doesNotMatch(words(byTest(fixture, 'tour-data-card')), /is there already/);
    byTest(fixture, 'tour-data-add').click();
    await settle(fixture, 6);
    assert.deepEqual(backend.called.added, [{ instance: 'pg', database: 'app', existing: true }]);
    tour.engine.stop();
    fixture.destroy();

    // One the server keeps for itself : there is no place for tour data.
    const kept = await card({ database: 'template1', connectsTo: 'template1', databases: [] });
    assert.match(words(byTest(kept.fixture, 'tour-data-connects-to')), /names the database template1, .* The server keeps it for itself/);
    assert.ok(byTest(kept.fixture, 'tour-data-add').disabled);
});

test('a step about relations on the own table offers tour data, and comes back on it', async () => {
    const backend = server({}, connected());
    const tour = await setUp(backend);
    await tour.engine.refresh();
    const step = tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'master-save');
    await tour.engine.start(step);
    let fixture = await tour.draw(tour.TourCoachC);
    assert.ok(tour.engine.run.wantsTourData);
    assert.match(words(byTest(fixture, 'tour-wants-data')), /Tour data gives this step a table/);

    byTest(fixture, 'tour-add-data').click();
    await rounds(fixture);
    assert.equal(tour.engine.run.step.id, 'tour-data');
    assert.equal(tour.engine.run.returnTo.id, 'master-save');
    byTest(fixture, 'tour-data-add').click();
    await rounds(fixture, 6);
    assert.match(words(byTest(fixture, 'tour-coach-go-on')), /Back to Save a parent with its children/);
    fixture.destroy();

    await tour.engine.goOn();
    fixture = await tour.draw(tour.TourCoachC);
    assert.equal(tour.engine.run.step.id, 'master-save');
    assert.deepEqual(tour.engine.run.table, { instance: 'pg', database: 'tour_shop', table: 'public.orders' }, 'it runs on the orders of the tour data');
    assert.equal(tour.engine.run.lookOnly, false, 'the tour made that table : the step writes on it');
    assert.ok(!byTest(fixture, 'tour-wants-data'));
    tour.engine.stop();
    fixture.destroy();
});

test('a step which writes on the own table offers the tour table once there is tour data', async () => {
    const facts = connected();
    withTourData(facts);
    const tour = await setUp(server({}, facts));
    await tour.engine.refresh();
    assert.deepEqual(tour.engine.pick, { instance: 'mine', database: 'app', table: 'orders' }, 'the own table stays the pick');
    await tour.engine.start(tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'write-apis'));
    const fixture = await tour.draw(tour.TourCoachC);
    assert.ok(byTest(fixture, 'tour-look-only'));
    assert.match(words(byTest(fixture, 'tour-write-table')), /public\.customers takes rows/);
    await tour.engine.useWriteTable();
    assert.equal(tour.engine.run.lookOnly, false);
    assert.deepEqual(tour.engine.run.table, { instance: 'pg', database: 'tour_shop', table: 'public.customers' });
    tour.engine.stop();
    fixture.destroy();
});

test('tour data there : the card names it and removes it in one click', async () => {
    const facts = connected();
    withTourData(facts);
    const backend = server({}, facts);
    const tour = await setUp(backend);
    await tour.engine.refresh();
    assert.equal(backend.state.steps['tour-data'], 'DONE', 'tour data there ticks its step at once');
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'tour-data'));
    const fixture = await tour.draw(tour.TourCoachC);
    await settle(fixture, 4);
    assert.match(words(byTest(fixture, 'tour-data-found')), /pg · PostgreSQL · tour_shop/);
    assert.match(words(byTest(fixture, 'tour-data-found')), /6 tables, in a database the tour made/);
    assert.ok(!byTest(fixture, 'tour-data-add'), 'nothing to add on an instance which has it');
    byTest(fixture, 'tour-data-remove-pg').click();
    await settle(fixture, 6);
    assert.deepEqual(backend.called.removed, [{ instance: 'pg', database: 'tour_shop' }]);
    assert.match(words(byTest(fixture, 'tour-data-removed')), /Removed : 6 tables of pg, and the database tour_shop\./);
    assert.ok(byTest(fixture, 'tour-data-add'), 'it can be made again');
    tour.engine.stop();
    fixture.destroy();
});

test('a removal says what it left alone, and why', async () => {
    const facts = connected();
    withTourData(facts);
    const backend = server({}, facts);
    const why = 'The database tour_shop stays : it holds tables of yours. Left alone, since the tour did not make them : public.orders.';
    const answers = [
        { removed: [{ instance: 'pg', database: 'tour_shop', tables: 5, databaseRemoved: false, why }], failed: [] },
        { removed: [{ instance: 'pg', database: 'tour_shop', tables: 0, databaseRemoved: false }], failed: [] },
    ];
    const lines = [/^Removed : 5 tables of pg\. The database tour_shop stays : it holds tables of yours\. Left alone, .* : public\.orders\.$/, /^Removed : only the schemas of pg\.$/];
    for (const [at, data] of answers.entries()) {
        backend.api.removeTourData = async () => ({ data });
        const tour = await setUp(backend);
        await tour.engine.refresh();
        await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'tour-data'));
        const fixture = await tour.draw(tour.TourCoachC);
        await settle(fixture, 4);
        byTest(fixture, 'tour-data-remove-pg').click();
        await settle(fixture, 6);
        assert.match(words(byTest(fixture, 'tour-data-removed')), lines[at]);
        tour.engine.stop();
        fixture.destroy();
    }
});

test('tour data which can not be removed stays in the card, with the reason', async () => {
    const facts = connected();
    withTourData(facts);
    const backend = server({}, facts);
    const why = 'The connection string of pg names the database app now, where no tour data is. Take the name out of the connection string, then remove the tour data again.';
    backend.api.removeTourData = async () => ({ data: { removed: [], failed: [{ instance: 'pg', database: 'tour_shop', why }] } });
    const tour = await setUp(backend);
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'tour-data'));
    const fixture = await tour.draw(tour.TourCoachC);
    await settle(fixture, 4);
    byTest(fixture, 'tour-data-remove-pg').click();
    await settle(fixture, 6);
    assert.match(text(byTest(fixture, 'tour-data-remove-failed')), /Stays *pg · tour_shop The connection string of pg names the database app now, where no tour data is\./);
    assert.ok(!byTest(fixture, 'tour-data-removed'), 'nothing was removed');
    assert.ok(byTest(fixture, 'tour-data-remove-pg'), 'it can be removed once the connection string is right');
    tour.engine.stop();
    fixture.destroy();
});

test('the dialog suggests tour data for a database of the person which has none', async () => {
    const tour = await setUp(server({}, connected()));
    await tour.engine.openDialog();
    const fixture = await tour.draw(tour.TourDialogC);
    assert.match(words(byTest(fixture, 'tour-suggested')), /Your PostgreSQL instance pg is connected, with no tour data yet\. Next good step : Add tour data\./);
    fixture.destroy();
});

/** Facts of an account whose PostgreSQL database answers, with no table of the tour yet and no sample. */
const noTables = () => newAccount({
    instances: [{ id: 'i3', name: 'pg', type: 'POSTGRE_SQL_DB', sample: false }],
    tables: [],
    counts: { tables: { own: 0, sample: 0 }, customApis: { own: 0, sample: 0 }, groups: { own: 1, sample: 0 } },
    sampleItems: 0,
});

const linesOf = (fixture) => words(fixture.nativeElement.querySelector('.tc-lines'));

test('Make a table offers the tables the database has, in one go, and the way back', async () => {
    const tour = await setUp(server({ steps: { 'clean-start': 'DONE' } }, noTables()), '/api-info/db-cell/layout');
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'make-table'));
    const fixture = await tour.draw(tour.TourCoachC);
    assert.match(words(byTest(fixture, 'tour-instead')), /Your database has tables already\?/);
    assert.equal(words(byTest(fixture, 'tour-instead-switch')), 'Use my tables');
    assert.match(linesOf(fixture), /Press \+ above the list of tables/);
    const opened = tour.router.navigated.length;

    byTest(fixture, 'tour-instead-switch').click();
    await rounds(fixture);
    assert.equal(tour.engine.run.instead, true);
    assert.equal(tour.engine.run.line, 0, 'its lines start over');
    assert.match(linesOf(fixture), /More Actions.*Bulk Schema Creation.*Generate Schemas/);
    assert.match(words(byTest(fixture, 'tour-instead')), /Rather design a new table\?/);
    assert.equal(tour.router.navigated.length, opened, 'the page stays, with what the person picked on it');
    assert.equal(sessionStorage.getItem('am-tour-running-instead'), 'make-table', 'a reload keeps the way');
    await tour.engine.nextLine();
    await rounds(fixture);
    assert.equal(fixture.componentInstance.spot.at, '[data-test="db-more"]', 'the ring goes to More Actions');

    byTest(fixture, 'tour-instead-switch').click();
    await rounds(fixture);
    assert.equal(tour.engine.run.instead, false, 'and back');
    assert.match(linesOf(fixture), /Press \+ above the list of tables/);
    assert.equal(sessionStorage.getItem('am-tour-running-instead'), null);
    tour.engine.stop();
    fixture.destroy();
});

test('tables given their schemas the other way : they become the pick, and the first call only reads them', async () => {
    const facts = noTables();
    const backend = server({ steps: { 'clean-start': 'DONE' } }, facts);
    const tour = await setUp(backend, '/api-info/db-cell/layout');
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'make-table'));
    await tour.engine.useInstead(true);
    // Generate Schemas wrote the schemas of two tables the database had.
    facts.tables = ['public.orders', 'public.items'].map((table) => ({ instance: 'pg', database: 'app', table, sample: false, relations: false }));
    facts.counts.tables = { own: 2, sample: 0 };
    await tour.engine.finish();
    assert.deepEqual(tour.engine.pick, { instance: 'pg', database: 'app', table: 'public.orders' }, 'a table it gave a schema is the pick');
    assert.deepEqual(backend.state.pick, tour.engine.pick, 'and saved');
    assert.equal(sessionStorage.getItem('am-tour-made-tables'), null, 'their rows are the person\'s : nothing takes rows');
    await tour.engine.goOn();
    assert.equal(tour.engine.run.step.id, 'first-call');
    assert.equal(tour.engine.run.instead, true, 'it opens on the way which only reads');
    await tour.router.navigateByUrl('/api-info/api-testing/testing');
    assert.match(tour.router.url, /at_api=SCHEMA_GET_ALL/);
    assert.match(tour.router.url, /at_collection=pg:app:public\.orders/);
    const fixture = await tour.draw(tour.TourCoachC);
    assert.match(linesOf(fixture), /Press SEND/);
    assert.doesNotMatch(linesOf(fixture), /Generate Data/);
    assert.match(words(byTest(fixture, 'tour-instead')), /Want to save a sample row too\?/);
    tour.calls.called.next({ method: 'GET', url: '/api/schema/admin/pg/app/public.orders' });
    assert.equal(tour.engine.run.done, true, 'a read finishes it : nothing was written');
    tour.engine.stop();
    fixture.destroy();
});

test('a table designed in the tour becomes the pick and takes the sample row ; a table from before is only read', async () => {
    const facts = noTables();
    facts.tables = [{ instance: 'pg', database: 'app', table: 'public.orders', sample: false, relations: false }];
    facts.counts.tables = { own: 1, sample: 0 };
    const tour = await setUp(server({ steps: { 'clean-start': 'DONE' } }, facts), '/api-info/db-cell/layout');
    await tour.engine.refresh();
    const steps = tour.engine.sections[0].steps;
    // A table from before : the first call opens on the way which only reads, and Save one takes the person back.
    await tour.engine.start(steps.find((one) => one.id === 'first-call'));
    assert.equal(tour.engine.run.instead, true, 'public.orders holds rows of the person');
    await tour.engine.useInstead(false);
    assert.match(tour.engine.run.step.doIt.join(' '), /Generate Data/, 'Save one : the sample row after all');
    tour.engine.stop();

    // Save one on a made table, then the dropdown picks a table from before : that one is only read.
    sessionStorage.setItem('am-tour-made-tables', 'pg/app/public.made');
    facts.tables = [...facts.tables, { instance: 'pg', database: 'app', table: 'public.made', sample: false, relations: false }];
    await tour.engine.refresh();
    await tour.engine.setPick({ instance: 'pg', database: 'app', table: 'public.made' });
    assert.equal(tour.engine.run, undefined, 'no step on screen : the pick alone');
    await tour.engine.start(steps.find((one) => one.id === 'first-call'));
    assert.equal(tour.engine.run.instead, false, 'a made table takes the sample row');
    await tour.engine.setPick({ instance: 'pg', database: 'app', table: 'public.orders' });
    assert.equal(tour.engine.run.instead, true, 'a table of the person, picked on the coach, is only read');
    tour.engine.stop();
    sessionStorage.removeItem('am-tour-made-tables');
    facts.tables = facts.tables.filter((table) => table.table !== 'public.made');
    await tour.engine.setPick({ instance: 'pg', database: 'app', table: 'public.orders' });

    // Started again, the person designs a table in the step : it is the pick, and the first call saves a row in it.
    await tour.engine.startAgain([steps.find((one) => one.id === 'make-table')]);
    facts.tables = [...facts.tables, { instance: 'pg', database: 'app', table: 'public.notes', sample: false, relations: false }];
    facts.counts.tables = { own: 2, sample: 0 };
    await tour.engine.nextLine();
    await tour.engine.nextLine();
    await tour.engine.nextLine();
    await tour.engine.nextLine();
    assert.equal(tour.engine.run.done, true);
    assert.equal(tour.engine.pick.table, 'public.notes', 'the made table is the pick, though another came first');
    assert.equal(sessionStorage.getItem('am-tour-made-tables'), 'pg/app/public.notes');
    await tour.engine.goOn();
    assert.equal(tour.engine.run.step.id, 'first-call');
    assert.equal(tour.engine.run.instead, false, 'the table it made takes the sample row');
    tour.engine.stop();
});

test('with no instance yet, Connect a database waits for the saved instance, not for its test', async () => {
    const facts = newAccount({ instances: [], tables: [], sampleItems: 0, counts: { tables: { own: 0, sample: 0 }, groups: { own: 1, sample: 0 } } });
    const tour = await setUp(server({ steps: { 'clean-start': 'DONE' } }, facts), '/accounts/secret-management');
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections[0].steps.find((one) => one.id === 'connect-database'));
    const run = tour.engine.run;
    assert.match(run.step.doIt.at(-1), /Save Instance/);
    tour.calls.called.next({ method: 'POST', url: 'http://server:48246/api/sites/instances/test-instance' });
    await new Promise((resolve) => setTimeout(resolve, 800));
    assert.equal(run.done, false, 'a test alone saves nothing');
    facts.instances = [{ id: 'i9', name: 'pg', type: 'POSTGRE_SQL_DB', sample: false }];
    tour.calls.called.next({ method: 'POST', url: 'http://server:48246/api/sites/instances' });
    await new Promise((resolve) => setTimeout(resolve, 800));
    assert.equal(run.done, true, 'the saved instance finishes the step');
    tour.engine.stop();
});

test('Save, update and remove moves on by each call, and only the remove finishes it', async () => {
    const tour = await setUp(server());
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'write-apis'));
    await tour.router.navigateByUrl('/api-info/api-testing/testing');
    const run = tour.engine.run;
    assert.equal(run.lookOnly, false, 'the sample table takes rows');
    const table = '/api/schema/admin/mongodb/shop/products';
    tour.calls.called.next({ method: 'DELETE', url: `${table}/1` });
    assert.equal(run.done, false, 'a remove before the save finishes nothing');
    tour.calls.called.next({ method: 'POST', url: table });
    assert.equal(run.line, 1, 'saved : on to the update');
    tour.calls.called.next({ method: 'PUT', url: `${table}/1` });
    assert.equal(run.line, 2, 'updated : on to the remove');
    tour.calls.called.next({ method: 'DELETE', url: `${table}/1` });
    assert.equal(run.done, true);
    tour.engine.stop();
});

test('a header changes the answer : the call sent with it finishes the step, not the first one', async () => {
    const tour = await setUp(server());
    await tour.engine.refresh();
    await tour.engine.start(tour.engine.sections.flatMap((one) => one.steps).find((one) => one.id === 'request-headers'));
    const run = tour.engine.run;
    const table = '/api/schema/admin/mongodb/shop/products';
    tour.calls.called.next({ method: 'GET', url: table });
    assert.equal(run.done, false, 'the call to compare with');
    await tour.engine.nextLine();
    await tour.engine.nextLine();
    tour.calls.called.next({ method: 'GET', url: table });
    assert.equal(run.done, true);
    tour.engine.stop();
});
