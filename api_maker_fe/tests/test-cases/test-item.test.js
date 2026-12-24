/* eslint-disable */
// What a test case tests : a custom API, or a utility class. Two classes of one name (cloud/AccessUtils, web/AccessUtils) are
// told apart by their folder, in the dialog of a test case and in the list.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const { outputText } = ts.transpileModule(fs.readFileSync(path.join(ROOT, 'common/app/components/am-test-cases/test-item.ts'), 'utf8'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
});
const module_ = { exports: {} };
new Function('module', 'exports', outputText)(module_, module_.exports);
const { classOfTestCase, findTestItem, folderOfClass, targetOfTestCase, testItemValue } = module_.exports;

const CLASSES = [
    { name: 'AccessUtils', folderPath: 'cloud/' },
    { name: 'AccessUtils', folderPath: '/web' },
    { name: 'TaxUtils', folderPath: '' },
];

test('the folder of a class is written one way, whatever the class says', () => {
    assert.equal(folderOfClass('cloud/'), 'cloud/');
    assert.equal(folderOfClass('/cloud'), 'cloud/');
    assert.equal(folderOfClass('a/b'), 'a/b/');
    assert.equal(folderOfClass(''), 'utils/', 'a class which names none');
    assert.equal(folderOfClass(undefined), 'utils/');
});

test('the dropdown tells two classes of one name apart, a custom API is its name', () => {
    assert.deepEqual(CLASSES.map(item => testItemValue(item, true)), ['cloud/AccessUtils', 'web/AccessUtils', 'utils/TaxUtils']);
    assert.equal(testItemValue({ name: 'calculateTax', path: '/tax' }, false), 'calculateTax');
});

test('the class a test case names is found by its folder, else by its name', () => {
    assert.equal(findTestItem(CLASSES, 'AccessUtils', 'web/'), CLASSES[1]);
    assert.equal(findTestItem(CLASSES, 'AccessUtils', undefined), CLASSES[0], 'a test case of before names no folder');
    assert.equal(findTestItem(CLASSES, 'AccessUtils', 'gone/'), CLASSES[0], 'its folder is gone : a class with its name');
    assert.equal(findTestItem(CLASSES, 'Nobody', 'web/'), undefined);
    assert.equal(findTestItem(CLASSES, undefined), undefined);
});

test('the folder is saved when the name needs it, and taken away when it does not', () => {
    assert.deepEqual(classOfTestCase(CLASSES, CLASSES[1]), { utilityClassName: 'AccessUtils', utilityClassFolderPath: 'web/' });
    assert.deepEqual(classOfTestCase(CLASSES, CLASSES[2]), { utilityClassName: 'TaxUtils', utilityClassFolderPath: null });
    assert.deepEqual(classOfTestCase(CLASSES, undefined), {});
});

test('the list names the target with its folder when the test case says it', () => {
    assert.equal(targetOfTestCase({ customApiName: 'calculateTax' }), 'calculateTax');
    assert.equal(targetOfTestCase({ utilityClassName: 'AccessUtils', utilityClassFolderPath: 'cloud/' }), 'cloud/AccessUtils');
    assert.equal(targetOfTestCase({ utilityClassName: 'TaxUtils', utilityClassFolderPath: null }), 'TaxUtils');
    assert.equal(targetOfTestCase({}), '');
});

test('the dialog binds what tells the items apart', () => {
    const html = fs.readFileSync(path.join(ROOT, 'common/app/components/am-test-cases/test-case-new-add-model/test-case-new-add-model.c.html'), 'utf8');
    const start = html.indexOf('<p-dropdown [options]="testItems"');
    const dropdown = html.slice(start, html.indexOf('>', html.indexOf('[filter]', start)));
    for (const name of ['optionLabel', 'optionValue', 'filterBy']) assert.match(dropdown, new RegExp(`${name}="value"`));
});
