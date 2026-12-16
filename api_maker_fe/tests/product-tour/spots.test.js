/* eslint-disable */
// The spots of the tour : every control a step or a guide marks exists in a template of the panel. A page which loses its
// hook fails here, before a person meets a coach which points at nothing.
//
//   node --test tests/product-tour/spots.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { PANEL_SECTIONS, PANEL_GUIDES, allSteps, allTemplates } = require('./tour-content');

const html = allTemplates().map((file) => fs.readFileSync(file, 'utf8')).join('\n');
const named = new Set([...html.matchAll(/\bdata-(?:tour|test)="([^"]+)"/g)].map((match) => match[1]));
/** `[attr.data-test]="'sb-tab-' + item.key"` : a name made at run time, by its start. */
const started = [...html.matchAll(/\[attr\.data-(?:tour|test)\]="'([^']+)'/g)].map((match) => match[1]);

function exists(selector) {
    // `.p-tabview-nav-link:has([data-tour="…"])` : the control around a hook (a tab header PrimeNG draws), by its hook.
    const around = selector.match(/^[^\s]+:has\((.+)\)$/);
    if (around) return exists(around[1]);
    const hook = selector.match(/^\[data-(?:tour|test)="([^"]+)"\]$/);
    if (hook) return named.has(hook[1]) || started.some((start) => hook[1].startsWith(start));
    const menu = selector.match(/^\[data-menu="([^"]+)"\]$/);
    if (menu) return html.includes(`data-menu="${menu[1]}"`);
    const cls = selector.match(/^\.([a-z0-9_-]+)$/i);
    if (cls) return new RegExp(`class="[^"]*\\b${cls[1]}\\b`).test(html);
    return false;
}

test('every spot of a step is in a template', () => {
    for (const step of allSteps(PANEL_SECTIONS)) {
        for (const spot of [...(step.spots || []), ...(step.onLaunchpad?.spots || []), ...(step.noInstance?.spots || []), ...(step.instead?.spots || [])]) {
            assert.ok(exists(spot.at), `${step.id} : ${spot.at}`);
        }
    }
});

test('a spot belongs to a line of its step', () => {
    for (const step of allSteps(PANEL_SECTIONS)) {
        for (const form of [step, step.onLaunchpad, step.noInstance, step.instead].filter(Boolean)) {
            const lines = (form.doIt || step.doIt).length;
            for (const spot of form.spots || []) {
                if (spot.line !== undefined) assert.ok(spot.line < lines, `${step.id} : line ${spot.line}`);
            }
        }
    }
});

test('every control of a guide is in a template', () => {
    for (const guide of PANEL_GUIDES) {
        for (const item of guide.items) assert.ok(exists(item.at), `${guide.page} : ${item.at}`);
    }
});
