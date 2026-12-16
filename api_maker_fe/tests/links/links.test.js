/* eslint-disable */
// The links of common/ into src/ (scripts/links.js). Git does not hold them, so a clone comes without them : the script
// makes them when the packages are installed, and before the panel is started, built or tested.
//
//   node --test tests/links/links.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { LINKS, makeLinks } = require('../../scripts/links');

const ROOT = path.join(__dirname, '../..');

/** A repository as a clone has it : the folders of src/, each with a file which says its name, and no link. */
function clone(t) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'am-links-'));
    t.after(() => fs.rmSync(root, { recursive: true, force: true }));
    for (const folder of Object.values(LINKS)) {
        fs.mkdirSync(path.join(root, folder), { recursive: true });
        fs.writeFileSync(path.join(root, folder, 'name.txt'), folder);
    }
    return root;
}

/** Every link leads to its folder. */
function assertLinks(root) {
    for (const [link, folder] of Object.entries(LINKS)) {
        assert.ok(fs.lstatSync(path.join(root, link)).isSymbolicLink(), link);
        assert.equal(fs.readFileSync(path.join(root, link, 'name.txt'), 'utf8'), folder);
    }
}

test('a clone gets its links, and keeps them as they are', t => {
    const root = clone(t);
    assert.equal(makeLinks(root).length, 3);
    assertLinks(root);
    assert.deepEqual(makeLinks(root), []);
    assertLinks(root);
});

test('a link which leads to another place, or to none, is made again', t => {
    const root = clone(t);
    const [assets, enums] = Object.keys(LINKS);
    const old = path.join(root, 'old/assets');
    fs.mkdirSync(old, { recursive: true });
    fs.writeFileSync(path.join(old, 'name.txt'), 'the old place');
    fs.mkdirSync(path.join(root, path.dirname(enums)), { recursive: true });
    fs.symlinkSync(old, path.join(root, assets), 'junction');
    fs.symlinkSync(path.join(root, 'gone'), path.join(root, enums), 'junction');
    assert.equal(makeLinks(root).length, 3);
    assertLinks(root);
    assert.equal(fs.readFileSync(path.join(old, 'name.txt'), 'utf8'), 'the old place', 'only the link was removed');
});

test('a folder somebody put in the place of a link is left as it is, and said', t => {
    const root = clone(t);
    const [assets] = Object.keys(LINKS);
    fs.mkdirSync(path.join(root, assets), { recursive: true });
    fs.writeFileSync(path.join(root, assets, 'name.txt'), 'mine');
    assert.match(makeLinks(root)[0], /^common\/assets is no link to src\/assets/);
    assert.equal(fs.readFileSync(path.join(root, assets, 'name.txt'), 'utf8'), 'mine');
});

test('what needs the links makes them first', () => {
    const { scripts } = require('../../package.json');
    assert.equal(scripts.postinstall, 'node scripts/links.js');
    const needing = Object.keys(scripts).filter(name => /\bng (serve|build)\b|\bnode --test\b/.test(scripts[name]));
    assert.ok(needing.includes('build:prod-fe') && needing.includes('test'), needing.join(', '));
    for (const name of needing) assert.ok(scripts[name].startsWith('node scripts/links.js && '), name);
});

test('Git leaves the links out', () => {
    const left = execFileSync('git', ['check-ignore', ...Object.keys(LINKS)], { cwd: ROOT, encoding: 'utf8' });
    assert.deepEqual(left.trim().split('\n'), Object.keys(LINKS));
});
