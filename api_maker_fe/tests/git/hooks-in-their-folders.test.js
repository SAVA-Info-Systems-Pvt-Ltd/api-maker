/* eslint-disable */
// Every hook is a folder of its own in the repository of an account (backend : `crates/am-core/src/git/hooks.rs`) :
// "src/collection_hooks/Row_scope-customers/Row_scope-customers.ts" and its YAML, which says the hook (its id, its name,
// its list). What the panel does with the files a change sends (the code of a hook changed on the disk of the local
// client goes into the editor of API Testing), and which item the history of a hook is.
//
//   node --test tests/
//
// The TypeScript of the panel is transpiled and run as it is : Angular and the services are stand-ins.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');

const decorator = () => () => undefined;
const STAND_INS = {
    '@angular/core': { Injectable: () => target => target, Component: () => target => target, Input: decorator, Output: decorator },
    lodash: require('lodash'),
};

const loaded = new Map();

function load(file) {
    const source = `${file}.ts`;
    if (loaded.has(source)) return loaded.get(source).exports;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    loaded.set(source, module);
    const ask = (id) => {
        if (STAND_INS[id]) return STAND_INS[id];
        const base = id.startsWith('.') ? path.resolve(path.dirname(source), id) : path.join(ROOT, id);
        if (fs.existsSync(`${base}.ts`)) return load(base);
        throw new Error(`${path.relative(ROOT, source)} asks for ${id} : the test has no stand-in for it`);
    };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, ask);
    return module.exports;
}

