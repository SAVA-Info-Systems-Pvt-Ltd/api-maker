/* eslint-disable */
// The recorded changes of a migration script in the code editors (src/assets/public/monaco-editor/recorded-changes.js).
//
//   node --test tests/
//
// A script the panel records into holds its changes between two markers, each statement between backticks, as
// the server writes them (`recorder/script.rs`, whose tests hold the same text as SCRIPT below). The editor
// colours each statement as the SQL of its database, offers the tables and columns of that database in it, offers a
// new change of your own and a new statement, and marks what became of each change on this server.
//
// `language-types.json` is what the backend answers the editor for the tables of a small shop.
// In the code of a test, `¶` is where the cursor is.
const test = require('node:test');
const assert = require('node:assert/strict');
const recorded = require('../../src/assets/public/monaco-editor/recorded-changes.js');
const T = require('./language-types.json');

const B = '\\`'; // a backtick of a statement, as it is written between the backticks of the statement

/** A script as the recorder writes it, around these changes (each change a list of lines, without its indentation). */
function script(...changes) {
    const body = changes.map(lines => lines.map(line => `    ${line}`).join('\n')).join(',\n');
    return [
        "import * as T from 'types';",
        '',
        '// <am-recorded-changes>',
        `const CHANGES: T.IRecordedChange[] = [\n${body}\n];`,
        '// </am-recorded-changes>',
        '',
        'async function main(g: T.IAMGlobal) {',
        '    const results = await g.sys.system.applyRecordedChanges({ changes: CHANGES });',
        '    return results;',
        '}',
        'module.exports = main;',
        '',
    ].join('\n');
}

const CREATED = [
    '{',
    '    "id": "20261023-012834-0a1b2c",',
    '    "operation": "CREATE_TABLE",',
    '    "summary": "Create table uuuu",',
    '    "instance": "mariadb",',
    '    "database": "new_db_from_ui",',
    '    "table": "uuuu",',
    '    "statements": [',
    `        \`CREATE TABLE IF NOT EXISTS ${B}uuuu${B} (`,
    `            ${B}id${B} BIGINT UNSIGNED NOT NULL AUTO_INCREMENT,`,
    `            ${B}amount${B} DECIMAL(12, 2) NOT NULL DEFAULT 0,`,
    `            ${B}name${B} VARCHAR(100) NOT NULL,`,
    `            PRIMARY KEY (${B}id${B})`,
    '        ) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4`',
    '    ],',
    '    "recordedAt": "2026-10-23T01:28:34.555Z",',
    '    "recordedBy": "admin@admin.com"',
    '}',
];
const DROPPED = [
    '{',
    '    "id": "20261023-013107-5bf143",',
    '    "operation": "DROP_TABLE",',
    '    "summary": "Remove table uuuu",',
    '    "instance": "mariadb",',
    '    "database": "new_db_from_ui",',
    '    "table": "uuuu",',
    '    "statements": [',
    `        \`DROP TABLE ${B}uuuu${B}\``,
    '    ]',
    '}',
];

/** A change of the small shop, with these statements (lines of the list, already indented as the recorder writes them). */
function ofShop(id, instance, database, ...statements) {
    return [
        '{',
        `    "id": "${id}",`,
        '    "operation": "RUN_SCRIPT",',
        `    "instance": "${instance}",`,
        `    "database": "${database}",`,
        '    "statements": [',
        ...statements.map((statement, at) => `        ${statement}${at < statements.length - 1 ? ',' : ''}`),
        '    ]',
        '}',
    ];
}

function cursor(code) {
    const offset = code.indexOf('¶');
    assert.ok(offset >= 0 && code.indexOf('¶', offset + 1) < 0, 'the code marks one place with ¶');
    return { text: code.slice(0, offset) + code.slice(offset + 1), offset };
}

const NOW = new Date(Date.UTC(2026, 9, 23, 9, 5, 7));
const CHANCE = [0xa1, 0xb2, 0xc3];

function offered(code, tables = T.tables) {
    const { text, offset } = cursor(code);
    return recorded.completionsAt(text, offset, tables, NOW, CHANCE);
}

