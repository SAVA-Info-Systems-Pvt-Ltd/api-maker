/* eslint-disable */
// Where API Maker keeps its own data, on the card of each server (Dashboard → Servers) : SQLite with its file and its
// size, or MongoDB with its hosts. A password is never shown : the panel prints only what the engine sends
// (am-core/src/nodes.rs, data_store), and the engine sends no URL.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '../..');
const TEMPLATE = path.join(ROOT, 'src/app/modules/dashboard/dash-root-nodes/dash-root-nodes.c.html');
const LOGO = path.join(ROOT, 'src/assets/images/svg/SQLITE.svg');

test('the card of a server shows its store : SQLite with its file, MongoDB with its hosts', () => {
    const html = fs.readFileSync(TEMPLATE, 'utf8');
    assert.match(html, /\*ngIf="node\.dataStore"/);
    assert.match(html, /node\.dataStore\.kind === 'embedded'.*SQLITE\.svg/);
    assert.match(html, /node\.dataStore\.kind === 'mongodb'.*MONGO_DB\.svg/);
    assert.match(html, /\{\{ node\.dataStore\.file \}\}/);
    assert.match(html, /\{\{ node\.dataStore\.hosts \}\} · \{\{ node\.dataStore\.database \}\}/);
    // Only what the engine sends, never a URL of a store.
    for (const field of html.matchAll(/node\.dataStore\??\.(\w+)/g)) {
        assert.ok(['kind', 'label', 'file', 'sizeMB', 'hosts', 'database'].includes(field[1]), field[1]);
    }
});

test('the logo of SQLite is an original glyph, drawn without anything from outside', () => {
    const svg = fs.readFileSync(LOGO, 'utf8');
    assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/);
    assert.doesNotMatch(svg, /<image|href=|<script|url\(/);
});

