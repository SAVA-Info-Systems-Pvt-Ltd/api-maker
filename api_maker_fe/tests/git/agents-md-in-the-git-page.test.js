/* eslint-disable */
// AGENTS.md, the guide for AI agents, is written by every commit (backend : `crates/am-core/src/git/agents_md.rs`) :
// the Git page lists its change under a kind of its own which says what the file is for, ticks it with the others, and
// commits it ; it can not be reverted from the page (the next commit would write it again).
//
//   node --test tests/
//
// The TypeScript of the page is transpiled and run as it is : Angular and the services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/app/modules/utility/git/git-page/git-page.c');

const decorator = () => () => undefined;
/** Whatever is asked of it : a module the page only names in types, or only uses on paths this test does not take. */
const anything = () => new Proxy(function () {}, { get: (target, key) => (key === '__esModule' ? false : anything()), apply: () => anything(), construct: () => anything() });
const STAND_INS = {
    '@angular/core': { Component: () => target => target, ViewChild: decorator, HostListener: decorator, ElementRef: class {} },
};
const moment = () => ({ format: () => '03:08 PM', fromNow: () => 'a moment ago', isValid: () => true });
const GLOBALS = { moment, navigator: { platform: 'MacIntel' } };

const loaded = new Map();

function load(file) {
    const source = file.endsWith('.ts') ? file : `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        if (STAND_INS[id]) return STAND_INS[id];
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : null;
        if (base && fs.existsSync(`${base}.ts`) && !/schema-types|\.c$|\.s$|-c\.s$|monaco/.test(base)) return load(base);
        return anything();
    };
    new Function('module', 'exports', 'require', ...Object.keys(GLOBALS), outputText)(module, module.exports, ask, ...Object.values(GLOBALS));
    return module.exports;
}

const { GitPageC } = load(PAGE);
const { EGitSyncType } = load(path.join(ROOT, 'src/app/enums/shared/git/EGitSyncType'));

const change = (filePathOriginal, gitStatus, gitSyncTypeMain, extra = {}) => ({
    filePathOriginal, filePath: filePathOriginal.replace(/^src\//, ''), gitStatus, gitSyncTypeMain, isRevertSupported: false, ...extra,
});
const M = 'modified, staged', A = 'added, staged';

/** The first status of a repository made before API Maker wrote AGENTS.md : the guide is added, a schema changed. */
function status() {
    return [
        change('src/schemas/orders/orders.config.ts', M, 'Schemas', { itemObjectIdMain: 's1', isRevertSupported: true }),
        change('AGENTS.md', A, 'AGENTS.md'),
    ];
}

function page() {
    const asked = { commits: [], confirms: [], successes: [] };
    const gitS = {
        getGitStatus: async () => status(),
        commitChangesToBranch: async (...args) => { asked.commits.push(args); return { ok: true }; },
        revertGitChanges: async () => [],
    };
    const ns = { showWarning: () => undefined, showInfo: () => undefined, showSuccess: m => asked.successes.push(m), showErrorFromResponse: (e) => { throw e; } };
    const confirmationService = { confirm: (options) => asked.confirms.push(options) };
    const pull = { isRunning: false, dismiss: () => undefined };
    const cs = { git: { revertConfirmation: file => `Revert ${file}?`, revertConfirmationAll: count => `Revert ${count} items?` } };
    const component = new GitPageC(pull, { gUser: {} }, {}, {}, {}, cs, {}, ns, confirmationService, gitS, {}, {});
    component.workingBranch = 'main';
    return { component, asked };
}

test('the kind of the guide is the name of the file the backend writes', () => {
    assert.equal(EGitSyncType.AGENTS_MD, 'AGENTS.md');
});

test('AGENTS.md is a kind of its own, which says what the file is for', async () => {
    const { component } = page();
    await component.loadStatus();
    const group = component.groupedGitStatus.find(g => g.type === 'AGENTS.md');
    assert.ok(group, 'a group of its own');
    assert.equal(group.label, 'AGENTS.md (guide for AI agents)');
    assert.equal(group.count, 1);
    assert.equal(group.subGroups.length, 1);
    assert.equal(group.subGroups[0].isStandalone, true, 'a file which is no item of the database');
    assert.equal(group.rows[0].letter, 'A');
    assert.equal(group.rows[0].path, 'AGENTS.md', 'the path the UI tests find it by');
    // The filter finds it by its name.
    component.filterText = 'agents';
    component.computeGroupedStatus();
    assert.deepEqual(component.groupedGitStatus.map(g => g.type), ['AGENTS.md']);
});

test('a new status ticks it, the line above the message names it, the commit carries it', async () => {
    const { component, asked } = page();
    await component.loadStatus();
    assert.ok(component.selectedFiles.some(file => file.filePathOriginal === 'AGENTS.md'), 'ticked like the other changes');
    assert.deepEqual(component.commitParts.map(part => [part.label, part.count]), [['Schemas', 1], ['AGENTS.md', 1]]);
    assert.equal(component.commitSummaryTitle, 'Commits all 2 changes : Schemas 1 · AGENTS.md 1');
    component.commitMessage = 'The guide for AI agents';
    component.confirmCommit();
    await asked.confirms[0].accept();
    const [, , files] = asked.commits[0];
    assert.deepEqual(files.sort(), ['AGENTS.md', 'src/schemas/orders/orders.config.ts']);
});

test('it can not be reverted from the page : it stays ticked when the others are reverted', async () => {
    const { component } = page();
    await component.loadStatus();
    assert.deepEqual(component.selectedRevertable.map(file => file.filePathOriginal), ['src/schemas/orders/orders.config.ts']);
    assert.match(component.revertTooltip, /1 other selected change can not be reverted from here/);
});