const { LocalClientSyncUtilsS } = load(path.join(ROOT, 'src/app/services/utils/local-client-sync-utils.s'));
const { yamlScalar } = load(path.join(ROOT, 'src/app/services/utils/git-folder-names'));
const { getGitHistoryOfTab } = load(path.join(ROOT, 'src/app/services/utils/git-history-tab'));
const sync = new LocalClientSyncUtilsS({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {});

/** The files of a change, by their paths : what `readText` gives the handlers. */
function change(files) {
    return (path) => files[path];
}

/** The YAML of a hook as the backend writes it. */
const yamlOf = (id, name, hookType, more = '') => `_id: ${id}\nactive: true\ncollectionName: customers\ndatabaseName: shop\nguid: 01M5RRJ7P2SVB20TX2QA4HE78R\nhookType: ${hookType}\ninstanceName: mongodb\nisActive: true\nname: ${name}\norder: 1\n${more}`;

test('a value of the YAML of a hook is read, quoted or not', () => {
    const yaml = "_id: '123456789012345678901234'\nname: \"a: b\"\nhookType: post\nquoted: 'it''s'\n  name: nested\n";
    assert.equal(yamlScalar(yaml, '_id'), '123456789012345678901234');
    assert.equal(yamlScalar(yaml, 'name'), 'a: b', 'the first level only');
    assert.equal(yamlScalar(yaml, 'hookType'), 'post');
    assert.equal(yamlScalar(yaml, 'quoted'), "it's");
    assert.equal(yamlScalar(yaml, 'missing'), '');
    assert.equal(yamlScalar(undefined, 'name'), '');
});

test('the file of a hook says its hook : the YAML of its folder, or, in a repository written before, its name', () => {
    const files = {
        '/repo/src/collection_hooks/Check_access--orders/Check_access--orders.yaml': yamlOf('h2', 'Check access', 'post'),
    };
    assert.deepEqual(sync.hookOfFile('/repo/src/collection_hooks/Check_access--orders/Check_access--orders.ts', change(files)), {
        ofRow: false, folder: 'Check_access--orders', file: 'Check_access--orders.ts', id: 'h2', name: 'Check access', hookType: 'post-hooks',
    });
    // The folder of a row of a repository written before.
    const before = sync.hookOfFile('/repo/src/Collection hooks/mongodb -- shop -- customers/post-hooks/Mask phones.ts', change({}));
    assert.deepEqual([before.ofRow, before.folder, before.file, before.hookType], [true, 'mongodb -- shop -- customers', 'Mask phones.ts', 'post-hooks']);
    // What is no code of a hook.
    assert.equal(sync.hookOfFile('/repo/src/collection_hooks/Check_access/Check_access.yaml', change({})), null);
    assert.equal(sync.hookOfFile('/repo/src/collection_hooks/Check_access.ts', change({})), null);
});

/** A tab of the category of the hooks of a table, showing a hook, with an editor. */
function tabOfCollectionHook(hook, hookType = 'pre') {
    const editor = { value: '', setValue(value) { this.value = value; } };
    return {
        apiCategory: { id: 'COLLECTION_HOOKS' },
        instance: { name: 'mongodb' }, database: { db: 'shop' }, collection: { name: 'customers' },
        insDbColHookType: hookType,
        api: { _id: hook._id, id: 'the row', name: hook.name, codeVersions: [{ apiCodeStr: 'before' }], code: 'before' },
        editorCode: editor,
    };
}

test('the code of the hook the tab shows, changed on the disk, comes into its editor : the hook of its id', () => {
    const files = {
        '/repo/src/collection_hooks/Check_access/Check_access.yaml': yamlOf('h1', 'Check access', 'pre'),
        '/repo/src/collection_hooks/Check_access--orders/Check_access--orders.yaml': yamlOf('h2', 'Check access', 'pre'),
    };
    const tab = tabOfCollectionHook({ _id: 'h2', name: 'Check access' });
    // Another hook of the same name (of another table) : not the one of the tab.
    sync.dataChangedInCollectionHooks('/repo/src/collection_hooks/Check_access/Check_access.ts', tab, 'the other code', change(files));
    assert.equal(tab.editorCode.value, '');
    sync.dataChangedInCollectionHooks('/repo/src/collection_hooks/Check_access--orders/Check_access--orders.ts', tab, 'the new code', change(files));
    assert.deepEqual([tab.editorCode.value, tab.api.code, tab.api.codeVersions[0].apiCodeStr], ['the new code', 'the new code', 'the new code']);
    // A hook after the APIs, while the tab shows the ones before them.
    const after = { '/repo/src/collection_hooks/Mask/Mask.yaml': yamlOf('h2', 'Check access', 'post') };
    sync.dataChangedInCollectionHooks('/repo/src/collection_hooks/Mask/Mask.ts', tab, 'post code', change(after));
    assert.equal(tab.editorCode.value, 'the new code');
    // A repository written before : the folder of the row, by its place, and the hook by the name of its file.
    const old = tabOfCollectionHook({ _id: 'h9', name: 'Mask phones' }, 'post');
    sync.dataChangedInCollectionHooks('/repo/src/Collection hooks/mongodb -- shop -- customers/post-hooks/Mask phones.ts', old, 'old layout', change({}));
    assert.equal(old.editorCode.value, 'old layout');
    // The tab of another category is not told.
    const database = { ...tabOfCollectionHook({ _id: 'h2', name: 'Check access' }), apiCategory: { id: 'DATABASE_HOOKS' } };
    sync.dataChangedInCollectionHooks('/repo/src/collection_hooks/Check_access--orders/Check_access--orders.ts', database, 'x', change(files));
    assert.equal(database.editorCode.value, '');
});

test('the code of a hook of an API which is tried, changed on the disk, comes into its list and its editor', () => {
    const editor = { value: '', setValue(value) { this.value = value; } };
    const first = { _id: 'a1', name: 'Only mine', hookCode: 'old', hookType: 'pre-hooks' };
    const second = { _id: 'a2', name: 'Only mine', hookCode: 'old', hookType: 'pre-hooks' };
    const tab = {
        apiCategory: { id: 'INSTANCES' }, testHook: true, editorCode: editor,
        api: { id: 'GEN_GET_ALL', instanceName: 'mongodb', databaseName: 'shop', collectionName: 'customers', selectedVersion: { preHooks: [first, second], postHooks: [] }, selectedVersionHook: second },
    };
    const files = { '/repo/src/instance_api_hooks/Only_mine--customers--GEN_GET_ALL/Only_mine--customers--GEN_GET_ALL.yaml': yamlOf('a2', 'Only mine', 'pre') };
    sync.dataChangedInInstanceApiHooks('/repo/src/instance_api_hooks/Only_mine--customers--GEN_GET_ALL/Only_mine--customers--GEN_GET_ALL.ts', tab, 'new', change(files));
    assert.deepEqual([first.hookCode, second.hookCode, editor.value], ['old', 'new', 'new'], 'the hook of its id only');
    // A system API.
    const guard = { _id: 's1', name: 'guard', hookCode: 'old', hookType: 'pre-hooks' };
    const system = { apiCategory: { id: 'SYSTEM_APIS' }, editorCode: { setValue() {} }, api: { id: 'GET_TOKEN', selectedVersion: { preHooks: [guard] }, selectedVersionHook: null } };
    sync.dataChangedInSystemApiHooks('/repo/src/system_api_hooks/guard/guard.ts', system, 'module.exports = main;', change({ '/repo/src/system_api_hooks/guard/guard.yaml': '_id: s1\napiId: GET_TOKEN\nhookType: pre\nname: guard\n' }));
    assert.equal(guard.hookCode, 'module.exports = main;');
});

test('the history of a hook of the list of its table is the one of its folder', () => {
    const tab = (category) => ({ apiCategory: { id: category }, api: { id: 'the row', _id: 'the hook', name: 'Check access', guid: 'g' } });
    for (const category of ['INSTANCE_HOOKS', 'DATABASE_HOOKS', 'COLLECTION_HOOKS']) {
        const target = getGitHistoryOfTab(tab(category));
        assert.deepEqual([target.itemId, target.hookId], ['the row', 'the hook'], category);
    }
    // The hooks of an API, of a system API : the row of hooks of the API (the hook form asks for the hook it edits).
    assert.equal(getGitHistoryOfTab({ apiCategory: { id: 'SYSTEM_APIS' }, api: { id: 'GET_TOKEN', guid: 'g' } }).hookId, undefined);
});
