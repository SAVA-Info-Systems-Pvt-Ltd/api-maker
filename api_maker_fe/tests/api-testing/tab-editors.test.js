/* eslint-disable */
// The response and the logs of a tab of API Testing shown twice : in the response section of the page, and in the panel
// of the IDE of its code editor (common/app/components/response/tab-editors.ts, ResponseC, LogsC). The tab writes into
// the editor which came last ; when the panel of the IDE closes, the editor of the page is the tab's again and shows
// what came meanwhile. The template of the page hands the IDE the same components (api-list.c.html).
//
//   node --test tests/api-testing/
//
// The file is the real one, its TypeScript transpiled here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
        fileName: source,
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, id => require(id));
    return module.exports;
}

const { holdTabEditor, releaseTabEditor } = load(path.join(ROOT, 'common/app/components/response/tab-editors'));

/** An editor which keeps what it is given. */
function editor(name) {
    const shown = [];
    return { name, shown, setValue: value => shown.push(value) };
}

test('the tab writes into the editor which came last ; when it goes, the one before it is the tab\'s again, with what came', () => {
    const tab = { response: '' };
    const page = editor('page');
    const ide = editor('ide');
    holdTabEditor(tab, 'editorResponse', page);
    assert.equal(tab.editorResponse, page);
    holdTabEditor(tab, 'editorResponse', ide);
    assert.equal(tab.editorResponse, ide, 'the panel of the IDE opened : the tab writes there');
    // A response comes while the IDE is open.
    tab.response = '{"total":10}';
    tab.editorResponse.setValue(tab.response);
    assert.deepEqual(page.shown, [], 'the editor of the page missed it');
    // The IDE closes.
    assert.equal(releaseTabEditor(tab, 'editorResponse', ide, tab.response), page);
    assert.equal(tab.editorResponse, page);
    assert.deepEqual(page.shown, ['{"total":10}'], 'and shows it now');
});

test('an editor which goes and was not the tab\'s changes nothing ; the last one leaves none behind', () => {
    const tab = { log: 'a line' };
    const page = editor('page');
    const ide = editor('ide');
    holdTabEditor(tab, 'editorLogs', page);
    holdTabEditor(tab, 'editorLogs', ide);
    // The editor of the page is made again (the table view of the response and back) : it takes over from itself.
    const again = editor('page again');
    holdTabEditor(tab, 'editorLogs', again, page);
    assert.equal(tab.editorLogs, again);
    assert.equal(releaseTabEditor(tab, 'editorLogs', ide, tab.log), again, 'the IDE was not the tab\'s');
    assert.deepEqual(again.shown, []);
    assert.equal(releaseTabEditor(tab, 'editorLogs', again, tab.log), null, 'the page goes');
    assert.equal(tab.editorLogs, undefined, 'no editor which is gone');
    // The fields of a tab are apart.
    holdTabEditor(tab, 'editorResponse', page);
    assert.equal(tab.editorResponse, page);
    assert.equal(tab.editorLogs, undefined);
    // Nothing to hold, nothing to release.
    holdTabEditor(null, 'editorResponse', page);
    assert.equal(releaseTabEditor(tab, 'editorResponse', undefined, ''), null);
});

test('the response and the logs write into the editor of the tab ; a copy made before its editor wipes nothing', () => {
    const response = fs.readFileSync(path.join(ROOT, 'common/app/components/response/response.c.ts'), 'utf8');
    const logs = fs.readFileSync(path.join(ROOT, 'common/app/components/logs/logs.c.ts'), 'utf8');
    for (const [source, field, text] of [[response, 'editorResponse', 'response'], [logs, 'editorLogs', 'log']]) {
        // The input of the tab : a component whose editor is not made yet leaves the tab's editor as it is.
        assert.match(source, new RegExp(`if \\(this\\.editor\\) holdTabEditor\\(this\\.tab, '${field}', this\\.editor\\);`));
        assert.ok(!new RegExp(`this\\.tab\\.${field} = this\\.editor;`).test(source), 'never an editor which is not there');
        assert.match(source, new RegExp(`holdTabEditor\\(this\\.tab, '${field}', editor, this\\.editor\\);`));
        assert.match(source, new RegExp(`releaseTabEditor\\(this\\.tab, '${field}', this\\.editor, this\\.tab\\?\\.${text}\\);`));
        // The status and the time above the editor are the ones of what it shows.
        assert.match(source, /this\.cd\.markForCheck\(\);/);
    }
    // The logs downloaded are the logs.
    assert.match(logs, /this\.generalS\.downloadFile\(tab\.editorLogs\.getValue\(\), tab\.api\.name \+ '\.txt'\);/);
});
