/* eslint-disable */
// Where a scheduler runs (`runOn` of a scheduler) : on one server (the default : the servers share the schedulers), on
// every server once, or once in every runner of every server. The form of a scheduler
// (src/app/modules/api-info/scheduler-man/scheduler-man-w/scheduler-man-form) chooses it with two choices of the app's
// kit, their help behind `?` icons ; the list of schedulers and the Schedule panel say on which servers it runs, and
// which runner each run of a scheduler of every runner ran in.
//
//   node --test tests/
//
// The components are the real ones, their TypeScript transpiled here, with the real forms of Angular ; the services
// they are given are stand-ins. The templates are read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const WINDOW = path.join(ROOT, 'src/app/modules/api-info/scheduler-man/scheduler-man-w');
const FORM = path.join(WINDOW, 'scheduler-man-form/scheduler-man-form.c');
const LIST = path.join(WINDOW, 'scheduler-man-w.c');
const PANEL = path.join(WINDOW, 'scheduler-run-panel/scheduler-run-panel.c');
const RUN_ON = path.join(ROOT, 'src/app/enums/shared/ESchedulerRunOn');

const EFormMode = { ADD: 'ADD', EDIT: 'EDIT', VIEW: 'VIEW' };
const EFormAction = { SAVED: 'SAVED', UPDATED: 'UPDATED' };

function transpiled(file) {
    const source = `${file}.ts`;
    return ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    }).outputText;
}

function run(code, ask) {
    const module = { exports: {} };
    new Function('module', 'exports', 'require', code)(module, module.exports, ask);
    return module.exports;
}

const { ESchedulerRunOn } = run(transpiled(RUN_ON), () => ({}));
const decorator = () => target => target;
const core = {
    Component: decorator, Input: () => () => undefined, Output: () => () => undefined, ViewChild: () => () => undefined,
    ChangeDetectionStrategy: {}, EventEmitter: class { emit() {} subscribe() { return { unsubscribe() {} }; } },
    NgZone: { isInAngularZone: () => true },
};

/** What every component asks for which is not what the test is about. */
function stand_in(id, forms) {
    if (id === '@angular/core') return core;
    if (id === '@angular/forms') return forms || {};
    if (id === 'lodash') return require('lodash');
    if (id.endsWith('/ESchedulerRunOn')) return { ESchedulerRunOn };
    if (id.endsWith('/EFormMode')) return { EFormMode };
    if (id.endsWith('/EFormAction')) return { EFormAction };
    if (id.endsWith('/InterfaceProps')) {
        return {
            ISchedulerProps: { name: 'name', isActive: 'isActive', runOnNativeProcess: 'runOnNativeProcess', runOn: 'runOn', schedulerTimeoutInMinutes: 'schedulerTimeoutInMinutes' },
            IModelBaseProps: { _id: '_id' },
            IGeneralProps: { id: 'id' },
        };
    }
    if (id.endsWith('/environment')) return { environment: {} };
    if (id.endsWith('/types/monaco/monaco')) return { editor: {} };
    if (id.endsWith('/code-languages.s')) return { DEFAULT_CODE_LANGUAGE: 'typescript' };
    if (id.endsWith('/debugger-model')) return { sameOrigin: (_, origin) => origin };
    return {};
}

async function loadForm() {
    // The forms of Angular ask for its compiler outside a build.
    await import('@angular/compiler');
    const forms = await import('@angular/forms');
    const { SchedulerManFormC } = run(transpiled(FORM), id => stand_in(id, forms));
    return { SchedulerManFormC, FormBuilder: forms.FormBuilder };
}
const loaded = loadForm();

