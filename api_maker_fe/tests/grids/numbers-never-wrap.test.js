/* eslint-disable */
// A rule of the user (3 Nov 2026) : a number in a grid never wraps. The grid of the custom APIs printed the number of
// row 201 as "20" over "1" : its column was 44 px wide, and the cards of Bootstrap break long words (`word-wrap:
// break-word`), which their tables inherit. These tests keep it so : the column of the number of a row is the kit's
// own (`g-col-index`, five digits on one line), the numbers of the kit never wrap, and no cell of a table breaks a word
// in two.
//
//   node --test tests/grids/numbers-never-wrap.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '../..');
const GRIDS = path.join(ROOT, 'src/assets/styles/grids.scss');

/** Columns named `#` which are no number of a row, each with its reason. */
const OTHER_COLUMNS = [
    // The handle which drags a field of a new index, and its place in the index : on one line (`text-nowrap`).
    { file: 'src/app/modules/api-info/index-maker/index-create/index-create.c.html', header: /<th style="width: 60px;" class="text-center">#<\/th>/ },
];

/** Every template under a folder, the folders of packages left out. */
function templates(folder) {
    const found = [];
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
        const at = path.join(folder, entry.name);
        if (entry.isSymbolicLink() || entry.name === 'node_modules') continue;
        if (entry.isDirectory()) found.push(...templates(at));
        else if (entry.name.endsWith('.html')) found.push(at);
    }
    return found;
}

/** The declarations of the rules of a stylesheet whose selector names `selector`, joined. */
function declarationsOf(text, selector) {
    const found = [];
    const rule = /([^{}]+)\{([^{}]*)\}/g;
    let match;
    while ((match = rule.exec(text))) {
        const selectors = match[1].replace(/\/\/[^\n]*\n/g, '\n').split(',').map(part => part.trim());
        if (selectors.some(part => part === selector || part.endsWith(` ${selector}`) || part.endsWith(`>${selector}`))) found.push(match[2]);
    }
    return found.join('\n');
}

test('the column of the number of a row is the one of the kit, in every grid', () => {
    const wrong = [];
    for (const file of [...templates(path.join(ROOT, 'src')), ...templates(path.join(ROOT, 'common'))]) {
        const text = fs.readFileSync(file, 'utf8');
        const where = at => `${path.relative(ROOT, file)}:${text.slice(0, at).split('\n').length}`;
        // The header of the column : `#`, sized by the class, never by a width of the page.
        for (const header of text.matchAll(/<th\b[^>]*>\s*#\s*<\/th>/g)) {
            if (OTHER_COLUMNS.some(other => other.file === path.relative(ROOT, file) && other.header.test(header[0]))) continue;
            if (!/class="[^"]*\bg-col-index\b/.test(header[0]) || /style="[^"]*width/.test(header[0])) wrong.push(`${where(header.index)} ${header[0]}`);
        }
        // The cell of the number in a table : its column. (A number in a card of a list of cards is no column.)
        for (const number of text.matchAll(/\{\{\s*rowIndex\s*\+\s*1\s*\}\}/g)) {
            const before = text.slice(0, number.index);
            const opened = before.lastIndexOf('<td');
            if (opened < 0 || before.lastIndexOf('</td>') > opened) continue;
            const cell = before.slice(opened).match(/^<td\b[^>]*>/);
            if (!cell || !/class="[^"]*\bg-col-index\b/.test(cell[0])) wrong.push(`${where(number.index)} its cell is no g-col-index`);
        }
    }
    assert.deepEqual(wrong, [], `columns of the number of a row which are not the kit's :\n${wrong.join('\n')}`);
});

test('the numbers of the kit stay on one line, and no cell of a table breaks a word in two', () => {
    const text = fs.readFileSync(GRIDS, 'utf8');
    for (const selector of ['.g-index', '.g-num', '.g-date', '.g-count', '.g-hooks', '.g-seq']) {
        assert.match(declarationsOf(text, selector), /white-space:\s*nowrap/, `${selector} wraps`);
    }
    const index = declarationsOf(text, 'td.g-col-index');
    assert.match(index, /white-space:\s*nowrap/);
    // Five digits of 0.7rem, with the padding of the column.
    assert.ok(Number(index.match(/width:\s*(\d+)px/)?.[1]) >= 56, index);
    assert.match(declarationsOf(text, '.p-datatable-tbody > tr > td'), /overflow-wrap:\s*normal/);
});
