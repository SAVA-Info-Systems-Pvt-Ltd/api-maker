/* eslint-disable */
// The history of the pulls of the Git page (src/app/modules/utility/git/services/git-insights.s.ts) : the branch of
// each pull is read from its log, "Git pull successfully done of branch 'dev'.". The log of a pull of a branch API
// Maker 3 wrote says more on the lines after that one (the parts not pulled, the packages named) : the branch is still
// the one of its first line, or the page says "never pulled here" of the branch it just pulled, and "Nothing pulled
// into this account yet" after the next sign in.
//
//   node --test tests/
//
// The service is the real one, its TypeScript transpiled here ; what it imports is a stand-in.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const SERVICE = path.join(ROOT, 'src/app/modules/utility/git/services/git-insights.s');

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const ask = id => {
        if (id === '@angular/core') return { Injectable: () => target => target };
        if (id.endsWith('/EAmSystemLogType')) return { EAmSystemLogType: { GIT_PULL_HISTORY: 'GIT_PULL_HISTORY' } };
        if (id.endsWith('/environments/environment')) return { environment: { BE_HOST_PORT: 'http://server' } };
        return {};
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { GitInsightsS } = load(SERVICE);
const service = new GitInsightsS({}, {}, {});

/** A row of the history as the server writes it (am_system_logs, GIT_PULL_HISTORY). */
const pull = (logStr, createdAt, successOfImageBuild = true) => ({ systemLogType: 'GIT_PULL_HISTORY', logStr, createdAt, successOfImageBuild, errorStr: '' });

test('a pull says its branch on the first line of its log', () => {
    const history = service.summarizePullHistory([
        pull("Git pull successfully done of branch 'dev'.", '2026-10-24T05:40:00Z'),
        pull("Git pull successfully done of branch 'dev'.", '2026-10-23T05:40:00Z'),
        pull("Git pull successfully done of branch 'main'.", '2026-10-22T05:40:00Z'),
    ]);
    assert.deepEqual(Object.keys(history.byBranch), ['dev', 'main']);
    assert.equal(history.byBranch.dev.count, 2);
    assert.equal(history.last.branch, 'dev');
});

test('a failed pull is counted, and names no branch', () => {
    const history = service.summarizePullHistory([pull('Error : the branch could not be read', '2026-10-24T05:43:14Z', false)]);
    assert.equal(history.failed, 1);
    assert.deepEqual(history.byBranch, {});
    assert.equal(history.last.branch, '');
});
