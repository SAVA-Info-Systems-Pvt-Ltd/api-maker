/* eslint-disable */
// Which utility classes the list of the Utility Classes page, and the dialog of the utility classes of the page of the
// tests of the APIs, show for a language on a runtime (common/app/components/utility-classes-list/
// utility-class-languages.ts) : the choices of the dropdown and how many classes each shows, the classes a choice
// keeps in the grid and in the tree, and the choice of the code of an editor, which the dialog opens with.
//
//   node --test tests/
//
// The module is plain TypeScript without Angular : it is compiled here by the TypeScript of the project and run.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const SOURCE = path.join(__dirname, '../../common/app/components/utility-classes-list/utility-class-languages.ts');

function load() {
    const { outputText } = ts.transpileModule(fs.readFileSync(SOURCE, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, require);
    return module.exports;
}

const languages = load();

/** The languages as the backend lists them (`GET /api/sites/sandbox/catalog`), as `CodeLanguagesS.languages` makes them. */
const LANGUAGES = [
    { language: 'typescript', label: 'TypeScript', family: 'javascript', runtimes: [{ name: 'node', label: 'Node.js' }, { name: 'bun', label: 'Bun' }, { name: 'deno', label: 'Deno' }] },
];

/** The classes of an account : TypeScript which names no language, TypeScript, JavaScript, and a language API Maker does not run. */
const CLASSES = [
    { name: 'Plain' },
    { name: 'Tax', codeLanguage: 'typescript' },
    { name: 'Old', codeLanguage: 'javascript' },
    { name: 'Shouted', codeLanguage: ' JavaScript ' },
    { name: 'Punched', codeLanguage: 'cobol' },
];

const names = (classes) => classes.map((one) => one.name);

test('the dropdown offers every class, then the language on each of its runtimes, with how many classes each shows', () => {
    const choices = languages.utilityClassChoices(LANGUAGES, CLASSES);
    assert.deepEqual(choices.map((one) => [one.value, one.label, one.runtimeLabel, one.count]), [
        ['', 'All languages', '', 5],
        // A class in TypeScript or JavaScript is used by the code on Node.js, on Bun and on Deno alike.
        ['typescript:node', 'TypeScript', 'Node.js', 4],
        ['typescript:bun', 'TypeScript', 'Bun', 4],
        ['typescript:deno', 'TypeScript', 'Deno', 4],
    ]);
    const bun = choices.find((one) => one.value === 'typescript:bun');
    assert.deepEqual([bun.language, bun.runtime, bun.family], ['typescript', 'bun', 'javascript']);
    assert.deepEqual([choices[0].language, choices[0].runtime, choices[0].family], ['', '', '']);
    assert.equal(languages.EVERY_CLASS, '');
});

test('a choice shows the classes of the family of its language, in their order', () => {
    const choices = languages.utilityClassChoices(LANGUAGES, CLASSES);
    const shown = (value) => names(languages.classesOf(CLASSES, value, choices, LANGUAGES));
    assert.deepEqual(shown('typescript:node'), ['Plain', 'Tax', 'Old', 'Shouted']);
    assert.deepEqual(shown('typescript:bun'), ['Plain', 'Tax', 'Old', 'Shouted']);
    assert.deepEqual(shown('typescript:deno'), ['Plain', 'Tax', 'Old', 'Shouted']);
    // Every class : the one written in a language API Maker does not run too. So for a choice which is not there.
    assert.deepEqual(shown(''), names(CLASSES));
    assert.deepEqual(shown('cobol:mainframe'), names(CLASSES));
    assert.equal(languages.familyOfChoice(choices, 'typescript:bun'), 'javascript');
    assert.equal(languages.familyOfChoice(choices, ''), undefined);
    assert.equal(languages.familyOfChoice(choices, 'nothing'), undefined);
});

test('the family of a class is the one of its language : TypeScript when it names none, JavaScript with TypeScript', () => {
    const family = (codeLanguage) => languages.familyOf(codeLanguage, LANGUAGES);
    assert.equal(family(undefined), 'javascript');
    assert.equal(family(''), 'javascript');
    assert.equal(family('  '), 'javascript');
    assert.equal(family('TypeScript'), 'javascript');
    assert.equal(family('javascript'), 'javascript');
    assert.equal(family('cobol'), undefined);
    assert.equal(languages.familyOf('typescript', []), undefined, 'no language is known before the backend listed them');
});

test('the dialog opened next to the code of an editor shows the classes of its language on its runtime', () => {
    const choices = languages.utilityClassChoices(LANGUAGES, CLASSES);
    const of = (codeLanguage, runtime) => languages.choiceOfCode(choices, codeLanguage, runtime, LANGUAGES);
    // Code which names no language is TypeScript, on the runtime of its account.
    assert.equal(of(undefined, 'node'), 'typescript:node');
    assert.equal(of('typescript', 'bun'), 'typescript:bun');
    assert.equal(of('javascript', 'BUN'), 'typescript:bun');
    assert.equal(of('typescript', 'deno'), 'typescript:deno');
    // A runtime which is none of the language, or none at all : the first one of the language.
    assert.equal(of('typescript', 'tinygo'), 'typescript:node');
    assert.equal(of('typescript', undefined), 'typescript:node');
    // A language which is not listed : every class.
    assert.equal(of('cobol', 'mainframe'), '');
    // Its classes, then : the code of the editor uses those.
    assert.deepEqual(names(languages.classesOf(CLASSES, of('javascript', 'bun'), choices, LANGUAGES)), ['Plain', 'Tax', 'Old', 'Shouted']);
});

test('before the backend listed its languages, the dropdown has every class alone and shows them all', () => {
    const choices = languages.utilityClassChoices([], CLASSES);
    assert.deepEqual(choices.map((one) => [one.value, one.count]), [['', 5]]);
    assert.equal(languages.choiceOfCode(choices, 'typescript', 'node', []), '');
    assert.deepEqual(names(languages.classesOf(CLASSES, 'typescript:node', choices, [])), names(CLASSES));
    assert.deepEqual(languages.utilityClassChoices(undefined, undefined).map((one) => one.count), [0]);
});

test('the tree keeps the classes a filter keeps, and the folders which still hold some, as copies', () => {
    const leaf = (_id, codeLanguage) => ({ _id, label: _id.split('/').pop(), data: { _id, codeLanguage }, children: [] });
    const tree = [
        {
            _id: 'utils', label: 'utils', expanded: true, children: [
                leaf('utils/Tax', 'typescript'),
                { _id: 'utils/money', label: 'money', children: [leaf('utils/money/Rates', 'javascript'), leaf('utils/money/Fx', 'typescript')] },
                { _id: 'utils/empty', label: 'empty', children: [leaf('utils/empty/Old', 'typescript')] },
            ],
        },
        leaf('Top', 'javascript'),
    ];
    const before = JSON.stringify(tree);
    const javascript = (node) => node.data.codeLanguage === 'javascript';
    const kept = languages.pruneTree(tree, javascript);
    assert.deepEqual(kept.map((node) => node._id), ['utils', 'Top']);
    assert.deepEqual(kept[0].children.map((node) => node._id), ['utils/money'], 'a folder without a class kept goes');
    assert.deepEqual(kept[0].children[0].children.map((node) => node._id), ['utils/money/Rates']);
    assert.equal(kept[0].expanded, true, 'a copy says what its folder says');
    assert.notEqual(kept[0], tree[0], 'a folder is copied');
    assert.equal(kept[1], tree[1], 'a class is the class itself');
    assert.equal(JSON.stringify(tree), before, 'the tree itself is left as it was');
    assert.deepEqual(languages.pruneTree(tree, () => false), []);
    assert.deepEqual(languages.pruneTree(undefined, () => true), []);
    assert.equal(languages.pruneTree(tree, () => true).length, 2);
});
