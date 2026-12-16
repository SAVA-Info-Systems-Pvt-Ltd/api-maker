/* eslint-disable */
// A rule of the user (31 Oct 2026) : no tile, card, note or toast of the panel carries a thick stripe of colour on its
// left (`border-left: 4px solid …`). A tone is said another way : the colour of an icon chip, a tinted hairline all
// round, a wash. The bar which marks the item chosen of a list (an inset shadow of the selected row, the edge a row of
// a tree keeps transparent until it is selected) is a mark of the selection, not a stripe of a box, and stays.
//
//   node --test tests/brand/no-left-stripes.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '../..');

/** Every stylesheet under a folder, the folders of packages left out. */
function stylesheets(folder) {
    const found = [];
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
        const at = path.join(folder, entry.name);
        if (entry.isSymbolicLink() || entry.name === 'node_modules') continue;
        if (entry.isDirectory()) found.push(...stylesheets(at));
        else if (/\.(scss|css)$/.test(entry.name)) found.push(at);
    }
    return found;
}

/** A stylesheet without its comments, its lines kept where they were. */
function withoutComments(text) {
    return text
        .replace(/\/\*[\s\S]*?\*\//g, (comment) => comment.replace(/[^\n]/g, ' '))
        .replace(/(^|[^:])\/\/.*$/gm, '$1');
}

test('no stylesheet of the panel draws a stripe of colour on the left of a box', () => {
    const stripes = [];
    for (const file of [...stylesheets(path.join(ROOT, 'src')), ...stylesheets(path.join(ROOT, 'common'))]) {
        const lines = withoutComments(fs.readFileSync(file, 'utf8')).split('\n');
        lines.forEach((line, at) => {
            // `border-left: 3px solid …`, `border-left-width: 4px` : a stripe ; a hairline (1px) between two parts is
            // not, nor the room a row of a tree keeps for the mark of its selection (`2px solid transparent`).
            if (/border-left(-width)?\s*:\s*(0?\.[2-9]|[2-9]|[1-9]\d)(\.\d+)?(px|rem|em)/.test(line) && !/transparent/.test(line)) {
                stripes.push(`${path.relative(ROOT, file)}:${at + 1} ${line.trim()}`);
            }
        });
    }
    assert.deepEqual(stripes, [], `stripes of colour on the left :\n${stripes.join('\n')}`);
});