const labels = found => (found ? found.items.map(item => item.label) : []);

// ── The language of a statement ──────────────────────────────────────────────────────────────────────────────────────

test('a statement is coloured as the SQL its names are quoted in', () => {
    const cases = [
        [`CREATE TABLE IF NOT EXISTS ${B}uuuu${B} (`, 'mysql'],
        [`ALTER TABLE ${B}a${B} ADD COLUMN ${B}b${B} INT`, 'mysql'],
        // A name between backticks is MySQL, whatever comes before it.
        [`INSERT INTO a VALUES ("x", ${B}y${B})`, 'mysql'],
        ['CREATE TABLE IF NOT EXISTS "public"."orders" (', 'pgsql'],
        ['ALTER TABLE "orders" ADD COLUMN "note" VARCHAR(10)', 'pgsql'],
        ['db.createCollection("people", {', 'javascript'],
        ['  db.getCollection("a").drop()', 'javascript'],
        ['UPDATE orders SET status = 1', 'sql'],
        // An escaped backslash before the closing backtick : no name of MySQL.
        ['SELECT \'\\\\`, 5', 'sql'],
        // A statement which starts on the line after its backtick : its first line which says something.
        [`\n            UPDATE ${B}a${B} SET b = 1\n            `, 'mysql'],
        ['', 'sql'],
    ];
    for (const [raw, dialect] of cases) assert.equal(recorded.dialectOf(raw), dialect, raw);
});

// ── Reading the list ─────────────────────────────────────────────────────────────────────────────────────────────────

test('the list of a script is read : its changes, their keys and their statements between backticks', () => {
    const text = script(CREATED, DROPPED);
    const found = recorded.scan(text);
    assert.equal(found.start, text.indexOf('// <am-recorded-changes>'));
    assert.equal(found.end, text.indexOf('// </am-recorded-changes>') + '// </am-recorded-changes>'.length);
    assert.equal(text[found.list.from], '[');
    assert.equal(text.slice(found.list.to - 1, found.list.to + 1), '];');
    assert.equal(found.changes.length, 2);
    const [made, dropped] = found.changes;
    assert.equal(made.values.id.value, '20261023-012834-0a1b2c');
    assert.equal(text.slice(made.values.id.from, made.values.id.to), '"20261023-012834-0a1b2c"');
    assert.equal(made.values.instance.value, 'mariadb');
    assert.equal(made.values.database.value, 'new_db_from_ui');
    assert.equal(made.values.table.value, 'uuuu');
    assert.equal(text[made.from], '{');
    assert.equal(text[made.to - 1], '}');
    assert.equal(found.statements.length, 2);
    const [create, drop] = found.statements;
    assert.equal(create.kind, 'template');
    assert.equal(create.change, 0);
    assert.equal(create.dialect, 'mysql');
    assert.ok(create.closed);
    // As JavaScript reads it : the escapes read, the indentation of the code still there (the server takes it away).
    assert.ok(create.value.startsWith('CREATE TABLE IF NOT EXISTS `uuuu` (\n                `id` BIGINT'), create.value);
    assert.equal(text.slice(create.contentFrom, create.contentFrom + 6), 'CREATE');
    assert.equal(text[create.to - 1], '`');
    // Ten backticks of names : ten faint backslashes.
    assert.equal(create.quoting.length, 10);
    assert.ok(create.quoting.every(at => text[at] === '\\' && text[at + 1] === '`'));
    assert.equal(drop.change, 1);
    assert.equal(drop.value, 'DROP TABLE `uuuu`');
    assert.equal(dropped.statements[0], drop);
    assert.equal(recorded.scan('async function main(g) { }'), null);
});

