/* eslint-disable */
// The steps of the panel tour : what keeps them readable and whole. Every page of the registry and every item of the top
// bar is covered by a named step, so a new page without a step fails here.
//
//   node --test tests/product-tour/content.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { PANEL_SECTIONS, PANEL_PATHS, PANEL_GUIDES, DASH_PAGES, ROOT, allSteps, adminSections, rootSections } = require('./tour-content');

const steps = allSteps(PANEL_SECTIONS);
const WIDE = 190; // three lines of the coach

/** The items of the top bar and of the user menu (shared/c/header/header.c.html). */
const TOP_BAR = [
    'Docs & Learning', 'Console Logs View', 'System Logs', 'Git Integration icon', 'Database migration icon',
    'Local clients', 'Switch the theme', 'Product tour', 'Search pages',
    'User Info', 'My Security', 'Active Sessions', 'Appearance', 'Local Client Sync Token', 'Restart All Process', 'Restart All Sandbox', 'Logout',
];

test('every id is unique and can be saved', () => {
    const ids = steps.map((step) => step.id);
    assert.equal(new Set(ids).size, ids.length, ids.filter((id, at) => ids.indexOf(id) !== at).join(', '));
    for (const id of ids) assert.match(id, /^[a-z0-9-]{1,60}$/);
    const sections = PANEL_SECTIONS.map((section) => section.id);
    assert.equal(new Set(sections).size, sections.length);
});

test('the plan holds : 13 sections and one for the root user', () => {
    assert.equal(adminSections.length, 13);
    assert.equal(rootSections.length, 1);
    assert.equal(allSteps(rootSections).length, 4);
    assert.equal(adminSections[0].id, 'p1');
});

test('the small circle stays small', () => {
    assert.ok(adminSections[0].steps.length <= 7);
    // Tour data comes right after the database answers : every later step has rows to show.
    assert.deepEqual(adminSections[0].steps.map((step) => step.id), ['clean-start', 'connect-database', 'tour-data', 'make-table', 'first-call', 'api-password', 'call-from-outside']);
    assert.match(adminSections[0].sub, /^Seven small steps/);
});

test('the step of the tour data has its card and ticks by its fact', () => {
    const step = adminSections[0].steps.find((one) => one.id === 'tour-data');
    assert.equal(step.card, 'tour-data');
    assert.deepEqual(step.tick, { kind: 'fact', fact: 'tourData' });
    assert.ok(step.noInstance?.what, 'it says what to do without a database');
});

test('every step says what it is, in a few words', () => {
    for (const step of steps) {
        assert.ok(step.title?.length > 2, step.id);
        assert.ok(step.what?.length > 20, `${step.id} : what`);
        assert.ok(step.what.length <= WIDE, `${step.id} : what is ${step.what.length} long`);
        assert.ok(step.doIt?.length >= 1, `${step.id} : doIt`);
        for (const line of step.doIt) assert.ok(line.length <= 90, `${step.id} : ${line}`);
    }
});

test('the words name no product : a white label keeps them', () => {
    for (const step of steps) {
        const words = [step.title, step.what, step.lookOnly, ...step.doIt].join(' ');
        assert.ok(!/API Maker/i.test(words), `${step.id} : ${words}`);
    }
});

test('a step which writes says what it shows instead', () => {
    for (const step of steps.filter((one) => one.writes)) assert.ok(step.lookOnly, step.id);
    for (const step of steps.filter((one) => one.lookOnly)) assert.equal(step.writes, true, step.id);
});

test('every page of the registry and every item of the top bar is covered by a named step', () => {
    const covered = new Set(steps.flatMap((step) => step.covers || []));
    const missing = DASH_PAGES.map((page) => page.label).filter((label) => !covered.has(label));
    assert.deepEqual(missing, [], 'pages without a step');
    assert.deepEqual(TOP_BAR.filter((item) => !covered.has(item)), [], 'items of the top bar without a step');
});

test('a goal names real steps of the tour', () => {
    const ids = new Set(allSteps(adminSections).map((step) => step.id));
    for (const path of PANEL_PATHS) {
        assert.ok(path.steps.length >= 3 && path.steps.length <= 8, path.id);
        for (const id of path.steps) assert.ok(ids.has(id), `${path.id} : ${id}`);
    }
});

test('no YouTube address hides in the content : a video is a slug of the website', () => {
    const folder = path.join(ROOT, 'src/app/shared/c/product-tour');
    const walk = (at) => fs.readdirSync(at, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? walk(path.join(at, entry.name)) : [path.join(at, entry.name)]));
    for (const file of walk(folder).filter((name) => /content|guides/.test(name))) {
        assert.ok(!/youtu/i.test(fs.readFileSync(file, 'utf8')), file);
    }
});