/** The form of a scheduler in a mode, with what it sent to the server. `stored` : the scheduler an edit opens. */
async function form(mode, stored) {
    const { SchedulerManFormC, FormBuilder } = await loaded;
    const sent = [];
    const schedulerS = {
        queryOne: async () => stored || {},
        post: body => (sent.push(['post', body]), { toPromise: async () => ({ data: body }) }),
        put: (id, body) => (sent.push(['put', id, body]), { toPromise: async () => ({ data: body }) }),
    };
    const ns = { showSuccess() {}, showErrorFromResponse(error) { throw error; } };
    const constants = { schedulers: { addSuccess: 'added', editSuccess: 'updated' } };
    const authCS = { getUserId: () => 'admin-1', gUser: { _id: 'admin-1' } };
    const eventCenterS = { schedulerSavedAndUpdate: { next() {} } };
    const editors = { setValueInEditor() {} };
    const component = new SchedulerManFormC(new FormBuilder(), ns, schedulerS, editors, constants, authCS, {}, {}, ns, {}, eventCenterS, {}, {}, editors);
    component.data = { mode, formData: stored || {}, eventChannel: { emit() {}, subscribe() { return { unsubscribe() {} }; } } };
    component.createForm();
    component.editorSchedulers = { getValue: () => 'export default 1;' };
    // The editor of the code is no part of what is tested.
    component.applyEditorLanguage = async () => {};
    return { component, sent };
}

test('a new scheduler runs on one server ; every server runs it once, or once in each of its runners', async () => {
    const { component } = await form(EFormMode.ADD);
    assert.equal(component.runOn, ESchedulerRunOn.ONE_SERVER);
    assert.equal(component.onEveryServer, false);
    component.setEveryServer(true);
    assert.equal(component.runOn, ESchedulerRunOn.EVERY_SERVER, 'once on each server first');
    assert.equal(component.onEveryServer, true);
    component.setPerRunner(true);
    assert.equal(component.runOn, ESchedulerRunOn.EVERY_RUNNER);
    // Every server again keeps every runner ; one server goes back to one.
    component.setEveryServer(true);
    assert.equal(component.runOn, ESchedulerRunOn.EVERY_RUNNER);
    component.setPerRunner(false);
    assert.equal(component.runOn, ESchedulerRunOn.EVERY_SERVER);
    component.setEveryServer(false);
    assert.equal(component.runOn, ESchedulerRunOn.ONE_SERVER);
    assert.equal(component.onEveryServer, false);
});

test('a scheduler which is only viewed keeps where it runs', async () => {
    const { component } = await form(EFormMode.VIEW);
    component.form.get('runOn').setValue(ESchedulerRunOn.EVERY_SERVER);
    component.setEveryServer(false);
    component.setPerRunner(true);
    assert.equal(component.runOn, ESchedulerRunOn.EVERY_SERVER);
});

test('where it runs is saved, and a change of it is a change the Schedule panel says is not saved yet', async () => {
    const stored = { _id: 'sch-1', guid: 'g-1', name: 'sync', isActive: true, intervalArr: [], versions: [] };
    const { component, sent } = await form(EFormMode.EDIT, stored);
    await component.updateEditCommon();
    // A scheduler saved before it could say where it runs runs on one server.
    assert.equal(component.runOn, ESchedulerRunOn.ONE_SERVER);
    assert.equal(component.isScheduleUnsaved, false);
    component.setEveryServer(true);
    component.setPerRunner(true);
    assert.equal(component.isScheduleUnsaved, true, 'the panel says the form shows what is not saved');
    await component.save(false);
    const [kind, id, body] = sent[0];
    assert.deepEqual([kind, id, body.runOn], ['put', 'sch-1', ESchedulerRunOn.EVERY_RUNNER]);
    assert.equal(component.isScheduleUnsaved, false, 'saved');

    const added = await form(EFormMode.ADD);
    added.component.form.patchValue({ name: 'nightly', isActive: false });
    await added.component.save(false);
    assert.equal(added.sent[0][1].runOn, ESchedulerRunOn.ONE_SERVER, 'a new one says it runs on one server');
});

/** Every element of a parsed template, depth first. */
function elements(nodes, found = []) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.attributes) found.push(node);
        elements(node.children, found);
        if (node.branches) for (const branch of node.branches) elements(branch.children, found);
    }
    return found;
}