test('a list being typed in is read as well as it can be', () => {
    // A comment with a backtick, a key of JSON5, a text of quotes among the statements, a statement left open.
    const text = script([
        '{',
        '    // the orders `',
        "    id: 'x1',",
        '    "instance": "mysql_8", "database": "inventory",',
        '    /* ` */ "statements": [',
        '        "DELETE FROM orders",',
        '        `UPDATE orders SET amount = 2',
    ]);
    const found = recorded.scan(text);
    assert.equal(found.changes.length, 1);
    assert.equal(found.changes[0].values.id.value, 'x1');
    assert.equal(found.changes[0].values.instance.value, 'mysql_8');
    assert.deepEqual(found.statements.map(statement => [statement.kind, statement.closed]), [['string', true], ['template', false]]);
    assert.equal(found.statements[0].value, 'DELETE FROM orders');
    // The lists of lines of the scripts recorded before are no statements between backticks : JSON, as before.
    const before = recorded.scan(script(['{', '    "id": "o", "statements": [["CREATE TABLE a (", ")"]]', '}']));
    assert.deepEqual(before.statements, []);
});

// ── What is offered ──────────────────────────────────────────────────────────────────────────────────────────────────

test('in a statement, the tables of the database of its change and the columns of the tables it names are offered', () => {
    const code = script(ofShop('s1', 'mysql_8', 'inventory', `\`ALTER TABLE ${B}orders${B} ADD INDEX (am¶)\``));
    const found = offered(code);
    const names = labels(found);
    assert.deepEqual(names.slice(0, 4), ['id', 'amount', 'customers', 'orders']);
    assert.ok(names.includes('ADD COLUMN') && names.includes('NOT NULL'), names.join());
    const amount = found.items.find(item => item.label === 'amount');
    assert.deepEqual([amount.kind, amount.detail, amount.insert], ['column', 'orders · number', 'amount']);
    const id = found.items.find(item => item.label === 'id');
    assert.equal(id.detail, 'orders · number · primary key');
    const customers = found.items.find(item => item.label === 'customers');
    assert.deepEqual([customers.kind, customers.detail], ['table', 'inventory · 6 columns']);
    // What is replaced : the word under the cursor.
    const { text } = cursor(code);
    assert.equal(text.slice(found.from, found.to), 'am');
    // The table of the change counts as named.
    const ofTable = offered(script([...ofShop('s2', 'mysql_8', 'inventory', '`UPDATE x SET ¶`').slice(0, 2), '    "table": "customers",', ...ofShop('s2', 'mysql_8', 'inventory', '`UPDATE x SET ¶`').slice(2)]));
    assert.ok(labels(ofTable).includes('first_name'), labels(ofTable).join());
});

test('nothing is offered in a text of SQL, a comment, or a statement which is not between backticks', () => {
    assert.equal(offered(script(ofShop('s1', 'mysql_8', 'inventory', "`UPDATE orders SET note = 'am¶'`"))), null);
    assert.equal(offered(script(ofShop('s1', 'mysql_8', 'inventory', '`-- the am¶\n            UPDATE orders`'))), null);
    assert.equal(offered(script(ofShop('s1', 'mysql_8', 'inventory', '"UPDATE orders SET ¶"'))), null);
    // A name of MySQL is between backticks, not in a text : the tables are offered after `\``.
    assert.ok(labels(offered(script(ofShop('s1', 'mysql_8', 'inventory', `\`SELECT 1 FROM ${B}or¶\``)))).includes('orders'));
    // Elsewhere in the code, TypeScript offers what it offers.
    assert.equal(offered(script(ofShop('s1', 'mysql_8', 'inventory', '`SELECT 1`')).replace('return results;', 'return res¶ults;')), null);
    // A database the editor does not know : the tables of every database of the instance.
    assert.ok(labels(offered(script(ofShop('s1', 'mongodb', 'elsewhere', '`db.¶`')))).includes('events'));
});

