/* eslint-disable */
// A `title` of the panel shows as the tooltip of the top bar (PrimeNG's, below the control), never as the grey box of
// the browser (src/app/shared/title-tooltips.ts). In node with jsdom : jsdom lays nothing out, so sizes are given by
// hand where the place of a tooltip is checked.
//
//   node --test tests/tooltip/title-tooltips.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { JSDOM } = require('jsdom');
const { load } = require('../support/loader');

const dom = new JSDOM('<!DOCTYPE html><body></body>');
const { window } = dom;
Object.assign(global, {
    window,
    document: window.document,
    Element: window.Element,
    Node: window.Node,
    MutationObserver: window.MutationObserver,
});

const zIndexes = [];
const stand = {
    'primeng/dom': { DomHandler: { fadeIn: (element) => { element.style.opacity = '1'; } } },
    'primeng/utils': { ZIndexUtils: { set: (key, element, base) => zIndexes.push([key, base]), clear: () => zIndexes.pop() } },
};
const tips = load('src/app/shared/title-tooltips.ts', stand);
tips.drawTitlesAsTooltips();
tips.drawTitlesAsTooltips(); // a second call adds no second set of listeners

test.after(() => window.close());

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function page(html) {
    document.body.innerHTML = html;
}

function over(element, init = {}) {
    element.dispatchEvent(new window.MouseEvent('mouseover', { bubbles: true, clientX: 10, clientY: 10, ...init }));
}

function leaveWindow(element) {
    element.dispatchEvent(new window.MouseEvent('mouseout', { bubbles: true, relatedTarget: null }));
}

const shown = () => document.querySelector('body > [role="tooltip"]');

test('a title shows as the tooltip of PrimeNG, and the box of the browser does not', () => {
    page('<span id="tool" class="ide-tool" title="Show the file of the tab in the explorer"><i id="glyph"></i></span><p id="away">text</p>');
    const tool = document.getElementById('tool');
    over(document.getElementById('glyph'));

    const box = shown();
    assert.ok(box, 'a tooltip on the page');
    assert.match(box.className, /\bp-tooltip\b/);
    assert.match(box.className, /\bp-component\b/);
    assert.match(box.className, /\bp-tooltip-(bottom|top)\b/);
    assert.equal(box.querySelector('.p-tooltip-arrow') !== null, true);
    assert.equal(box.querySelector('.p-tooltip-text').textContent, 'Show the file of the tab in the explorer');
    assert.equal(tool.getAttribute('title'), '', 'an empty title : the browser draws nothing');
    assert.equal(tool.getAttribute('data-title-shown'), 'Show the file of the tab in the explorer');
    assert.deepEqual(zIndexes.at(-1), ['tooltip', 1100]);

    over(document.getElementById('away'));
    assert.equal(shown(), null);
    assert.equal(tool.getAttribute('title'), 'Show the file of the tab in the explorer', 'given back');
    assert.equal(tool.hasAttribute('data-title-shown'), false);
    assert.equal(zIndexes.length, 0);
});

test('moving inside the element keeps its one tooltip ; the pointer leaving the window takes it away', () => {
    page('<button id="b" title="Save"><i id="i1"></i><i id="i2"></i></button>');
    over(document.getElementById('i1'));
    const first = shown();
    over(document.getElementById('i2'));
    assert.equal(shown(), first);
    assert.equal(document.querySelectorAll('[role="tooltip"]').length, 1);
    leaveWindow(document.getElementById('i2'));
    assert.equal(shown(), null);
    assert.equal(document.getElementById('b').getAttribute('title'), 'Save');
});

test('the nearest title wins, as in the browser ; an empty one shows nothing', () => {
    page('<div id="row" title="Row"><span id="cell" title="Cell"></span><span id="blank" title=""></span></div>');
    over(document.getElementById('cell'));
    assert.equal(shown().textContent, 'Cell');
    assert.equal(document.getElementById('row').getAttribute('title'), 'Row', 'the outer title untouched');

    over(document.getElementById('row'));
    assert.equal(shown().textContent, 'Row');
    assert.equal(document.getElementById('cell').getAttribute('title'), 'Cell');

    over(document.getElementById('blank'));
    assert.equal(shown(), null);
    assert.equal(document.getElementById('row').getAttribute('title'), 'Row');
});

test('a pTooltip on the way shows alone : the title shows nothing', () => {
    page('<div id="cell" title="Whole text"><i id="icon" data-tip="Copy"></i></div>');
    over(document.getElementById('icon'));
    assert.equal(shown(), null);
    assert.equal(document.getElementById('cell').getAttribute('title'), '', 'no box of the browser beside PrimeNG\'s');
    over(document.body);
    assert.equal(document.getElementById('cell').getAttribute('title'), 'Whole text');
});

