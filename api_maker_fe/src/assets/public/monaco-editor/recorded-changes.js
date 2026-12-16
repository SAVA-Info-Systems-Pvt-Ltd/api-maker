/* eslint-disable */
/**
 * The recorded changes of a migration script, in the code editors.
 *
 * The panel records what is done to tables, collections, indexes and databases into a migration script : a list of
 * changes between two markers (`// <am-recorded-changes>` … `// </am-recorded-changes>`), each with the statements
 * which ran, written between backticks so they read as SQL (`recorder/script.rs` of the server writes them,
 * and reads them back). This file makes that list good to read and to write in the editor :
 *  - a statement is coloured as the SQL of its database (MySQL and MariaDB, PostgreSQL) or as the JavaScript of the
 *    MongoDB shell. Which one is told from how the statement quotes its names, on its first line : a name between
 *    backticks is MySQL, between double quotes PostgreSQL ;
 *  - the backslash of an escape which only quotes (`\``, `\\`, `\${`) is faint, so the names of MySQL read as names ;
 *  - in a statement, the tables of the database of its change and their columns are offered as they are typed ;
 *  - in the list, a new change of statements of your own is offered (with a new id), and a new statement in a change ;
 *  - what became of each change on this server, when the page says it (`setStates`) : a coloured bar beside the
 *    change, a few words after its id, the whole of it on hover, and a count on the line of the first marker.
 *
 * The first part needs no editor and no browser : `tests/editor/recorded-changes.test.js` runs it under Node. The
 * last part (`register`) hands it to Monaco.
 */