test('a character typed opens the list only where a name comes : after FROM, SET… or the quote of a name', () => {
    const typed = (statement, character, instance = 'mysql_8', database = 'inventory') => {
        const { text, offset } = cursor(script(ofShop('t', instance, database, statement)));
        return recorded.completionsAt(text, offset, T.tables, NOW, CHANCE, character);
    };
    assert.ok(labels(typed('`SELECT 1 FROM ¶`', ' ')).includes('orders'));
    assert.ok(labels(typed(`\`UPDATE ${B}orders${B} SET ¶\``, ' ')).includes('amount'));
    assert.equal(typed('`SELECT amount ¶`', ' '), null, 'after a name, a space is a space');
    assert.equal(typed('`SELECT 1¶`', ' '), null);
    // The quote of a name of MySQL : names only, written as they are.
    const quoted = typed(`\`SELECT 1 FROM ${B}¶\``, '`');
    assert.deepEqual(labels(quoted), ['customers', 'orders']);
    assert.ok(quoted.items.every(item => item.insert === item.label));
    // A double quote is a text of MySQL, the quote of a name of PostgreSQL (a statement which quotes no name with a
    // backtick before it is taken as PostgreSQL : `SELECT 1 FROM "` alone would be).
    assert.equal(typed(`\`SELECT ${B}a${B} FROM "¶\``, '"'), null);
    const tables = { pg: { shop: { 'order lines': {} } } };
    const { text, offset } = cursor(script(ofShop('t', 'pg', 'shop', '`SELECT 1 FROM "¶`')));
    assert.deepEqual(labels(recorded.completionsAt(text, offset, tables, NOW, CHANCE, '"')), ['order lines']);
    assert.equal(recorded.completionsAt(text, offset, tables, NOW, CHANCE, '"').items[0].insert, 'order lines');
    // Out of a statement, a character typed asks for nothing : a new change is offered as a word is typed.
    const between = cursor(script(CREATED, ['¶']));
    assert.equal(recorded.completionsAt(between.text, between.offset, T.tables, NOW, CHANCE, ' '), null);
    assert.deepEqual(labels(recorded.completionsAt(between.text, between.offset, T.tables, NOW, CHANCE, null)), ['New recorded change']);
});

test('a name which is not a plain word is quoted the way the language of its statement quotes', () => {
    const tables = { pg: { shop: { 'order lines': { 'unit price': { type: 'number' } } } }, ms: { shop: { 'order lines': {} } }, my: { shop: { 'order lines': {} } } };
    const insert = (instance, statement, label) => offered(script(ofShop('q', instance, 'shop', statement)), tables).items.find(item => item.label === label).insert;
    assert.equal(insert('pg', '`UPDATE "order lines" SET ¶`', 'unit price'), '"unit price"');
    assert.equal(insert('ms', '`DELETE FROM [x] WHERE ¶`', 'order lines'), '[order lines]');
    assert.equal(insert('my', `\`DELETE FROM ${B}x${B} WHERE ¶\``, 'order lines'), `${B}order lines${B}`);
});

test('between the changes, a new change of statements of your own is offered with a new id', () => {
    const code = script(CREATED, ['¶'], DROPPED).replace('},\n    ¶,\n', '}\n    ¶\n');
    const found = offered(code);
    assert.deepEqual(labels(found), ['New recorded change']);
    const [item] = found.items;
    assert.equal(item.kind, 'snippet');
    assert.equal(item.filter, 'change');
    assert.equal(item.insert, [
        '{',
        '    "id": "20261023-090507-a1b2c3",',
        '    "operation": "RUN_SCRIPT",',
        '    "summary": "${1:What it does}",',
        '    "instance": "${2|mongodb,mysql_8|}",',
        '    "database": "${3|logs,shop,inventory|}",',
        '    "statements": [',
        '        `$0`',
        '    ]',
        '},',
    ].join('\n'));
    // The change before it has no comma : one is added after it.
    const { text } = cursor(code);
    assert.equal(text.slice(item.commaAt - 1, item.commaAt + 1), '}\n');
    // After a comma, nothing is added ; without tables, the instance and the database are typed.
    const after = offered(script(CREATED, ['ch¶']), null);
    assert.equal(after.items[0].commaAt, -1);
    assert.ok(after.items[0].insert.includes('"instance": "${2:instance}"') && after.items[0].insert.includes('"database": "${3:database}"'));
    assert.equal(cursor(script(CREATED, ['ch¶'])).text.slice(after.from, after.to), 'ch');
    // In an empty list too.
    assert.deepEqual(labels(offered(script().replace('[\n\n]', '[\n    ¶\n]'))), ['New recorded change']);
});