test('the choices are the buttons of the app, their help behind ? icons, the second one there for every server only', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${FORM}.html`;
    const html = fs.readFileSync(file, 'utf8');
    const parsed = parseTemplate(html, file);
    assert.deepEqual(parsed.errors || [], []);
    const all = elements(parsed.nodes);
    const hook = name => all.find(element => element.attributes.some(attribute => attribute.name === 'data-test' && attribute.value === name));
    for (const name of ['sch-run-on', 'sch-runs-per-server']) {
        const group = hook(name);
        assert.ok(group, name);
        assert.ok(group.attributes.find(attribute => attribute.name === 'class').value.includes('btn-group btn-group-sm'), name);
    }
    for (const name of ['sch-run-one', 'sch-run-every', 'sch-run-per-server', 'sch-run-per-runner']) {
        const button = hook(name);
        assert.ok(button, name);
        assert.equal(button.name, 'button');
        // The chosen one is primary, the others outlined : the choice of a few of the app.
        const classes = button.inputs.find(input => input.name === 'ngClass');
        assert.ok(classes && /btn-primary/.test(classes.value.source) && /btn-outline-secondary/.test(classes.value.source), name);
        assert.ok(button.inputs.some(input => input.name === 'disabled'), `${name} : not in a view`);
    }
    // The help of each choice is behind a ? icon, worded for a person.
    for (const name of ['sch-run-on-help', 'sch-runs-per-server-help']) {
        const help = hook(name);
        assert.ok(help, name);
        assert.ok(help.attributes.find(attribute => attribute.name === 'tabindex'), `${name} : reached with the keyboard`);
        assert.ok(help.attributes.find(attribute => attribute.name === 'aria-label'), name);
        const icon = help.children.find(child => child.name === 'i');
        assert.ok(icon.attributes.find(attribute => attribute.name === 'class').value.includes('fa-question-circle'), name);
    }
    const tip = hook('sch-runs-per-server-help').attributes.find(attribute => attribute.name === 'pTooltip').value;
    for (const words of ['Once per server', 'Once per runner', 'processor cores', 'g.req.scheduler.worker', 'g.sys.system.getLock', 'Run Native']) {
        assert.ok(tip.includes(words), words);
    }
    // The runs of each server : only for a scheduler of every server.
    const perServer = html.slice(html.lastIndexOf('<div', html.indexOf('data-test="sch-runs-per-server"')), html.indexOf('data-test="sch-runs-per-server"'));
    assert.ok(html.includes('<div *ngIf="onEveryServer" class="form-group row">'));
    assert.ok(perServer.length > 0);
    // No hint text under the choices : their words are behind the icons.
    const block = html.slice(html.indexOf('data-test="sch-run-on"'), html.indexOf('<!-- Active -->'));
    assert.ok(!/class="[^"]*small[^"]*text-info/.test(block) && !/form-text/.test(block));
    // Light and dark : the kit's classes, no colours of its own.
    const styles = fs.readFileSync(`${FORM}.scss`, 'utf8');
    const own = styles.slice(styles.indexOf('.sch-choice'));
    assert.ok(!/#[0-9a-f]{3,6}\b|rgb\(/i.test(own), 'no colour of its own');
});

test('the list says which servers run a scheduler of every server', async () => {
    const { SchedulerManWC } = run(transpiled(LIST), id => stand_in(id));
    const one = { serverId: 'a:48246', serverName: 'server-a', address: 'http://10.0.0.5:48246' };
    const two = { serverId: 'b:48246', serverName: 'server-b', address: '' };
    const page = {
        runningOnMap: {
            single: one,
            every: { ...one, runOn: ESchedulerRunOn.EVERY_SERVER, servers: [one, two] },
            runners: { ...two, runOn: ESchedulerRunOn.EVERY_RUNNER, servers: [two] },
        },
    };
    const text = id => SchedulerManWC.prototype.runningOnText.call(page, id);
    const tip = id => SchedulerManWC.prototype.runningOnTip.call(page, id);
    assert.equal(text('single'), 'server-a');
    assert.equal(text('every'), '2 servers');
    assert.equal(text('runners'), 'server-b');
    assert.equal(text('nowhere'), '');
    assert.equal(tip('single'), 'Runs on server-a (a:48246 · http://10.0.0.5:48246)');
    assert.equal(tip('every'), 'Runs on server-a (a:48246 · http://10.0.0.5:48246), server-b (b:48246)');
    assert.equal(tip('runners'), 'Runs on server-b (b:48246), once in each runner');

    const html = fs.readFileSync(`${LIST}.html`, 'utf8');
    const { parseTemplate } = await import('@angular/compiler');
    assert.deepEqual(parseTemplate(html, `${LIST}.html`).errors || [], []);
    for (const hook of ['sch-chip-every-server', 'sch-chip-every-runner', 'sch-running-on']) assert.ok(html.includes(`data-test="${hook}"`), hook);
    // Where it runs is said in the Server column of the full view (the name keeps its room), in the name cell otherwise
    assert.equal(html.match(/data-test="sch-chip-every-runner"/g).length, 1, 'one template of the chip');
    assert.equal(html.match(/ngTemplateOutlet="runOnChip/g).length, 2, 'the Server column and the name cell');
    assert.match(html, /<ng-container \*ngIf="!isFullView">\s*<ng-container \*ngTemplateOutlet="runOnChip/);
});

test('the Schedule panel says on which servers and in which runner each run ran', async () => {
    const { SchedulerRunPanelC } = run(transpiled(PANEL), id => {
        if (id.endsWith('scheduler-run-panel.helpers')) return {};
        return stand_in(id);
    });
    const where = run => SchedulerRunPanelC.prototype.whereOf.call({}, run);
    assert.equal(where({ serverName: 'server-a' }), '', 'a scheduler of one server');
    assert.equal(where({ runOn: ESchedulerRunOn.ONE_SERVER, serverName: 'server-a' }), '');
    assert.equal(where({ runOn: ESchedulerRunOn.EVERY_SERVER, serverName: 'server-a' }), 'server-a');
    assert.equal(where({ runOn: ESchedulerRunOn.EVERY_RUNNER, serverId: 'b:48246', runnerIndex: 2, runners: 8 }), 'b:48246 · runner 3 of 8');
    assert.equal(where({ runOn: ESchedulerRunOn.EVERY_RUNNER, serverName: 'server-a', runnerIndex: 0, runners: 10 }), 'server-a · runner 1 of 10');

    const getter = name => Object.getOwnPropertyDescriptor(SchedulerRunPanelC.prototype, name).get;
    const servers = [
        { serverId: 'a:48246', serverName: 'server-a', address: 'http://10.0.0.5:48246' },
        { serverId: 'b:48246', serverName: 'server-b', address: '' },
    ];
    const every = { info: { runOn: ESchedulerRunOn.EVERY_RUNNER, runningOn: servers[0], runningOnServers: servers } };
    assert.equal(getter('runningOnText').call(every), 'every server (2)');
    assert.equal(getter('runningOnTip').call(every), 'Every server runs it at each moment, once in each runner of each : server-a (a:48246 · http://10.0.0.5:48246), server-b (b:48246).');
    const single = { info: { runOn: ESchedulerRunOn.ONE_SERVER, runningOn: servers[1] } };
    assert.equal(getter('runningOnText').call(single), 'server-b');
    assert.equal(getter('runningOnTip').call(single), 'Server b:48246 holds this scheduler and fires its intervals.');
    assert.equal(getter('runningOnText').call({ info: {} }), 'a server');
    assert.match(getter('waitingTip').call({ info: { runOn: ESchedulerRunOn.EVERY_SERVER } }), /Every server starts it/);
    assert.match(getter('waitingTip').call({ info: {} }), /The servers share the schedulers/);

    const html = fs.readFileSync(`${PANEL}.html`, 'utf8');
    const { parseTemplate } = await import('@angular/compiler');
    assert.deepEqual(parseTemplate(html, `${PANEL}.html`).errors || [], []);
    assert.ok(html.includes('{{ run.where }}'));
    // The server and the runner of a run : a line of their own, never after the interval on the line of the time
    assert.equal(html.match(/class="sr-past-where"/g).length, 2, 'a run going on and a run done');
    assert.ok(!/sr-past-note[^>]*>[^<]*run\.label[^<]*<\/ng-container><ng-container \*ngIf="run\.where"/.test(html));
});
