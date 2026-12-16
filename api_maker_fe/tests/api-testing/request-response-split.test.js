/* eslint-disable */
// The line between the request and the response of API Testing (src/app/modules/api-info/api-testing/api-list/
// request-response-split.ts) : where it is dragged to, the share of each side, kept by the browser, never a side too
// narrow for its tabs and its editors.
//
//   node --test tests/api-testing/
//
// The file is the real one, its TypeScript transpiled here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const SOURCE = path.join(__dirname, '../../src/app/modules/api-info/api-testing/api-list/request-response-split.ts');
const code = ts.transpileModule(fs.readFileSync(SOURCE, 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    fileName: SOURCE,
}).outputText;
const split = { exports: {} };
new Function('module', 'exports', 'require', code)(split, split.exports, require);
const { clampShare, shareAt, keptShare, requestFlex, SPLIT_DEFAULT, SPLIT_KEY, SPLIT_MIN_PX } = split.exports;

test('the share follows the pointer, each side at least as wide as its tabs need', () => {
    // A row of 1600 pixels which starts at 100 : the pointer at 900 is the middle.
    assert.equal(shareAt(900, 100, 1600), 50);
    assert.equal(shareAt(500, 100, 1600), 25);
    // Not narrower than the narrowest a side gets : 360 of 1600 pixels.
    assert.equal(shareAt(120, 100, 1600), 22.5);
    assert.equal(shareAt(1690, 100, 1600), 77.5);
    assert.ok(1600 * shareAt(0, 100, 1600) / 100 >= SPLIT_MIN_PX);
    // A row too narrow for two of the narrowest sides : a fifth each at least.
    assert.equal(clampShare(5, 600), 20);
    assert.equal(clampShare(99, 600), 80);
    // Nothing to measure : half and half.
    assert.equal(shareAt(10, 0, 0), SPLIT_DEFAULT);
    assert.equal(clampShare(NaN, 1000), SPLIT_DEFAULT);
});

test('the share is kept by the browser, half and half when nothing was', () => {
    assert.equal(keptShare({ getItem: key => (key === SPLIT_KEY ? '37.5' : null) }), 37.5);
    assert.equal(keptShare({ getItem: () => null }), SPLIT_DEFAULT);
    assert.equal(keptShare({ getItem: () => 'not a number' }), SPLIT_DEFAULT);
    assert.equal(keptShare({ getItem: () => '140' }), SPLIT_DEFAULT);
    // A browser which refuses its storage.
    assert.equal(keptShare({ getItem: () => { throw new Error('denied'); } }), SPLIT_DEFAULT);
    assert.equal(keptShare(null), SPLIT_DEFAULT);
});

test('the request takes its share beside the line, the whole row when the response is hidden', () => {
    assert.equal(requestFlex(40, false), '0 0 calc(40% - 3px)');
    assert.equal(requestFlex(40, true), '1 1 100%');
});