test('in the statements of a change, a new statement is offered ; elsewhere in a change, nothing', () => {
    const code = script(ofShop('s1', 'mysql_8', 'inventory', '`SELECT 1`', '¶'));
    const found = offered(code.replace('`SELECT 1`,', '`SELECT 1`'));
    assert.deepEqual(labels(found), ['New statement']);
    assert.equal(found.items[0].insert, '`$0`,');
    const { text } = cursor(code.replace('`SELECT 1`,', '`SELECT 1`'));
    assert.equal(text[found.items[0].commaAt - 1], '`');
    assert.equal(offered(script(ofShop('s1', 'mysql_8', 'inventory', '`SELECT 1`')).replace('"operation"', '¶"operation"')), null);
    // The comma goes after the statement before, whatever it holds ; none when it has one, or a comment is between.
    const url = cursor(script(ofShop('s2', 'mysql_8', 'inventory', "`SELECT 'http://shop.test/a' AS b`", '¶')).replace("AS b`,", 'AS b`'));
    const afterUrl = recorded.completionsAt(url.text, url.offset, T.tables, NOW, CHANCE);
    assert.equal(url.text.slice(afterUrl.items[0].commaAt - 5, afterUrl.items[0].commaAt), 'AS b`');
    const commented = cursor(script(ofShop('s3', 'mysql_8', 'inventory', '`SELECT 1`', '// more ` here\n            ¶')));
    assert.equal(recorded.completionsAt(commented.text, commented.offset, T.tables, NOW, CHANCE).items[0].commaAt, -1);
});

test('a new id is the time of now to the second and six letters of chance, as the recorder makes them', () => {
    assert.equal(recorded.newChangeId(new Date(Date.UTC(2026, 0, 2, 3, 4, 5)), [0, 15, 255]), '20260102-030405-000fff');
    assert.match(recorded.newChangeId(new Date(), [1, 2, 3]), /^\d{8}-\d{6}-010203$/);
});

// ── What became of the changes here ──────────────────────────────────────────────────────────────────────────────────

test('what became of each change here is marked beside it, and counted on the line of the first marker', () => {
    const text = script(CREATED, DROPPED, ofShop('new-one', 'mysql_8', 'inventory', '`SELECT 1`'));
    const found = recorded.scan(text);
    const faint = recorded.marksOf(found, null);
    assert.equal(faint.length, 12);
    assert.ok(faint.every(mark => mark.faint && text[mark.from] === '\\'));
    const marks = recorded.marksOf(found, {
        '20261023-012834-0a1b2c': { tone: 'on', label: 'Made here', detail: 'The panel of this server made it, and recorded it.', at: '2026-10-23T01:28:34.555Z' },
        '20261023-013107-5bf143': { tone: 'bad', label: 'Failed here', detail: "Unknown table 'uuuu'" },
    });
    const bars = marks.filter(mark => mark.change);
    assert.deepEqual(bars.map(mark => [text[mark.from], text[mark.to - 1], mark.tone]), [['{', '}', 'on'], ['{', '}', 'bad'], ['{', '}', 'warn']]);
    const notes = marks.filter(mark => mark.note);
    assert.equal(notes.length, 3);
    assert.ok(notes[0].note.startsWith('✓ Made here · 2026-10-23 '), notes[0].note);
    assert.equal(text.slice(notes[0].at - 24, notes[0].at), '"20261023-012834-0a1b2c"');
    assert.equal(notes[1].note, "✗ Failed here");
    assert.equal(notes[1].hover, "**✗ Failed here**\n\nUnknown table 'uuuu'");
    // A change the server did not list (typed here, not run) waits.
    assert.equal(notes[2].note, '◷ Waits to be made here');
    const [summary] = marks.filter(mark => mark.summary);
    assert.equal(summary.summary, '3 changes · 1 made here · 1 to make here · 1 failed here');
    assert.equal(summary.tone, 'bad');
    assert.equal(summary.at, found.start);
});

// ── The grammar ──────────────────────────────────────────────────────────────────────────────────────────────────────

