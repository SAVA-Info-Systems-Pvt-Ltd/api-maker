/**
 * The statements of the recorded changes, coloured as their language in the dialog of the recorded changes.
 *
 * The editor of a migration script colours them with the grammars of Monaco (src/assets/public/monaco-editor/
 * recorded-changes.js) ; the dialog has no Monaco, so this reads them far enough to colour them the same way : the
 * words of SQL, the texts, the quoted names, the numbers, the comments.
 */

/** What a statement is written in : MySQL and MariaDB, PostgreSQL, the shell of MongoDB. */
export type TStatementDialect = 'mysql' | 'sql' | 'pgsql' | 'javascript';

/**
 * One piece of a statement : `k` a word of SQL, `f` a function SQL knows, `s` a text, `i` a quoted name, `n` a
 * number, `c` a comment, `` (empty) anything else.
 */
export interface IStatementToken {
    text: string;
    kind: '' | 'k' | 'f' | 's' | 'i' | 'n' | 'c';
}

/**
 * The language of a statement, told from how its first line which says something quotes names, as the editor tells
 * it : `db.…` is the shell of MongoDB, a backtick MySQL, a double quote PostgreSQL. A statement which quotes no name
 * is plain SQL.
 */
export function statementDialect(text: string): TStatementDialect {
    const first = String(text || '').split('\n').find(line => line.trim() !== '') || '';
    if (/^\s*db\./.test(first)) return 'javascript';
    if (first.includes('`')) return 'mysql';
    if (first.includes('"')) return 'pgsql';
    return 'sql';
}

const WORDS = new Set((
    'ADD ALL ALTER AND ANY AS ASC AUTO_INCREMENT AUTOINCREMENT BEGIN BETWEEN BIGINT BIGSERIAL BINARY BIT BLOB BOOLEAN BOTH '
    + 'BY BYTEA CASCADE CASE CHAR CHARACTER CHARSET CHECK CLOB COLLATE COLUMN COMMENT COMMIT CONSTRAINT CREATE CROSS '
    + 'DATABASE DATE DATETIME DATETIME2 DECIMAL DEFAULT DELETE DESC DISTINCT DOUBLE DROP ELSE END ENGINE ENUM EXISTS '
    + 'FALSE FLOAT FOREIGN FROM FULL FUNCTION GENERATED GO GRANT GROUP HAVING IDENTITY IF IN INDEX INNER INSERT INT '
    + 'INTEGER INTO IS JOIN JSON JSONB KEY LEFT LIKE LIMIT LONGTEXT MEDIUMTEXT MODIFY NCHAR NOT NULL NUMBER NUMERIC '
    + 'NVARCHAR NVARCHAR2 OFFSET ON OR ORDER OUTER PRIMARY PROCEDURE REAL REFERENCES RENAME REPLACE RESTRICT RETURNING '
    + 'REVOKE RIGHT ROLLBACK SCHEMA SELECT SEQUENCE SERIAL SET SMALLINT TABLE TEMPORARY TEXT THEN TIME TIMESTAMP '
    + 'TIMESTAMPTZ TINYINT TO TOP TRIGGER TRUE TRUNCATE UNION UNIQUE UNSIGNED UPDATE USE USING UUID VALUES VARBINARY '
    + 'VARCHAR VARCHAR2 VIEW WHEN WHERE WITH ZEROFILL'
).split(' '));

const FUNCTIONS = new Set((
    'AVG CAST COALESCE CONCAT COUNT CURRENT_DATE CURRENT_TIME CURRENT_TIMESTAMP GETDATE GEN_RANDOM_UUID LOWER MAX MIN '
    + 'NEWID NOW NULLIF ROUND SUBSTRING SUM SYSDATE SYSDATETIME TRIM UPPER UTC_TIMESTAMP UUID'
).split(' '));

const SCRIPT_WORDS = new Set('true false null undefined new'.split(' '));

/** The pieces of a statement, in their order : joined, they are the statement. */
export function statementTokens(text: string, dialect: TStatementDialect): IStatementToken[] {
    const source = String(text || '');
    const tokens: IStatementToken[] = [];
    const push = (piece: string, kind: IStatementToken['kind']) => {
        if (!piece) return;
        const last = tokens[tokens.length - 1];
        if (last && last.kind === kind) last.text += piece;
        else tokens.push({ text: piece, kind });
    };
    const script = dialect === 'javascript';
    const pieces: [RegExp, IStatementToken['kind'] | 'word'][] = [
        [script ? /\/\/[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/y : dialect === 'mysql' ? /--[^\n]*|#[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/y : /--[^\n]*|\/\*[\s\S]*?(?:\*\/|$)/y, 'c'],
        // A text : MySQL and the shell escape with a backslash, the others double the quote.
        [script ? /'(?:[^'\\\n]|\\.)*'?|"(?:[^"\\\n]|\\.)*"?/y : dialect === 'mysql' ? /'(?:[^'\\]|\\[\s\S]|'')*'?|"(?:[^"\\]|\\[\s\S]|"")*"?/y : /[NE]?'(?:[^']|'')*'?/y, 's'],
        // A quoted name.
        [script ? /(?!)/y : dialect === 'mysql' ? /`(?:[^`]|``)*`?/y : dialect === 'sql' ? /\[[^\]\n]*\]?|"(?:[^"]|"")*"?/y : /"(?:[^"]|"")*"?/y, 'i'],
        [/\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b/y, 'n'],
        [/[A-Za-z_$][A-Za-z0-9_$]*/y, 'word'],
    ];
    let at = 0;
    while (at < source.length) {
        let matched = false;
        for (const [pattern, kind] of pieces) {
            pattern.lastIndex = at;
            const found = pattern.exec(source);
            if (!found || !found[0]) continue;
            const piece = found[0];
            if (kind === 'word') {
                const upper = piece.toUpperCase();
                if (script) push(piece, SCRIPT_WORDS.has(piece) ? 'k' : '');
                else if (FUNCTIONS.has(upper) && /^\s*\(/.test(source.slice(at + piece.length, at + piece.length + 8))) push(piece, 'f');
                else push(piece, WORDS.has(upper) || FUNCTIONS.has(upper) ? 'k' : '');
            } else push(piece, kind);
            at += piece.length;
            matched = true;
            break;
        }
        if (!matched) {
            push(source[at], '');
            at++;
        }
    }
    return tokens;
}