test('every page of the registry which opens in the panel has a guide', () => {
    const routed = DASH_PAGES.filter((page) => page.route);
    const missing = routed.filter((page) => !PANEL_GUIDES.some((guide) => guide.page === page.label)).map((page) => page.label);
    assert.deepEqual(missing, []);
});

test('the guides say what their controls do', () => {
    const pages = PANEL_GUIDES.map((guide) => guide.page);
    assert.equal(new Set(pages).size, pages.length);
    for (const guide of PANEL_GUIDES) {
        assert.ok(guide.about.length > 10, guide.page);
        assert.ok(guide.route.startsWith('/'), guide.page);
        for (const item of guide.items) {
            assert.ok(item.title && item.say.length > 8, `${guide.page} : ${item.at}`);
        }
    }
});

test('another way of a step says what it offers and how to come back, in a few words', () => {
    const others = steps.filter((step) => step.instead);
    assert.ok(others.length >= 2, 'make-table and first-call have one');
    for (const step of others) {
        const way = step.instead;
        for (const key of ['offer', 'button', 'back', 'backButton']) assert.ok(way[key]?.length > 2, `${step.id} : ${key}`);
        for (const line of [way.offer, way.back]) assert.ok(line.length <= 90, `${step.id} : ${line}`);
        if (way.what) assert.ok(way.what.length <= WIDE, `${step.id} : the other what is ${way.what.length} long`);
        for (const line of way.doIt || []) assert.ok(line.length <= 90, `${step.id} : ${line}`);
        const words = [way.offer, way.button, way.back, way.backButton, way.what, ...(way.doIt || [])].join(' ');
        assert.ok(!/API Maker/i.test(words), `${step.id} : ${words}`);
    }
});

test('the tables a database has get their schemas in the small circle, and the first call then only reads them', () => {
    const [p1] = adminSections;
    const make = p1.steps.find((step) => step.id === 'make-table');
    assert.match(make.instead.doIt.join(' '), /Bulk Schema Creation.*Generate Schemas/);
    assert.ok(make.instead.spots.some((spot) => spot.at === '[data-tour="bulk-schema-generate"]'));
    const call = p1.steps.find((step) => step.id === 'first-call');
    assert.equal(call.instead.ownRows, true, 'it opens that way on rows of the person');
    assert.match(call.instead.route, /at_api=SCHEMA_GET_ALL/);
    assert.equal(call.instead.tick.method, 'GET', 'a read finishes it');
    assert.ok(!call.instead.doIt.some((line) => /Generate Data|save/i.test(line)), 'nothing is written on that way');
});

test('an account with no instance : Connect a database ticks once the instance is saved, not at its test', () => {
    const step = adminSections[0].steps.find((one) => one.id === 'connect-database');
    assert.deepEqual(step.noInstance.tick, { kind: 'fact', fact: 'ownInstance' });
    assert.match(step.noInstance.doIt.at(-1), /Save Instance/);
    assert.ok(step.noInstance.spots.some((spot) => spot.at === '[data-tour="instance-save"]'));
    // The key of every kind of database, not the one of MongoDB alone.
    assert.ok(!step.noInstance.doIt.some((line) => /connectionString\.mongodb/.test(line)));
});

test('a step which waits for a page waits for one its person sees', () => {
    const headOf = (url) => url.split(/[?#]/)[0].split('/').filter(Boolean).slice(0, 2).join('/');
    for (const step of allSteps(adminSections).filter((one) => one.tick?.kind === 'route')) {
        const page = DASH_PAGES.find((one) => one.route && headOf(one.route) === headOf(step.tick.route));
        assert.ok(page, `${step.id} : ${step.tick.route} is no page of the registry`);
        // A page some people do not see hides the step with it, through what the step covers.
        if (page.visible) assert.ok((step.covers || []).includes(page.label), `${step.id} waits for ${page.label}, which some people never see`);
    }
});

test('going live ships the work : git carries it, the secrets stay behind', () => {
    const ship = allSteps(adminSections).find((step) => step.id === 'ship-to-production');
    assert.ok(ship, 'a step ships the work to production');
    const words = [ship.what, ...ship.doIt].join(' ');
    for (const needed of [/Pull\b/, /Pull without secret/, /Default secret/]) assert.match(words, needed);
    assert.ok(ship.docs.every((docs) => docs.startsWith('v4/docs/Git/git#')));
    const live = PANEL_PATHS.find((path) => path.id === 'go-live');
    assert.ok(live.steps.indexOf('install-server') < live.steps.indexOf('ship-to-production'), 'the server comes first, then the work');
});
