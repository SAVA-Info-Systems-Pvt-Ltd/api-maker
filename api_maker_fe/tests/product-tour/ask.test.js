/* eslint-disable */
// The first question : once, on the dashboard, to a person it is noted for, never over the Database Migration dialog.
//
//   node --test tests/product-tour/ask.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { load } = require('../support/loader');

const { isExplainKey, shouldAsk } = load('src/app/shared/c/product-tour/tour-ask-rule.ts');

const at = (more = {}) => ({ root: false, url: '/dashboard/welcome', migrationOpen: false, ...more });

test('a new person is asked on the dashboard', () => {
    assert.equal(shouldAsk({ ask: true }, at()), true);
    assert.equal(shouldAsk({ ask: true }, at({ url: '/dashboard/welcome?x=1' })), true);
});

test('the question comes once', () => {
    assert.equal(shouldAsk({ ask: false }, at()), false, 'it was answered');
    assert.equal(shouldAsk({}, at()), false, 'an account from before the tour');
    assert.equal(shouldAsk(undefined, at()), false);
});

test('it waits for the migration dialog : the next load asks', () => {
    assert.equal(shouldAsk({ ask: true }, at({ migrationOpen: true })), false);
    assert.equal(shouldAsk({ ask: true }, at()), true);
});

test('it never comes for the root user, or when the tour is off', () => {
    assert.equal(shouldAsk({ ask: true }, at({ root: true })), false);
    assert.equal(shouldAsk({ ask: true, off: true }, at()), false);
});

test('it waits for the dashboard', () => {
    assert.equal(shouldAsk({ ask: true }, at({ url: '/utility/git/main' })), false);
});

test('the ? key means Explain mode, but never in what takes text', () => {
    const page = { closest: () => null };
    const field = { closest: () => ({}) };
    assert.equal(isExplainKey({ key: '?', target: page }), true);
    assert.equal(isExplainKey({ key: '?', target: field }), false);
    assert.equal(isExplainKey({ key: '/', target: page }), false);
    assert.equal(isExplainKey({ key: '?', metaKey: true, target: page }), false);
    assert.equal(isExplainKey({ key: '?', target: null }), true);
});
