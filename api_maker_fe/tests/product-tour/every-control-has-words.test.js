/* eslint-disable */
// Layer 3 of the tour : Explain mode says what a control does from the page itself, so every control of every template
// carries words : visible text, a tooltip, an `aria-label` or a `title`. A new button without words fails here.
//
//   node --test tests/product-tour/every-control-has-words.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { ROOT, allTemplates } = require('./tour-content');

/** A real text, or something bound which draws one. */
function saysSomething(node) {
    if (node.value !== undefined && typeof node.value === 'string') return node.value.trim().length > 0;
    return node.value !== undefined && !node.name; // a bound text : {{ … }}
}

const WORDS = ['ptooltip', 'aria-label', 'title', 'attr.aria-label', 'attr.title', 'data-tip'];

function hasWordsInAttributes(element) {
    const names = [...element.attributes, ...element.inputs, ...(element.references || [])].map((one) => (one.name || '').toLowerCase());
    return names.some((name) => WORDS.includes(name));
}

function hasText(element) {
    return (element.children || []).some((child) => {
        if (child.value !== undefined && child.name === undefined) return saysSomething(child);
        if (child.constructor.name === 'BoundText') return true;
        if (child.children) return hasText(child) || (child.attributes ? hasWordsInAttributes(child) : false);
        return false;
    });
}

/** Whether an element is a control of a person : a button, a link, or what says it is a button. */
function isControl(element) {
    if (element.attributes?.some((one) => one.name === 'aria-hidden' && one.value === 'true')) return false;
    if (element.name === 'button') return true;
    if (element.name === 'a') return [...element.attributes, ...element.inputs, ...element.outputs].some((one) => ['href', 'routerLink', 'click', 'attr.href'].includes(one.name));
    return element.attributes?.some((one) => one.name === 'role' && one.value === 'button');
}

function walk(nodes, found) {
    for (const node of nodes) {
        if (node.name !== undefined && node.attributes && isControl(node) && !hasWordsInAttributes(node) && !hasText(node)) found.push(node);
        if (node.children) walk(node.children, found);
    }
}

test('every control of the panel has words', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const silent = [];
    for (const file of allTemplates()) {
        const { nodes } = parseTemplate(fs.readFileSync(file, 'utf8'), file, { preserveWhitespaces: false });
        const found = [];
        walk(nodes || [], found);
        for (const element of found) {
            silent.push(`${path.relative(ROOT, file)}:${element.sourceSpan.start.line + 1}`);
        }
    }
    assert.deepEqual(silent, [], 'controls without words');
});