(function(root, factory) {
    const made = factory();
    if (typeof module === 'object' && module.exports) module.exports = made;
    else root.AmRecordedChanges = made;
}(typeof self !== 'undefined' ? self : this, function() {
    'use strict';

    const START = '// <am-recorded-changes>';
    const END = '// </am-recorded-changes>';

    // ── Which SQL a statement is written in ─────────────────────────────────────────────────────────────────────────

    /**
     * What the first line of a statement starts with, for each language it can be written in, in the order they are
     * tried : the text after the backtick, up to the closing backtick (an escape pair `\x` is one step, so an escaped
     * backtick never closes it). The grammar of the editor looks ahead with the same patterns from the backtick, so
     * the colours and what is offered agree.
     */
    const DIALECTS = [
        // `db.createCollection(…)` : a command of the MongoDB shell.
        { id: 'javascript', ahead: '\\s*db\\.' },
        // A name between backticks (written \` between the backticks of the statement) : MySQL, MariaDB.
        { id: 'mysql', ahead: '(?:[^`\\\\]|\\\\[^`])*\\\\`' },
        // A name between double quotes : PostgreSQL.
        { id: 'pgsql', ahead: '(?:[^`\\\\]|\\\\[^`])*"' },
    ];
    /** What a statement which quotes no name is coloured as. */
    const PLAIN_SQL = 'sql';

    const blankLine = function(line) { return /^[ \t]*$/.test(line); };

    /**
     * The language of a statement, from its text as written between the backticks : its first line, or the first
     * line which says something when the statement starts on the line after its backtick.
     */
    function dialectOf(raw) {
        const lines = String(raw || '').split('\n');
        const first = blankLine(lines[0]) ? (lines.find(function(line) { return !blankLine(line); }) || '') : lines[0];
        for (const dialect of DIALECTS) {
            if (new RegExp('^(?:' + dialect.ahead + ')').test(first)) return dialect.id;
        }
        return PLAIN_SQL;
    }

    // ── Reading the list ────────────────────────────────────────────────────────────────────────────────────────────

    /** A text of quotes from its opening quote, to its closing one or the end of its line. */
    function quoted(text, at, end) {
        const quote = text[at];
        let value = '';
        let to = at + 1;
        while (to < end && text[to] !== '\n') {
            const letter = text[to];
            if (letter === '\\' && to + 1 < end) {
                value += text[to + 1];
                to += 2;
                continue;
            }
            to++;
            if (letter === quote) return { kind: 'string', from: at, to, contentFrom: at + 1, contentTo: to - 1, value, closed: true };
            value += letter;
        }
        return { kind: 'string', from: at, to, contentFrom: at + 1, contentTo: to, value, closed: false };
    }

    /** What an escape between backticks stands for, the letter after the backslash given. */
    const ESCAPED = { n: '\n', t: '\t', r: '\r', b: '\b', f: '\f', v: '\v', '0': '\0' };
    /** The escapes which only quote : the backslash is faint. */
    const QUOTING = '`\\${}';

    /**
     * A text between backticks from its opening one : where it ends, what it holds (its escapes read as JavaScript
     * reads them, as far as a list of changes needs), where the backslashes of the escapes which only quote are, and
     * where a `${` would put code into it.
     */
    function template(text, at, end) {
        const read = { kind: 'template', from: at, contentFrom: at + 1, value: '', quoting: [], interpolations: [], closed: false };
        let value = '';
        let to = at + 1;
        while (to < end) {
            const letter = text[to];
            if (letter === '`') {
                read.contentTo = to;
                read.to = to + 1;
                read.closed = true;
                break;
            }
            if (letter === '\\' && to + 1 < end) {
                const next = text[to + 1];
                if (QUOTING.indexOf(next) >= 0) read.quoting.push(to);
                if (next === '\n') {
                    to += 2;
                    continue;
                }
                if (next === 'u' || next === 'x') {
                    const braced = next === 'u' && text[to + 2] === '{';
                    const digits = braced ? /^\{([0-9a-fA-F]+)\}/.exec(text.slice(to + 2, to + 12)) : new RegExp('^[0-9a-fA-F]{' + (next === 'u' ? 4 : 2) + '}').exec(text.slice(to + 2, to + 6));
                    if (digits) {
                        const code = parseInt(braced ? digits[1] : digits[0], 16);
                        value += code <= 0x10FFFF ? String.fromCodePoint(code) : '';
                        to += 2 + digits[0].length;
                        continue;
                    }
                }
                value += Object.prototype.hasOwnProperty.call(ESCAPED, next) ? ESCAPED[next] : next;
                to += 2;
                continue;
            }
            if (letter === '$' && text[to + 1] === '{') read.interpolations.push(to);
            value += letter === '\r' ? '' : letter;
            to++;
        }
        if (!read.closed) {
            read.contentTo = end;
            read.to = end;
        }
        read.value = value;
        return read;
    }

    /**
     * The list of the recorded changes of a script, read as far as the editor needs it, and never refused : what it
     * holds while a person types in it is read as well as it can be. Null for code without the first marker.
     *
     *   { start, end              the markers, from the first to after the last
     *     list: { from, to }      the list, from its `[` to after its `]` (null when there is none yet)
     *     changes: [{ index, from, to, values: { id, instance, database, table, … : { value, from, to } },
     *                 statementsList: { from, to } | null, statements: [statement] }]
     *     statements: [{ kind: 'template' | 'string', change, from, to, contentFrom, contentTo, value, closed,
     *                    quoting, interpolations, dialect }] }
     */
    function scan(text) {
        const start = text.indexOf(START);
        if (start < 0) return null;
        const after = text.indexOf(END, start);
        const end = after < 0 ? text.length : after;
        const found = { start, end: after < 0 ? text.length : after + END.length, list: null, changes: [], statements: [] };
        const from = start + START.length;
        // The list follows the `=` of the declaration : the `[]` of its type is not it.
        const equals = text.indexOf('=', from);
        const open = text.indexOf('[', equals >= 0 && equals < end ? equals : from);
        if (open < 0 || open >= end) return found;
        const stack = [];
        let key = null; // the key whose value comes next, in an object
        let candidate = null; // what was read in an object, which is a key when a colon follows it
        const top = function() { return stack[stack.length - 1]; };
        const value = function(read) {
            const holder = top();
            if (!holder) return;
            if (holder.type === '{') {
                if (key === null) {
                    candidate = read;
                    return;
                }
                if (holder.change && (read.kind === 'string' || read.kind === 'template')) holder.change.values[key] = { value: read.value, from: read.from, to: read.to };
                key = null;
                return;
            }
            if (holder.statementsOf && (read.kind === 'string' || read.kind === 'template')) {
                const statement = Object.assign({ change: holder.statementsOf.index }, read);
                statement.dialect = dialectOf(read.kind === 'template' ? text.slice(read.contentFrom, read.contentTo) : read.value);
                holder.statementsOf.statements.push(statement);
                found.statements.push(statement);
            }
        };
        let at = open;
        while (at < end) {
            const letter = text[at];
            if (letter === '/' && text[at + 1] === '/') {
                const line = text.indexOf('\n', at);
                at = line < 0 || line > end ? end : line;
                continue;
            }
            if (letter === '/' && text[at + 1] === '*') {
                const close = text.indexOf('*/', at + 2);
                at = close < 0 || close > end ? end : close + 2;
                continue;
            }
            if (letter === '"' || letter === '\'') {
                const read = quoted(text, at, end);
                value(read);
                at = read.to;
                continue;
            }
            if (letter === '`') {
                const read = template(text, at, end);
                value(read);
                at = read.to;
                continue;
            }
            if (letter === '[' || letter === '{') {
                const holder = top();
                const entry = { type: letter, from: at };
                if (!holder) {
                    entry.list = true;
                    found.list = { from: at, to: end };
                } else if (letter === '{' && holder.list) {
                    entry.change = { index: found.changes.length, from: at, to: end, values: {}, statementsList: null, statements: [] };
                    found.changes.push(entry.change);
                } else if (letter === '[' && holder.change && key === 'statements') {
                    entry.statementsOf = holder.change;
                    holder.change.statementsList = { from: at, to: end };
                }
                key = null;
                candidate = null;
                stack.push(entry);
                at++;
                continue;
            }
            if (letter === ']' || letter === '}') {
                const entry = stack.pop();
                at++;
                key = null;
                candidate = null;
                if (!entry) continue;
                if (entry.change) entry.change.to = at;
                if (entry.statementsOf) entry.statementsOf.statementsList.to = at;
                if (entry.list) {
                    found.list.to = at;
                    break;
                }
                continue;
            }
            if (letter === ':') {
                if (candidate) key = candidate.value;
                candidate = null;
                at++;
                continue;
            }
            if (letter === ',') {
                key = null;
                candidate = null;
                at++;
                continue;
            }
            if (/[A-Za-z_$0-9.+-]/.test(letter)) {
                // A key without quotes (JSON5), or a value : a number, true, false, null.
                let to = at + 1;
                while (to < end && /[\w$.+-]/.test(text[to])) to++;
                const holder = top();
                if (holder && holder.type === '{' && key === null) candidate = { kind: 'word', value: text.slice(at, to), from: at, to };
                else key = null;
                at = to;
                continue;
            }
            at++;
        }
        return found;
    }

    // ── What is offered as it is typed ──────────────────────────────────────────────────────────────────────────────

    /** The words of SQL offered in a statement, after the names of the database. */
    const KEYWORDS = [
        'ADD', 'ADD COLUMN', 'ALTER COLUMN', 'ALTER TABLE', 'AND', 'AS', 'ASC', 'AUTO_INCREMENT', 'BEGIN', 'BETWEEN',
        'BIGINT', 'BOOLEAN', 'BY', 'CASCADE', 'CASE', 'CHECK', 'COLUMN', 'COMMENT', 'COMMIT', 'CONSTRAINT', 'CREATE INDEX',
        'CREATE TABLE', 'CREATE UNIQUE INDEX', 'CREATE VIEW', 'CURRENT_TIMESTAMP', 'DATE', 'DECIMAL', 'DEFAULT', 'DELETE FROM',
        'DESC', 'DISTINCT', 'DROP COLUMN', 'DROP INDEX', 'DROP TABLE', 'ELSE', 'END', 'EXISTS', 'FALSE', 'FOREIGN KEY',
        'FROM', 'GROUP BY', 'IF EXISTS', 'IF NOT EXISTS', 'IN', 'INDEX', 'INNER JOIN', 'INSERT INTO', 'INT', 'INTEGER', 'IS NOT NULL',
        'IS NULL', 'JOIN', 'LEFT JOIN', 'LIKE', 'LIMIT', 'MODIFY COLUMN', 'NOT', 'NOT NULL', 'NULL', 'ON', 'ON DELETE CASCADE',
        'OR', 'ORDER BY', 'PRIMARY KEY', 'REFERENCES', 'RENAME COLUMN', 'RENAME TO', 'SELECT', 'SET', 'TEXT', 'THEN',
        'TIMESTAMP', 'TRUE', 'UNIQUE', 'UPDATE', 'VALUES', 'VARCHAR', 'WHEN', 'WHERE',
    ];

    /** The statement of the list which holds an offset between its backticks or quotes. */
    function statementAt(found, offset) {
        for (const statement of found.statements) {
            if (offset >= statement.contentFrom && offset <= statement.contentTo && (statement.closed ? offset < statement.to : true)) return statement;
        }
        return null;
    }

    /** Whether the text of a statement before a place ends in a text of SQL or in a comment : nothing is offered there. */
    function inTextOrComment(before, dialect) {
        let quote = null;
        for (let at = 0; at < before.length; at++) {
            const letter = before[at];
            if (quote) {
                if (letter === '\\' && (dialect === 'mysql' || dialect === 'javascript')) at++;
                else if (letter === quote) quote = null;
                continue;
            }
            if (letter === '\'' || (letter === '"' && (dialect === 'mysql' || dialect === 'javascript'))) quote = letter;
            else if (letter === '-' && before[at + 1] === '-') {
                const line = before.indexOf('\n', at);
                if (line < 0) return true;
                at = line;
            } else if (letter === '/' && before[at + 1] === '*') {
                const close = before.indexOf('*/', at + 2);
                if (close < 0) return true;
                at = close + 1;
            }
        }
        return quote !== null;
    }

    /** The tables a statement names, as SQL writes them after TABLE, INTO, UPDATE, FROM, JOIN, REFERENCES. */
    function tablesNamed(statement) {
        const named = [];
        const name = '(?:\\\\?`((?:[^`\\\\]|\\\\[^`])+?)\\\\?`|"([^"]+)"|\\[([^\\]]+)\\]|([A-Za-z_][\\w$]*))';
        const pattern = new RegExp('\\b(?:TABLE|INTO|UPDATE|FROM|JOIN|REFERENCES|ON)\\s+(?:IF\\s+(?:NOT\\s+)?EXISTS\\s+)?(?:' + name + '\\s*\\.\\s*)?' + name, 'gi');
        let match;
        while ((match = pattern.exec(statement))) {
            const table = match[5] || match[6] || match[7] || match[8];
            if (table && named.indexOf(table) < 0) named.push(table);
        }
        return named;
    }

    /** The tables of the database of a change, by name : `tables` is what the backend answers (`language-types`). */
    function tablesOf(change, tables) {
        const instance = change && change.values.instance && change.values.instance.value;
        const database = change && change.values.database && change.values.database.value;
        const ofInstance = tables && instance ? tables[instance] : null;
        if (!ofInstance) return {};
        if (database && ofInstance[database]) return ofInstance[database];
        // The database is not known here (yet) : the tables of every database of the instance.
        const all = {};
        Object.keys(ofInstance).forEach(function(name) { Object.assign(all, ofInstance[name]); });
        return all;
    }

    /** How a name is written in a statement of a language : as it is when it can be, else quoted its way. */
    function nameIn(dialect, name) {
        if (/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) return name;
        if (dialect === 'mysql') return '\\`' + name + '\\`';
        if (dialect === 'sql') return '[' + name + ']';
        return '"' + name + '"';
    }

    function describeColumn(table, column) {
        const parts = [table, column.type || 'value'];
        if (column.primary) parts.push('primary key');
        if (column.required) parts.push('required');
        return parts.join(' · ');
    }

    /** The words of SQL a name comes after : a space typed after one of them opens the list. */
    const NAME_AFTER = [
        'ADD', 'ALTER', 'AND', 'BY', 'CHANGE', 'COLUMN', 'DROP', 'EXISTS', 'FROM', 'INDEX', 'INTO', 'JOIN', 'KEY', 'MODIFY',
        'ON', 'OR', 'REFERENCES', 'RENAME', 'SELECT', 'SET', 'TABLE', 'TO', 'UPDATE', 'WHERE',
    ];

    /** The quotes a language opens a name with, as typed between the backticks of a statement. */
    const NAME_QUOTES = { mysql: ['\\`'], sql: ['[', '"'], pgsql: ['"'], javascript: [] };

    /**
     * What is offered in a statement : the columns of the tables it names, the tables of its database, the words of
     * SQL. `typed` is the character which asked (null when a word is typed, or on demand) : a space asks after a word a
     * name follows only, a quote asks for names only, and only the quote the language opens a name with.
     */
    function inStatement(found, statement, text, offset, tables, typed) {
        const before = text.slice(statement.contentFrom, offset);
        if (inTextOrComment(before, statement.dialect)) return null;
        if (typed === ' ') {
            const previous = /([A-Za-z_]+)\s+$/.exec(before);
            if (!previous || NAME_AFTER.indexOf(previous[1].toUpperCase()) < 0) return null;
        }
        const quoted = typed && typed !== ' ';
        if (quoted && !NAME_QUOTES[statement.dialect].some(function(quote) { return before.endsWith(quote); })) return null;
        const word = /[A-Za-z0-9_$]*$/.exec(before)[0];
        let to = offset;
        while (to < statement.contentTo && /[A-Za-z0-9_$]/.test(text[to])) to++;
        const change = found.changes[statement.change];
        const ofDatabase = tablesOf(change, tables);
        const items = [];
        const named = tablesNamed(statement.value);
        const table = change.values.table && change.values.table.value;
        if (table && named.indexOf(table) < 0) named.push(String(table).split('.').pop());
        const columnsSeen = {};
        named.forEach(function(name) {
            const columns = ofDatabase[name];
            if (!columns) return;
            Object.keys(columns).forEach(function(column) {
                if (columnsSeen[column]) return;
                columnsSeen[column] = true;
                items.push({ label: column, kind: 'column', insert: nameIn(statement.dialect, column), detail: describeColumn(name, columns[column] || {}), sort: 0 });
            });
        });
        Object.keys(ofDatabase).forEach(function(name) {
            const count = Object.keys(ofDatabase[name] || {}).length;
            items.push({ label: name, kind: 'table', insert: nameIn(statement.dialect, name), detail: (change.values.database ? change.values.database.value + ' · ' : '') + count + ' column' + (count === 1 ? '' : 's'), sort: 1 });
        });
        if (statement.dialect !== 'javascript' && !quoted) {
            KEYWORDS.forEach(function(keyword) {
                items.push({ label: keyword, kind: 'keyword', insert: keyword, sort: 2 });
            });
        }
        // A quoted name is written as it is : its quote is typed already.
        if (quoted) items.forEach(function(item) { item.insert = item.label; });
        return { from: offset - word.length, to, items };
    }

    /** A new id of a change, as the recorder makes them : the time to the second (UTC) and six letters of chance. */
    function newChangeId(now, chance) {
        const pad = function(n) { return String(n).padStart(2, '0'); };
        const day = now.getUTCFullYear() + pad(now.getUTCMonth() + 1) + pad(now.getUTCDate());
        const time = pad(now.getUTCHours()) + pad(now.getUTCMinutes()) + pad(now.getUTCSeconds());
        const letters = Array.prototype.map.call(chance, function(byte) { return ('0' + (byte & 255).toString(16)).slice(-2); }).join('');
        return day + '-' + time + '-' + letters.slice(0, 6).padEnd(6, '0');
    }

    /** A text as a snippet of the editor writes it : `$`, `}` and `\` are its own. */
    function snippetText(text) {
        return String(text).replace(/[\\$}]/g, '\\$&');
    }

    /** A choice of a snippet : `${2|a,b|}`, or a place to type when there is nothing to choose from. */
    function choice(index, values, hint) {
        const unique = values.filter(function(value, at) { return value && values.indexOf(value) === at; });
        if (!unique.length) return '${' + index + ':' + hint + '}';
        return '${' + index + '|' + unique.map(function(value) { return String(value).replace(/[\\,|$}]/g, '\\$&'); }).join(',') + '|}';
    }

    /**
     * Where a comma goes for an item written at `from` : after the item before it (which ends at `end`), when only
     * spaces and comments stand between them. -1 when there is no item before it, or a comma already.
     */
    function commaAfter(text, end, from) {
        if (end < 0) return -1;
        let at = end;
        while (at < from) {
            if (/\s/.test(text[at])) at++;
            else if (text.startsWith('//', at)) at = Math.min(from, text.indexOf('\n', at) < 0 ? from : text.indexOf('\n', at));
            else if (text.startsWith('/*', at)) at = text.indexOf('*/', at + 2) < 0 ? from : text.indexOf('*/', at + 2) + 2;
            else return text[at] === ',' ? -1 : end;
        }
        return end;
    }

    /** Where the last of these items (`{ from, to }`) which ends before `from` ends : -1 when none does. */
    function endBefore(items, from) {
        let end = -1;
        items.forEach(function(item) { if (item.to <= from && item.to > end) end = item.to; });
        return end;
    }

    /** What is offered in the list but in no statement : a new change, or a new statement of a change. */
    function inList(found, text, offset, tables, now, chance) {
        const word = /[A-Za-z_$][\w$]*$/.exec(text.slice(0, offset));
        const from = offset - (word ? word[0].length : 0);
        const changeAt = found.changes.find(function(change) { return offset > change.from && offset < change.to; });
        const items = [];
        if (changeAt) {
            const list = changeAt.statementsList;
            if (!list || offset <= list.from || offset >= list.to) return null;
            // A new statement of the change.
            const comma = commaAfter(text, endBefore(changeAt.statements, from), from);
            items.push({ label: 'New statement', kind: 'snippet', insert: '`$0`,', filter: 'statement', detail: 'A statement more of this change, between backticks', sort: 0, commaAt: comma });
            return { from, to: offset, items };
        }
        // A new change, of statements of your own.
        const comma = commaAfter(text, endBefore(found.changes, from), from);
        const instances = tables ? Object.keys(tables) : [];
        const databases = [];
        instances.forEach(function(instance) { Object.keys(tables[instance] || {}).forEach(function(database) { databases.push(database); }); });
        const id = newChangeId(now, chance);
        const insert = [
            '{',
            '    "id": "' + snippetText(id) + '",',
            '    "operation": "RUN_SCRIPT",',
            '    "summary": "${1:What it does}",',
            '    "instance": "' + choice(2, instances, 'instance') + '",',
            '    "database": "' + choice(3, databases, 'database') + '",',
            '    "statements": [',
            '        `$0`',
            '    ]',
            '},',
        ].join('\n');
        items.push({
            label: 'New recorded change',
            kind: 'snippet',
            insert,
            filter: 'change',
            detail: 'Statements of your own, with a new id : each server runs them once, in their order',
            doc: 'A change written by hand runs like a recorded one : once on each server, after the changes before it. Its id (`' + id + '`) is new : keep it as it is once the change is on another server.',
            sort: 0,
            commaAt: comma,
        });
        return { from, to: offset, items };
    }

    /**
     * What is offered at a place of the code (an offset), or null : names of the database and words of SQL in a
     * statement, a new change or a new statement elsewhere in the list. `tables` is what the backend answers
     * (`language-types` : instance → database → table → columns) ; `now` and `chance` make the id of a new change ;
     * `typed` is the character which asked, when one did (Monaco's trigger characters).
     */
    function completionsAt(text, offset, tables, now, chance, typed) {
        const found = scan(text);
        if (!found || !found.list || offset <= found.list.from || offset >= found.list.to) return null;
        const statement = statementAt(found, offset);
        if (statement) return statement.kind === 'template' ? inStatement(found, statement, text, offset, tables, typed || null) : null;
        // A character typed asks in a statement only : a new change or statement is offered as a word is typed.
        if (typed) return null;
        return inList(found, text, offset, tables, now || new Date(), chance || [0, 0, 0]);
    }

    // ── What became of the changes here ─────────────────────────────────────────────────────────────────────────────

    const GLYPHS = { on: '✓', info: '✓', warn: '◷', bad: '✗' };
    /** How many faint backslashes are marked at most. */
    const MOST_FAINT = 5000;

    /** A time as the notes write it : `2026-10-23 01:28`, in the time of the browser. */
    function timeText(at) {
        const time = at ? new Date(at) : null;
        if (!time || isNaN(time.getTime())) return '';
        const pad = function(n) { return String(n).padStart(2, '0'); };
        return time.getFullYear() + '-' + pad(time.getMonth() + 1) + '-' + pad(time.getDate()) + ' ' + pad(time.getHours()) + ':' + pad(time.getMinutes());
    }

    /** What a change the server does not list yet is (typed in the editor, not saved, or saved after the page asked). */
    const NOT_LISTED = { tone: 'warn', label: 'Waits to be made here', detail: 'This server has not made it : the next run of the script makes it here.' };

    /**
     * The marks of the list, by offsets : the faint backslashes, and what became of each change here when `states`
     * says it (`{ [id]: { tone: 'on' | 'warn' | 'bad' | 'info', label, detail, at } }`, every change of the script
     * the server read : a change it does not list waits to be made here).
     *   { from, to, faint }                         a backslash
     *   { from, to, tone, change }                  the lines of a change : a bar of its colour
     *   { at, endOfLine, tone, note, hover }        the line of an id : its note, and the whole of it on hover
     *   { at, endOfLine, summary }                  the line of the first marker : how many changes are where
     */
    function marksOf(found, states) {
        const marks = [];
        found.statements.forEach(function(statement) {
            (statement.quoting || []).forEach(function(at) {
                // A list of thousands of changes : past this many, the backslashes stay as they are (the editor redraws
                // every mark as the code changes).
                if (marks.length < MOST_FAINT) marks.push({ from: at, to: at + 1, faint: true });
            });
        });
        if (!states) return marks;
        const counts = { on: 0, info: 0, warn: 0, bad: 0 };
        let known = 0;
        found.changes.forEach(function(change) {
            const id = change.values.id;
            if (!id || !id.value) return;
            const state = Object.prototype.hasOwnProperty.call(states, id.value) ? states[id.value] : NOT_LISTED;
            known++;
            const tone = GLYPHS[state.tone] ? state.tone : 'info';
            counts[tone]++;
            const when = timeText(state.at);
            marks.push({ from: change.from, to: change.to, tone, change: true });
            marks.push({
                at: id.to,
                endOfLine: true,
                tone,
                note: GLYPHS[tone] + ' ' + (state.label || '') + (when ? ' · ' + when : ''),
                hover: '**' + GLYPHS[tone] + ' ' + (state.label || '') + '**' + (state.detail ? '\n\n' + state.detail : '') + (when ? '\n\n' + when : ''),
            });
        });
        if (known) {
            const parts = [found.changes.length + ' change' + (found.changes.length === 1 ? '' : 's')];
            if (counts.on + counts.info) parts.push((counts.on + counts.info) + ' made here');
            if (counts.warn) parts.push(counts.warn + ' to make here');
            if (counts.bad) parts.push(counts.bad + ' failed here');
            marks.push({ at: found.start, endOfLine: true, summary: parts.join(' · '), tone: counts.bad ? 'bad' : counts.warn ? 'warn' : 'on' });
        }
        return marks;
    }

    // ── The editor ──────────────────────────────────────────────────────────────────────────────────────────────────

    /**
     * The grammar of TypeScript with the list of recorded changes in it : in the region, a text between backticks is
     * a statement, coloured by the grammar of its language (Monaco's own), up to its closing backtick. `base` is the
     * grammar of TypeScript of Monaco ; it is not changed.
     */
    function withRecordedChanges(base) {
        const language = Object.assign({}, base);
        const tokenizer = Object.assign({}, base.tokenizer);
        const opening = function(next) { return { token: 'string.am-statement', next: next }; };
        const into = function(dialect) { return { token: 'string.am-statement', next: '@amStatement', nextEmbedded: dialect }; };
        // Its first character is matched, then matched again by the language of the statement (@rematch) : Monarch
        // enters no language on a match of no character.
        const startsAs = function(dialect) { return { token: '@rematch', switchTo: '@amStatement', nextEmbedded: dialect }; };
        tokenizer.whitespace = [[/\/\/\s*<am-recorded-changes>[ \t]*$/, { token: 'comment.am-region', next: '@amRegion' }]].concat(base.tokenizer.whitespace);
        tokenizer.amRegion = [[/\/\/\s*<\/am-recorded-changes>[ \t]*$/, { token: 'comment.am-region', next: '@pop' }]]
            // A statement which starts on the line after its backtick : its first line which says something tells its language.
            .concat([[/`(?=[ \t]*$)/, opening('@amStatementStart')]])
            .concat(DIALECTS.map(function(dialect) { return [new RegExp('`(?=' + dialect.ahead + ')'), into(dialect.id)]; }))
            .concat([[/`/, into(PLAIN_SQL)], [/[{}]/, 'delimiter.bracket'], { include: 'common' }]);
        // The statement ends at a backtick no backslash escapes (`\\` is an escaped backslash : the backtick after it ends it).
        tokenizer.amStatement = [[/(?<!\\)(?:\\\\)*`/, { token: 'string.am-statement', next: '@pop', nextEmbedded: '@pop' }]];
        tokenizer.amStatementStart = [[/`/, { token: 'string.am-statement', next: '@pop' }], [/[ \t]+/, '']]
            .concat(DIALECTS.map(function(dialect) { return [new RegExp('(?=' + dialect.ahead + ')\\S'), startsAs(dialect.id)]; }))
            .concat([[/\S/, startsAs(PLAIN_SQL)]]);
        language.tokenizer = tokenizer;
        return language;
    }

    /** The states of the editor which shows a model : what the page said last (`setStates`). */
    let shown = { editor: null, states: null };
    /** model → its refresh, for the models which are watched. */
    const refreshers = new Map();

    function statesFor(model) {
        return shown.editor && shown.editor.getModel && shown.editor.getModel() === model ? shown.states : null;
    }

    /** What became of each change of the script here, as the page says it, for the code the editor shows. */
    function setStates(editor, states) {
        const before = shown.editor;
        shown = { editor, states: states && typeof states === 'object' ? states : null };
        if (editor && editor !== before && typeof editor.onDidChangeModel === 'function') {
            // Another model in the same editor (a page which opens other code) : the marks go with the code.
            editor.onDidChangeModel(function() {
                if (shown.editor !== editor) return;
                refreshers.forEach(function(refresh) { refresh(); });
            });
        }
        refreshers.forEach(function(refresh) { refresh(); });
    }

    function register(monaco, options) {
        const tables = (options && options.tables) || function() { return null; };
        const disposables = [];

        // The colours. The grammar of TypeScript is Monaco's own with the region added ; it replaces Monaco's before
        // any code is shown (the factory), and once more when it is ready, for code shown meanwhile.
        const typescript = monaco.languages.getLanguages().find(function(language) { return language.id === 'typescript'; });
        if (typescript && typeof typescript.loader === 'function') {
            const grammar = Promise.resolve(typescript.loader()).then(function(loaded) { return withRecordedChanges(loaded.language); });
            disposables.push(monaco.languages.setMonarchTokensProvider('typescript', grammar));
            grammar.then(function(language) {
                disposables.push(monaco.languages.setMonarchTokensProvider('typescript', language));
            }, function(e) {
                console.error('[recorded-changes] The grammar of TypeScript could not be read : statements stay plain text.', e);
            });
        }

        // The marks, model by model.
        const watch = function(model) {
            let ids = [];
            let timer = null;
            const refresh = function() {
                clearTimeout(timer);
                timer = null;
                if (model.isDisposed()) return;
                const text = model.getLanguageId() === 'typescript' ? model.getValue() : '';
                const found = text.indexOf(START) >= 0 ? scan(text) : null;
                const decorations = [];
                if (found) {
                    marksOf(found, statesFor(model)).forEach(function(mark) {
                        if (mark.faint) {
                            const start = model.getPositionAt(mark.from);
                            const end = model.getPositionAt(mark.to);
                            decorations.push({ range: { startLineNumber: start.lineNumber, startColumn: start.column, endLineNumber: end.lineNumber, endColumn: end.column }, options: { inlineClassName: 'amRcFaint' } });
                        } else if (mark.change) {
                            const start = model.getPositionAt(mark.from);
                            const end = model.getPositionAt(mark.to);
                            decorations.push({ range: { startLineNumber: start.lineNumber, startColumn: 1, endLineNumber: end.lineNumber, endColumn: 1 }, options: { isWholeLine: true, linesDecorationsClassName: 'amRcBar amRcBar--' + mark.tone } });
                        } else if (mark.endOfLine) {
                            const line = model.getPositionAt(mark.at).lineNumber;
                            const column = model.getLineMaxColumn(line);
                            const options = { after: { content: '   ' + (mark.summary || mark.note), inlineClassName: 'amRcNote amRcNote--' + mark.tone }, showIfCollapsed: true };
                            decorations.push({ range: { startLineNumber: line, startColumn: column, endLineNumber: line, endColumn: column }, options });
                            // The whole of it, on hover of the line (once : a mark which ends where the note is would say it twice).
                            if (mark.hover) decorations.push({ range: { startLineNumber: line, startColumn: 1, endLineNumber: line, endColumn: column }, options: { hoverMessage: { value: mark.hover } } });
                        }
                    });
                }
                ids = model.deltaDecorations(ids, decorations);
            };
            const later = function() {
                if (!timer) timer = setTimeout(refresh, 150);
            };
            refreshers.set(model, refresh);
            model.onDidChangeContent(later);
            model.onDidChangeLanguage(later);
            model.onWillDispose(function() {
                clearTimeout(timer);
                refreshers.delete(model);
            });
            refresh();
        };
        monaco.editor.getModels().forEach(watch);
        disposables.push(monaco.editor.onDidCreateModel(watch));

        // What is offered as it is typed.
        const kinds = monaco.languages.CompletionItemKind;
        const kindOf = { column: kinds.Field, table: kinds.Struct, keyword: kinds.Keyword, snippet: kinds.Snippet };
        disposables.push(monaco.languages.registerCompletionItemProvider('typescript', {
            triggerCharacters: ['`', '"', '[', '.', ' '],
            provideCompletionItems: function(model, position, context) {
                const text = model.getValue();
                if (text.indexOf(START) < 0) return null;
                const kind = monaco.languages.CompletionTriggerKind;
                const typed = context && kind && context.triggerKind === kind.TriggerCharacter ? context.triggerCharacter : null;
                let found = null;
                try {
                    const chance = new Uint8Array(3);
                    if (typeof crypto !== 'undefined' && crypto.getRandomValues) crypto.getRandomValues(chance);
                    found = completionsAt(text, model.getOffsetAt(position), tables(), new Date(), chance, typed);
                } catch (e) {
                    console.error('[recorded-changes] completions', e);
                }
                if (!found || !found.items.length) return null;
                const start = model.getPositionAt(found.from);
                const end = model.getPositionAt(found.to);
                const range = new monaco.Range(start.lineNumber, start.column, end.lineNumber, end.column);
                return {
                    suggestions: found.items.map(function(item) {
                        const suggestion = {
                            label: item.label,
                            kind: kindOf[item.kind] === undefined ? kinds.Text : kindOf[item.kind],
                            detail: item.detail,
                            documentation: item.doc ? { value: item.doc } : undefined,
                            insertText: item.insert,
                            filterText: item.filter || item.label,
                            sortText: '!' + item.sort + item.label,
                            range,
                        };
                        if (item.kind === 'snippet') suggestion.insertTextRules = monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet;
                        if (item.commaAt >= 0) {
                            const comma = model.getPositionAt(item.commaAt);
                            suggestion.additionalTextEdits = [{ range: new monaco.Range(comma.lineNumber, comma.column, comma.lineNumber, comma.column), text: ',' }];
                        }
                        return suggestion;
                    }),
                };
            },
        }));
        return disposables;
    }

    return { START, END, DIALECTS, dialectOf, scan, completionsAt, tablesNamed, newChangeId, marksOf, withRecordedChanges, setStates, register };
}));