/** The grammar of TypeScript of Monaco, as much of it as the region needs (its states are references, not copies). */
const BASE = {
    tokenPostfix: '.ts',
    tokenizer: {
        root: [[/[{}]/, 'delimiter.bracket'], { include: 'common' }],
        common: [[/`/, 'string', '@string_backtick'], { include: '@whitespace' }],
        whitespace: [[/[ \t\r\n]+/, ''], [/\/\/.*$/, 'comment']],
        string_backtick: [[/`/, 'string', '@pop']],
    },
};

/** The rule of a state which matches first at the start of a text, as Monarch tries them : in their order, anchored. */
function firstRule(rules, text) {
    for (const rule of rules) {
        if (!Array.isArray(rule)) continue;
        if (new RegExp('^(?:' + rule[0].source + ')').exec(text)) return rule;
    }
    return null;
}

test('in the region, the grammar of TypeScript hands each statement to the grammar of its language', () => {
    const grammar = recorded.withRecordedChanges(BASE);
    assert.notEqual(grammar.tokenizer, BASE.tokenizer);
    assert.equal(BASE.tokenizer.amRegion, undefined, 'the grammar of Monaco is not changed');
    assert.equal(grammar.tokenizer.whitespace.length, BASE.tokenizer.whitespace.length + 1);
    assert.deepEqual(firstRule(grammar.tokenizer.whitespace, '// <am-recorded-changes>')[1], { token: 'comment.am-region', next: '@amRegion' });
    assert.equal(firstRule(grammar.tokenizer.whitespace, '// <am-recorded-changes> and more'), BASE.tokenizer.whitespace[1]);
    const region = grammar.tokenizer.amRegion;
    assert.deepEqual(firstRule(region, '// </am-recorded-changes>')[1], { token: 'comment.am-region', next: '@pop' });
    const into = line => (firstRule(region, line) || [null, {}])[1].nextEmbedded;
    assert.equal(into(`\`CREATE TABLE IF NOT EXISTS ${B}uuuu${B} (`), 'mysql');
    assert.equal(into('`CREATE TABLE [dbo].[orders] ('), 'sql');
    assert.equal(into('`CREATE TABLE "public"."orders" ('), 'pgsql');
    assert.equal(into('`db.createCollection("people")`'), 'javascript');
    assert.equal(into('`UPDATE orders SET a = 1`'), 'sql');
    assert.equal(into('`SELECT 1` + "x"'), 'sql', 'a double quote after the closing backtick is no part of the statement');
    assert.deepEqual(firstRule(region, '`').slice(1)[0], { token: 'string.am-statement', next: '@amStatementStart' });
    assert.equal(region[region.length - 1].include, 'common');
});

test('a statement ends at the first backtick no backslash escapes, as Monarch looks for it', () => {
    const [[ending, action]] = recorded.withRecordedChanges(BASE).tokenizer.amStatement;
    assert.deepEqual(action, { token: 'string.am-statement', next: '@pop', nextEmbedded: '@pop' });
    // Monarch finds where an embedded language ends by searching the line with the rule (monarchLexer.js,
    // _findLeavingNestedLanguageOffset), then matches the rule there.
    const end = line => line.search(new RegExp(ending.source));
    assert.equal(end('    ) ENGINE = InnoDB`'), 21);
    assert.equal(end(`    ${B}id${B} BIGINT,`), -1);
    assert.equal(end(`DROP TABLE ${B}uuuu${B}\``), 19);
    assert.equal(end('a \\\\` + 1'), 2, 'an escaped backslash, then the closing backtick');
    assert.equal(end('a \\\\\\` b'), -1, 'an escaped backslash, then an escaped backtick');
    assert.equal(end('`'), 0);
    // A statement which starts on the line after its backtick takes the language of that line.
    const start = recorded.withRecordedChanges(BASE).tokenizer.amStatementStart;
    assert.equal(firstRule(start, `UPDATE ${B}a${B} SET b = 1`)[1].nextEmbedded, 'mysql');
    assert.equal(firstRule(start, 'db.a.drop()')[1].nextEmbedded, 'javascript');
    assert.equal(firstRule(start, 'UPDATE a SET b = 1')[1].nextEmbedded, 'sql');
    assert.equal(firstRule(start, '   ')[1], '');
});

