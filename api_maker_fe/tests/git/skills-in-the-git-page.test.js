/* eslint-disable */
// The skills for AI agents are written by every commit into .agents/skills and .claude/skills (backend :
// `crates/am-core/src/skills.rs`, `Writer::write_skills` of `git/common.rs`) : a few hundred files the first time. The
// Git page lists them under two kinds of their own which say what they are, one row per skill with its files under it,
// ticks them with the others and commits them ; they can not be reverted from the page (the next commit writes them
// again).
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
const M = 'modified, staged', A = 'added, staged', D = 'deleted, staged';

/** The status after an upgrade of the server : its skills changed in both folders, a schema changed. */
function status() {
    return [
        change('src/schemas/orders/orders.config.ts', M, 'Schemas', { itemObjectIdMain: 's1', isRevertSupported: true }),
        change('.agents/skills/am-editing-items/SKILL.md', M, '.agents/skills'),
        change('.agents/skills/am-editing-items/references/hooks.md', A, '.agents/skills'),
        change('.agents/skills/am-editing-items/references/old-part.md', D, '.agents/skills'),
        change('.agents/skills/am-writing-code/references/typescript/scheduler.md', A, '.agents/skills'),
        change('.claude/skills/am-editing-items/SKILL.md', M, '.claude/skills'),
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

test('the kinds of the skills are the folders the backend writes', () => {
    assert.equal(EGitSyncType.AGENTS_SKILLS, '.agents/skills');
    assert.equal(EGitSyncType.CLAUDE_SKILLS, '.claude/skills');
});

test('the skills are two kinds of their own, a row per skill, its files under it', async () => {
    const { component } = page();
    await component.loadStatus();
    const agents = component.groupedGitStatus.find(g => g.type === '.agents/skills');
    assert.ok(agents, 'a group of its own');
    assert.equal(agents.label, 'Skills for AI agents (.agents/skills)');
    assert.equal(agents.count, 4);
    assert.deepEqual(agents.subGroups.map(sub => [sub.name, sub.isStandalone, sub.files.length]), [
        ['am-editing-items', false, 3],
        ['am-writing-code', false, 1],
    ]);
    // Inside the row of its skill, a file is named by its path in the skill.
    assert.deepEqual(agents.subGroups[0].files.map(row => [row.letter, row.path]), [
        ['M', 'SKILL.md'],
        ['A', 'references/hooks.md'],
        ['D', 'references/old-part.md'],
    ]);
    assert.equal(agents.subGroups[1].files[0].path, 'references/typescript/scheduler.md');
    assert.equal(agents.subGroups[0].files[0].fullPath, '.agents/skills/am-editing-items/SKILL.md');
    const claude = component.groupedGitStatus.find(g => g.type === '.claude/skills');
    assert.equal(claude.label, 'Skills for AI agents (.claude/skills)');
    assert.deepEqual(claude.subGroups.map(sub => sub.name), ['am-editing-items']);
    // The other kinds are as before : a file of an item under its item.
    const schemas = component.groupedGitStatus.find(g => g.type === 'Schemas');
    assert.equal(schemas.subGroups[0].files[0].path, 'orders.config.ts');
    // The filter finds them by the name of a skill.
    component.filterText = 'writing-code';
    component.computeGroupedStatus();
    assert.deepEqual(component.groupedGitStatus.map(g => g.type), ['.agents/skills']);
});

test('a new status ticks them, the line above the message names them, the commit carries them', async () => {
    const { component, asked } = page();
    await component.loadStatus();
    assert.ok(component.selectedFiles.some(file => file.filePathOriginal === '.claude/skills/am-editing-items/SKILL.md'));
    assert.deepEqual(component.commitParts.map(part => [part.label, part.count]), [['Schemas', 1], ['Skills (.agents)', 4], ['Skills (.claude)', 1]]);
    component.commitMessage = 'The skills of the new version';
    component.confirmCommit();
    await asked.confirms[0].accept();
    const [, , files] = asked.commits[0];
    assert.equal(files.length, 6);
    assert.ok(files.includes('.agents/skills/am-editing-items/references/old-part.md'), 'a deletion is committed too');
});

test('they can not be reverted from the page : they stay ticked when the others are reverted', async () => {
    const { component } = page();
    await component.loadStatus();
    assert.deepEqual(component.selectedRevertable.map(file => file.filePathOriginal), ['src/schemas/orders/orders.config.ts']);
    assert.match(component.revertTooltip, /5 other selected changes can not be reverted from here/);
});