test('a title the page writes while it shows : its words show, and it stays the page\'s', async () => {
    page('<span id="s" title="Saving"></span><p id="away"></p>');
    const s = document.getElementById('s');
    over(s);
    s.setAttribute('title', 'Saved at 10:42');
    await settle();
    assert.equal(shown().textContent, 'Saved at 10:42');
    assert.equal(s.getAttribute('title'), '');
    over(document.getElementById('away'));
    assert.equal(s.getAttribute('title'), 'Saved at 10:42');

    // taken away by the page : not given back
    over(s);
    s.removeAttribute('title');
    await settle();
    assert.equal(shown(), null);
    over(document.getElementById('away'));
    assert.equal(s.hasAttribute('title'), false);

    // changed just as the pointer leaves, before the watcher saw it : the page's own words stay
    s.setAttribute('title', 'One');
    over(s);
    s.setAttribute('title', 'Two');
    over(document.getElementById('away'));
    assert.equal(s.getAttribute('title'), 'Two');
});

test('a click or a scroll hides it until the pointer comes back, and the box of the browser still does not show', () => {
    page('<div id="list"><button id="b" title="Delete"></button></div><p id="away"></p>');
    const b = document.getElementById('b');
    over(b);
    b.dispatchEvent(new window.MouseEvent('mousedown', { bubbles: true }));
    assert.equal(shown(), null);
    assert.equal(b.getAttribute('title'), '');
    over(b);
    assert.equal(shown(), null, 'the same element : still hidden');

    over(document.getElementById('away'));
    over(b);
    assert.ok(shown());
    // a scroll of something else : kept
    document.getElementById('away').dispatchEvent(new window.Event('scroll'));
    assert.ok(shown());
    document.getElementById('list').dispatchEvent(new window.Event('scroll'));
    assert.equal(shown(), null);
    over(document.getElementById('away'));
    assert.equal(b.getAttribute('title'), 'Delete');
});

test('no tooltip during a drag', () => {
    page('<span id="s" title="Path"></span>');
    over(document.getElementById('s'), { buttons: 1 });
    assert.equal(shown(), null);
    assert.equal(document.getElementById('s').getAttribute('title'), '');
    over(document.body);
    assert.equal(document.getElementById('s').getAttribute('title'), 'Path');
});

test('an element taken out of the page under the pointer takes its tooltip away', async () => {
    page('<span id="s" title="Gone soon"></span>');
    over(document.getElementById('s'));
    document.getElementById('s').remove();
    await new Promise((resolve) => setTimeout(resolve, 300));
    assert.equal(shown(), null);
});

test('a bar of an SVG chart : its <title> shows the same, its words out of it meanwhile', () => {
    page('<svg><rect id="bar"><title>10:42 : 12 allowed</title></rect></svg><p id="away"></p>');
    const bar = document.getElementById('bar');
    over(bar);
    assert.equal(shown().textContent, '10:42 : 12 allowed');
    assert.equal(bar.querySelector('title').textContent, '');
    over(document.getElementById('away'));
    assert.equal(bar.querySelector('title').textContent, '10:42 : 12 allowed');
});

test('below the element as in the top bar, above when the room below is short, inside the window', () => {
    Object.defineProperty(document.documentElement, 'clientWidth', { configurable: true, value: 1280 });
    Object.defineProperty(document.documentElement, 'clientHeight', { configurable: true, value: 800 });
    const box = document.createElement('div');
    const arrow = document.createElement('div');
    Object.defineProperty(box, 'offsetWidth', { value: 200 });
    Object.defineProperty(box, 'offsetHeight', { value: 30 });
    const rect = (left, top, width, height) => ({ left, top, width, height, bottom: top + height });

    tips.place(box, arrow, rect(500, 100, 40, 30), { x: 0, y: 0 });
    assert.equal(box.className, 'p-tooltip p-component p-tooltip-bottom');
    assert.equal(box.style.left, '420px', 'centred on the element');
    assert.equal(box.style.top, '130px', 'right below it');
    assert.equal(arrow.style.left, '100px');

    tips.place(box, arrow, rect(500, 780, 40, 18), { x: 0, y: 0 });
    assert.equal(box.className, 'p-tooltip p-component p-tooltip-top');
    assert.equal(box.style.top, '750px');

    tips.place(box, arrow, rect(1250, 10, 24, 24), { x: 0, y: 0 });
    assert.equal(box.style.left, '1076px', 'inside the right edge');
    assert.equal(arrow.style.left, '186px', 'the arrow still on the element');

    tips.place(box, arrow, rect(0, 10, 20, 20), { x: 0, y: 0 });
    assert.equal(box.style.left, '4px');
    assert.equal(arrow.style.left, '8px', 'never past the rounded corner');

    tips.place(box, arrow, rect(100, -50, 600, 2000), { x: 300, y: 400 });
    assert.equal(box.className, 'p-tooltip p-component p-tooltip-bottom', 'taller than the window : at the pointer');
    assert.equal(box.style.top, '416px');
    assert.equal(box.style.left, '200px');
});
