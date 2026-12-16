/* eslint-disable */
// The home of the root user (dashboard/root, dash-root/counter-block) has a tile for every page of the menu Settings of
// the header : the root user lands there after signing in, and a page with no tile is found only through the menu or
// ⌘K.
//
//   node --test tests/dashboard/root-home-tiles.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..', '..');
const read = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8');

/** The routes of the tiles of one menu of the header (the `key` of its block in header-menus.ts). */
function menuRoutes(key) {
    const header = read('src/app/shared/c/header/header-menus.ts');
    const start = header.indexOf(`key: '${key}'`);
    assert.ok(start >= 0, `the header has a menu ${key}`);
    const tiles = header.indexOf('tiles: [', start);
    const end = header.indexOf('more:', tiles);
    return [...header.slice(tiles, end).matchAll(/route: '([^']+)'/g)].map((match) => match[1]);
}

test('every page of the menu Settings has a tile on the home of the root user', () => {
    const settings = menuRoutes('Settings');
    assert.ok(settings.includes('/root-settings/security-settings'), settings.join(', '));
    const home = read('src/app/modules/dashboard/dash-root/counter-block/counter-block.c.html');
    const tiles = [...home.matchAll(/routerLink="([^"]+)"[^>]*class="dash-tile-link"/g)].map((match) => match[1]);
    for (const route of settings) assert.ok(tiles.includes(route), `no tile for ${route} on the home of the root user (tiles : ${tiles.join(', ')})`);
});