// ── In Monaco ────────────────────────────────────────────────────────────────────────────────────────────────────────

/** A Monaco of a test : what register() uses, with models which hold a text. */
function fakeMonaco() {
    const made = { tokens: [], completion: null, created: [] };
    class Range {
        constructor(startLineNumber, startColumn, endLineNumber, endColumn) {
            Object.assign(this, { startLineNumber, startColumn, endLineNumber, endColumn });
        }
    }
    const monaco = {
        Range,
        editor: {
            models: [],
            getModels() { return this.models; },
            onDidCreateModel(run) { made.created.push(run); return { dispose() {} }; },
        },
        languages: {
            getLanguages: () => [{ id: 'json' }, { id: 'typescript', loader: () => Promise.resolve({ language: BASE }) }],
            setMonarchTokensProvider(id, grammar) { made.tokens.push({ id, grammar }); return { dispose() {} }; },
            registerCompletionItemProvider(id, provider) { made.completion = { id, provider }; return { dispose() {} }; },
            CompletionItemKind: { Field: 3, Struct: 6, Keyword: 17, Snippet: 27, Text: 18 },
            CompletionItemInsertTextRule: { InsertAsSnippet: 4 },
            CompletionTriggerKind: { Invoke: 0, TriggerCharacter: 1, TriggerForIncompleteCompletions: 2 },
        },
    };
    return { monaco, made };
}

function fakeModel(text, language = 'typescript') {
    const lines = () => text.split('\n');
    const model = {
        decorations: [],
        disposed: false,
        listeners: {},
        isDisposed: () => model.disposed,
        getLanguageId: () => language,
        getValue: () => text,
        setValue(value) { text = value; (model.listeners.content || []).forEach(run => run()); },
        getPositionAt(offset) {
            const before = text.slice(0, offset).split('\n');
            return { lineNumber: before.length, column: before[before.length - 1].length + 1 };
        },
        getOffsetAt(position) {
            return lines().slice(0, position.lineNumber - 1).reduce((sum, line) => sum + line.length + 1, 0) + position.column - 1;
        },
        getLineMaxColumn: line => lines()[line - 1].length + 1,
        deltaDecorations(old, decorations) {
            model.decorations = decorations;
            return decorations.map((_, at) => `d${at}`);
        },
        onDidChangeContent(run) { (model.listeners.content = model.listeners.content || []).push(run); },
        onDidChangeLanguage() {},
        onWillDispose() {},
    };
    return model;
}

