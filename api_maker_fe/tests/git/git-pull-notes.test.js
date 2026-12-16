/* eslint-disable */
// What else a pull did for a branch (src/app/modules/utility/git) : the server says it when the pull ends (`notes` of
// the event `FINISHED`), and the panel of the pull lists it once the pull is over.
//
//   node --test tests/
//
// The service is the real one, its TypeScript transpiled here ; what it imports is a stand-in. The template of the
// panel is read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const SERVICE = path.join(ROOT, 'src/app/modules/utility/git/services/git-pull.s');
const PANEL = path.join(ROOT, 'src/app/modules/utility/git/git-pull-panel/git-pull-panel.c');

const ENUMS = {
    EGitPullEventType: { STAGE: 'STAGE', LOG: 'LOG', FINISHED: 'FINISHED' },
    EGitPullStage: { QUEUED: 'QUEUED', COMPLETED: 'COMPLETED', FAILED: 'FAILED', MIGRATION_SCRIPTS: 'MIGRATION_SCRIPTS' },
    EGitSyncMode: { SYNC_ALL: 'SYNC_ALL', SYNC_WITHOUT_SECRET: 'SYNC_WITHOUT_SECRET' },
};

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const ask = id => {
        if (id === '@angular/core') return { Injectable: () => target => target };
        if (id === 'rxjs') return { Subscription: class {} };
        if (id.endsWith('schema-types/types')) return ENUMS;
        return {};
    };
    new Function('module', 'exports', 'require', 'window', outputText)(module, module.exports, ask, { crypto: { randomUUID: () => 'the-pull' } });
    return module.exports;
}

const { GitPullS } = load(SERVICE);

/** The services made by a test : their timers (the clock of a running pull) are stopped when it ends. */
const made = [];
test.afterEach(() => {
    while (made.length) made.pop().ngOnDestroy();
});

/** The service of a page, with what it was told : the toasts, and the events of the pulls of the account. */
function page() {
    const toasts = [];
    let onEvent;
    const ns = {
        showSuccess: text => toasts.push(['success', text]),
        showError: text => toasts.push(['error', text]),
        showInfo: text => toasts.push(['info', text]),
        showWarning: text => toasts.push(['warning', text]),
    };
    const eventCenter = { gitPullProgress: { subscribe: fn => { onEvent = fn; return { unsubscribe() {} }; } } };
    const pull = new GitPullS({}, { gUser: { gitBranch: 'master' } }, ns, { git: {} }, {}, eventCenter, { cachedCommonTypes: new Map() });
    made.push(pull);
    return { pull, toasts, emit: progress => onEvent(progress) };
}

const NOTES = ["⚠ Custom APIs 'Get Order' had the guid of another item of its part in the branch (01KP1) : it got its own (01KP2), which the next commit writes to the branch."];

test('a pull which saved items with a change : the notes are kept, nobody is told at once', () => {
    const { pull, toasts, emit } = page();
    pull.begin('SYNC_ALL', 'master');
    assert.deepEqual(pull.notes, []);
    emit({ pullId: 'the-pull', eventType: 'FINISHED', success: true, message: 'done', notes: NOTES });
    assert.deepEqual(pull.notes, NOTES);
    assert.deepEqual(toasts, []);
});

test('a pull with nothing to say : no notes', () => {
    const { pull, toasts, emit } = page();
    pull.begin('SYNC_ALL', 'master');
    emit({ pullId: 'the-pull', eventType: 'FINISHED', success: true, message: 'done', notes: [] });
    assert.deepEqual([pull.notes, toasts], [[], []]);
    // A server which says nothing of it.
    emit({ pullId: 'the-pull', eventType: 'FINISHED', success: true, message: 'done' });
    assert.deepEqual([pull.notes, toasts], [[], []]);
});

test('the pull of another session : the panel lists its notes too', () => {
    const { pull, toasts, emit } = page();
    emit({ pullId: 'theirs', eventType: 'STAGE', stage: 'QUEUED', message: 'accepted', branch: 'master' });
    assert.equal(pull.isForeign, true);
    emit({ pullId: 'theirs', eventType: 'FINISHED', success: true, message: 'done', notes: NOTES });
    assert.deepEqual(pull.notes, NOTES);
    assert.deepEqual(toasts, []);
});

test('a new pull starts without the notes of the last one', () => {
    const { pull, emit } = page();
    pull.begin('SYNC_ALL', 'master');
    emit({ pullId: 'the-pull', eventType: 'FINISHED', success: true, notes: NOTES });
    pull.phase = 'DONE';
    pull.begin('SYNC_ALL', 'master');
    assert.deepEqual(pull.notes, []);
});

test('the panel : its notes show once the pull is over, one line each', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${PANEL}.html`;
    const parsed = parseTemplate(fs.readFileSync(file, 'utf8'), file);
    assert.deepEqual(parsed.errors || [], []);
    const found = [];
    const walk = (nodes, condition) => {
        for (const node of nodes || []) {
            // `*ngIf` on an element is a template around it.
            const ngIf = node.templateAttrs?.find(o => o.name === 'ngIf');
            const here = ngIf ? ngIf.value.source : condition;
            // The element itself (`name`), not the template `*ngIf` puts around it (`tagName`), which carries its attributes too.
            if (typeof node.name === 'string' && node.attributes?.some(o => o.name === 'class' && o.value.split(' ').includes('gp-notes'))) found.push({ node, condition: here });
            walk(node.children, here);
        }
    };
    walk(parsed.nodes);
    assert.equal(found.length, 1);
    assert.equal(found[0].condition.replace(/\s+/g, ' '), "pull.phase !== 'RUNNING' && pull.notes.length");
    assert.ok(fs.readFileSync(file, 'utf8').includes('let note of pull.notes'));
});