test('in Monaco : the grammar replaces the one of TypeScript, statements are marked, and what is offered is inserted', async () => {
    const { monaco, made } = fakeMonaco();
    const text = script(CREATED, DROPPED);
    const model = fakeModel(text);
    monaco.editor.models.push(model);
    recorded.register(monaco, { tables: () => T.tables });
    // At once a factory (a promise), for the code shown before the grammar is read ; then the grammar itself.
    assert.equal(made.tokens.length, 1);
    assert.equal(typeof made.tokens[0].grammar.then, 'function');
    const grammar = await made.tokens[0].grammar;
    assert.ok(grammar.tokenizer.amRegion);
    await new Promise(done => setTimeout(done, 0));
    assert.equal(made.tokens.length, 2);
    assert.equal(made.tokens[1].grammar, grammar);
    // The faint backslashes of the model there already.
    assert.equal(model.decorations.length, 12);
    const first = model.decorations[0];
    assert.deepEqual([first.range.startLineNumber, first.range.startColumn, first.range.endColumn, first.options.inlineClassName], [13, 41, 42, 'amRcFaint']);
    assert.equal(text.split('\n')[12].slice(40, 42), '\\`');
    // What this server did : a bar beside each change, a note after its id, a count on the line of the first marker.
    const editor = { getModel: () => model, onDidChangeModel() {} };
    recorded.setStates(editor, { '20261023-012834-0a1b2c': { tone: 'on', label: 'Made here', detail: 'Made.', at: null } });
    const bars = model.decorations.filter(decoration => decoration.options.linesDecorationsClassName);
    assert.deepEqual(bars.map(bar => [bar.range.startLineNumber, bar.range.endLineNumber, bar.options.linesDecorationsClassName]), [[5, 22, 'amRcBar amRcBar--on'], [23, 33, 'amRcBar amRcBar--warn']]);
    const notes = model.decorations.filter(decoration => decoration.options.after);
    assert.deepEqual(notes.map(note => [note.range.startLineNumber, note.range.startColumn, note.options.after.content, note.options.after.inlineClassName]), [
        [6, 40, '   ✓ Made here', 'amRcNote amRcNote--on'],
        [24, 40, '   ◷ Waits to be made here', 'amRcNote amRcNote--warn'],
        [3, 25, '   2 changes · 1 made here · 1 to make here', 'amRcNote amRcNote--warn'],
    ]);
    assert.ok(model.decorations.some(decoration => decoration.options.hoverMessage && decoration.range.startColumn === 1 && decoration.range.startLineNumber === 6));
    // Another editor, or none : the marks of the states go.
    recorded.setStates({ getModel: () => null, onDidChangeModel() {} }, null);
    assert.equal(model.decorations.length, 12);
    // A model made later is watched too ; code which is no TypeScript is not.
    const later = fakeModel(text, 'javascript');
    made.created.forEach(run => run(later));
    assert.equal(later.decorations.length, 0);

    // What is offered, as Monaco takes it.
    assert.equal(made.completion.id, 'typescript');
    const { text: typed, offset } = cursor(script(ofShop('s1', 'mysql_8', 'inventory', `\`ALTER TABLE ${B}orders${B} DROP COLUMN am¶\``)));
    const typedModel = fakeModel(typed);
    const answer = made.completion.provider.provideCompletionItems(typedModel, typedModel.getPositionAt(offset));
    const amount = answer.suggestions.find(item => item.label === 'amount');
    assert.deepEqual([amount.kind, amount.insertText, amount.filterText, amount.insertTextRules], [3, 'amount', 'amount', undefined]);
    const at = typedModel.getPositionAt(offset);
    assert.deepEqual([amount.range.startLineNumber, amount.range.startColumn, amount.range.endColumn], [at.lineNumber, at.column - 2, at.column]);
    assert.ok(answer.suggestions.findIndex(item => item.label === 'amount') < answer.suggestions.findIndex(item => item.label === 'ADD'));
    // A new change : a snippet, with the comma the change before it lacks.
    const { text: between, offset: there } = cursor(script(CREATED, ['¶']).replace('},\n    ¶', '}\n    ¶'));
    const betweenModel = fakeModel(between);
    const [snippet] = made.completion.provider.provideCompletionItems(betweenModel, betweenModel.getPositionAt(there)).suggestions;
    assert.equal(snippet.insertTextRules, 4);
    assert.match(snippet.insertText, /^\{\n {4}"id": "\d{8}-\d{6}-[0-9a-f]{6}",/);
    const [comma] = snippet.additionalTextEdits;
    assert.equal(comma.text, ',');
    assert.equal(between.split('\n')[comma.range.startLineNumber - 1].slice(0, comma.range.startColumn - 1), '    }');
    // A space typed after a name of a column : nothing ; after FROM : the tables.
    const space = { triggerKind: 1, triggerCharacter: ' ' };
    const { text: spaced, offset: here } = cursor(script(ofShop('s1', 'mysql_8', 'inventory', '`SELECT amount ¶ FROM orders`')));
    const spacedModel = fakeModel(spaced);
    assert.equal(made.completion.provider.provideCompletionItems(spacedModel, spacedModel.getPositionAt(here), space), null);
    const { text: from, offset: fromHere } = cursor(script(ofShop('s1', 'mysql_8', 'inventory', '`SELECT amount FROM ¶`')));
    const fromModel = fakeModel(from);
    assert.ok(made.completion.provider.provideCompletionItems(fromModel, fromModel.getPositionAt(fromHere), space).suggestions.some(item => item.label === 'orders'));
    // Code without the list : nothing.
    const plain = fakeModel('const a = 1;');
    assert.equal(made.completion.provider.provideCompletionItems(plain, { lineNumber: 1, column: 5 }), null);
});
