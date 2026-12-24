use Kind::{MariaDb, MySql, PostgreSql};

use super::*;

const ALL: [Kind; 3] = [MySql, MariaDb, PostgreSql];

/// What a text does, in short : `+orders` a row comes, `~orders(name)` columns of it are changed (`~orders` : any), `-orders`
/// one goes, `0orders` all of them go, `=orders` it is made anew, `<orders` it is read, `orders()` it is called, `+orders*` a
/// table whose name starts so, `?` and `<?` nobody knows what, `!` tables are made or removed.
fn said(does: &Does) -> String {
    let name = |Name(parts): &Name| parts.join(".");
    let mut said: Vec<String> = does
        .writes
        .iter()
        .map(|Write { table, event }| match event {
            Event::Insert => format!("+{}", name(table)),
            Event::Update(Columns::All) => format!("~{}", name(table)),
            Event::Update(Columns::Some(columns)) => {
                format!("~{}({})", name(table), columns.iter().cloned().collect::<Vec<_>>().join(","))
            }
            Event::Delete => format!("-{}", name(table)),
            Event::Truncate { cascade: false } => format!("0{}", name(table)),
            Event::Truncate { cascade: true } => format!("00{}", name(table)),
            Event::Refresh => format!("={}", name(table)),
        })
        .collect();
    said.extend(does.writes_starting.iter().map(|start| format!("+{}*", name(start))));
    said.extend(does.writes_unknown.then(|| "?".to_owned()));
    said.extend(does.reads.iter().map(|table| format!("<{}", name(table))));
    said.extend(does.reads_unknown.then(|| "<?".to_owned()));
    // (Without the functions every database has.)
    let of_somebody = |routine: &&Name| ["note_change", "tidy", "count_again"].contains(&routine.last());
    said.extend(does.calls.iter().filter(of_somebody).map(|routine| format!("{}()", name(routine))));
    said.extend(does.changes_tables.then(|| "!".to_owned()));
    said.join(" ")
}

fn check(kinds: &[Kind], text: &str, wanted: &str) {
    for kind in kinds {
        let mut found: Vec<String> = said(&read(*kind, text, None)).split(' ').map(str::to_owned).collect();
        let mut wanted: Vec<String> = wanted.split(' ').map(str::to_owned).collect();
        found.sort();
        wanted.sort();
        assert_eq!(found, wanted, "{kind:?} : {text}");
    }
}

#[test]
fn a_statement_says_which_rows_it_writes_and_reads() {
    check(&ALL, "SELECT * FROM orders", "<orders");
    check(&ALL, "select o.id from Orders o, customers c where o.a = c.b", "<orders <customers");
    check(
        &ALL,
        "SELECT * FROM a LEFT OUTER JOIN b ON a.x = b.x JOIN (c CROSS JOIN d) ON 1 = 1 WHERE a.y IN (SELECT y FROM e)",
        "<a <b <c <d <e",
    );
    check(&ALL, "INSERT INTO orders (id, name) VALUES (1, 'DELETE FROM notes')", "+orders");
    check(&ALL, "INSERT INTO orders SELECT id FROM drafts UNION ALL SELECT id FROM more", "+orders <drafts <more");
    check(
        &ALL,
        "UPDATE orders SET name = 'x', state = CASE WHEN a = 1 THEN 2 ELSE 3 END WHERE id = 1",
        "~orders(name,state)",
    );
    check(
        &ALL,
        "UPDATE orders SET name = (SELECT name FROM drafts WHERE id = 1), state = 2",
        "~orders(name,state) <drafts",
    );
    check(&ALL, "DELETE FROM orders WHERE id IN (SELECT id FROM gone)", "-orders <gone");
    check(&ALL, "TRUNCATE TABLE orders", "0orders");
    check(&ALL, "INSERT INTO a (x) VALUES (1); UPDATE b SET x = 1; DELETE FROM c;", "+a ~b(x) -c");
    check(&ALL, "-- DELETE FROM a\nDELETE FROM b /* DELETE FROM c */", "-b");
    check(&ALL, "", "");
    check(&ALL, "   ;; ", "");
}

#[test]
fn a_name_is_read_with_the_database_and_the_schema_it_says() {
    check(&ALL, "DELETE FROM crm.orders", "-crm.orders");
    check(&[MySql, MariaDb], "DELETE FROM `my shop`.`or``ders`", "-my shop.or`ders");
    check(&[MySql], "DELETE FROM 2024_orders", "-2024_orders");
    check(&[PostgreSql], r#"DELETE FROM "Crm"."My ""orders""" "#, r#"-crm.my "orders""#);
}

#[test]
fn a_statement_which_writes_more_than_one_table_says_each() {
    // MySQL.
    let my = &[MySql, MariaDb];
    check(
        my,
        "UPDATE orders o JOIN customers c ON c.id = o.c SET o.name = 'x', c.seen = 1 WHERE o.id = 1",
        "~orders(name) ~customers(seen) <customers",
    );
    check(my, "UPDATE a, b SET a.x = b.x", "~a(x)");
    check(my, "UPDATE a JOIN b ON a.i = b.i SET x = 1", "~a(x) ~b(x) <b");
    check(my, "DELETE o FROM orders o JOIN customers c ON c.id = o.c WHERE c.id = 1", "-orders <orders <customers");
    check(
        my,
        "DELETE o, c FROM orders AS o JOIN customers AS c ON c.id = o.c",
        "-orders -customers <orders <customers",
    );
    check(my, "DELETE o.*, c.* FROM orders o, customers c", "-orders -customers <orders <customers");
    check(my, "DELETE FROM o, c USING orders AS o JOIN customers AS c", "-orders -customers <orders <customers");
    check(my, "INSERT IGNORE INTO a VALUES (1) ON DUPLICATE KEY UPDATE x = x + 1, y = VALUES(y)", "+a ~a(x,y)");
    check(my, "INSERT INTO a SET x = 1, y = 2", "+a");
    check(my, "REPLACE INTO a (x) VALUES (REPLACE('a', 'b', 'c'))", "+a -a");
    check(my, "LOAD DATA LOCAL INFILE '/tmp/x' IGNORE INTO TABLE a FIELDS TERMINATED BY ','", "+a");
    check(my, "UPDATE LOW_PRIORITY IGNORE a SET x = 1 LIMIT 3", "~a(x)");
    // PostgreSQL.
    let pg = &[PostgreSql];
    check(
        pg,
        "UPDATE ONLY orders AS o SET name = 'x' FROM customers c JOIN d ON true WHERE c.id = o.c",
        "~orders(name) <customers <d",
    );
    check(pg, "UPDATE a SET (x, y) = (1, 2), z = 3 RETURNING *", "~a(x,y,z)");
    check(pg, "UPDATE a SET tags[1] = 'x', b = ARRAY[1, 2], c = 3", "~a(b,c,tags)");
    check(pg, "DELETE FROM orders o USING customers WHERE customers.id = o.c", "-orders <customers");
    check(pg, "INSERT INTO a (x) VALUES (1) ON CONFLICT (x) DO UPDATE SET y = excluded.y WHERE a.z", "+a ~a(y)");
    check(pg, "INSERT INTO a DEFAULT VALUES ON CONFLICT DO NOTHING", "+a");
    check(pg, "TRUNCATE a, ONLY b, c.d RESTART IDENTITY CASCADE", "00a 00b 00c.d");
    check(pg, "COPY a (x, y) FROM STDIN", "+a");
    check(pg, "COPY a TO STDOUT; COPY (SELECT * FROM b) TO STDOUT", "<a <b");
    check(pg, "REFRESH MATERIALIZED VIEW CONCURRENTLY crm.sales", "=crm.sales");
    check(pg, "SELECT * INTO made FROM a", "+made <a");
    check(pg, "TABLE a", "<a");
    check(
        pg,
        "MERGE INTO a t USING (SELECT 1 AS id FROM b) AS s ON s.id = t.id WHEN MATCHED AND t.x = 2 THEN DELETE WHEN MATCHED THEN UPDATE SET x = 1 WHEN NOT MATCHED THEN INSERT (id) VALUES (s.id)",
        "+a ~a -a <b",
    );
}

#[test]
fn a_table_can_be_called_as_a_word_of_a_statement() {
    check(&ALL, "INSERT INTO log (id) VALUES (1)", "+log");
    check(&ALL, "DELETE FROM value WHERE id = 1", "-value");
    check(&ALL, "SELECT * FROM start JOIN output ON 1 = 1", "<start <output");
    check(&ALL, "UPDATE log.partition SET window = 1 WHERE id = 2", "~log.partition(window)");
    check(&[MySql], "SELECT * FROM a FORCE INDEX (i) WHERE x = 1", "<a");
    check(&[MySql], "SELECT * FROM a PARTITION (p1) LIMIT 3", "<a");
    check(&[PostgreSql], "SELECT * FROM a TABLESAMPLE system (1) OFFSET 3", "<a");
}

/// ([`super::super::words_tests`] asks the servers for each word.)
#[test]
fn a_word_a_server_takes_for_a_name_is_one() {
    let (my, pg) = (&[MySql, MariaDb], &[PostgreSql]);
    check(pg, "SELECT * FROM values", "<values");
    check(pg, "SELECT * FROM a, values JOIN execute ON true", "<a <values <execute");
    check(pg, "INSERT INTO values (id) VALUES (1)", "+values");
    check(pg, "INSERT INTO values VALUES (1)", "+values");
    check(pg, "INSERT INTO ignore VALUES (1)", "+ignore");
    check(pg, "INSERT INTO top VALUES (1)", "+top");
    check(pg, "UPDATE values SET n = 1", "~values(n)");
    check(pg, "UPDATE set SET n = 1", "~set(n)");
    check(pg, "UPDATE statistics SET n = 1", "~statistics(n)");
    check(pg, "DELETE FROM values WHERE id = 1", "-values");
    check(pg, "TRUNCATE a, values", "0a 0values");
    check(pg, "TABLE values", "<values");
    check(pg, "COPY values FROM '/tmp/x'", "+values");
    check(pg, "REFRESH MATERIALIZED VIEW values", "=values");
    check(pg, "WITH values AS (SELECT * FROM a) SELECT * FROM values", "<a <values");
    check(pg, "SELECT * INTO TABLE made FROM a", "+made <a");
    check(pg, "SELECT * INTO TEMP TABLE made FROM a", "<a");
    check(pg, "SELECT * FROM orders output, customers c", "<orders <customers");
    check(pg, "SELECT * FROM orders set, customers c", "<orders <customers");
    check(my, "SELECT * FROM end", "<end");
    check(my, "SELECT * FROM only, a", "<only <a");
    check(my, "INSERT INTO begin (id) VALUES (1)", "+begin");
    check(my, "INSERT INTO top VALUES (1)", "+top");
    check(my, "UPDATE statistics SET n = 1", "~statistics(n)");
    check(my, "UPDATE statistics s JOIN a ON a.id = s.id SET s.n = 1", "~statistics(n) <a");
    check(my, "DELETE FROM full WHERE id = 1", "-full");
    check(my, "DELETE FROM only WHERE id = 1", "-only");
    check(my, "SELECT * FROM orders output, customers c", "<orders <customers");
}

#[test]
fn a_column_can_be_called_as_a_statement_begins() {
    // (`insert`, `update` and `delete` say what somebody may do, in a table of PostgreSQL.)
    let pg = &[PostgreSql];
    check(pg, "SELECT update, delete, insert FROM rights", "<rights");
    check(pg, "SELECT delete FROM rights WHERE insert AND NOT delete ORDER BY update", "<rights");
    check(pg, "SELECT id FROM rights WHERE update = true OR (delete AND update) OR (insert AND update)", "<rights");
    check(pg, "UPDATE rights SET update = true, delete = false WHERE id = 1", "~rights(delete,update)");
    check(pg, "SELECT CASE WHEN update THEN 1 ELSE 2 END FROM rights", "<rights");
}

/// A target is one of the tables of the list : by what it is called there, or by its name.
#[test]
fn the_table_a_statement_with_a_list_writes_is_looked_for_in_that_list() {
    let my = &[MySql, MariaDb];
    check(my, "UPDATE (SELECT id FROM a) x JOIN t ON t.id = x.id SET t.n = 1", "~t(n) <a <t");
    check(my, "UPDATE LOW_PRIORITY (SELECT id FROM a) x, t SET t.n = 1", "~t(n) <a");
    check(my, "UPDATE (orders o JOIN customers c ON c.id = o.c) SET c.n = 1", "~customers(n) <customers");
    check(my, "UPDATE orders log JOIN customers c ON c.id = log.c SET log.state = 1", "~orders(state) <customers");
    check(my, "DELETE log FROM orders log JOIN customers c ON c.id = log.c", "-orders <orders <customers");
    check(my, "DELETE FROM log USING orders log JOIN customers c", "-orders <orders <customers");
    // One nobody finds there can be any of them.
    check(
        my,
        "UPDATE orders PARTITION (p0) AS x JOIN customers c ON 1 = 1 SET x.n = 1",
        "~orders ~customers <customers",
    );
    check(
        my,
        "DELETE x FROM orders PARTITION (p0) AS x JOIN customers c ON 1 = 1",
        "-orders -customers <orders <customers",
    );
}

#[test]
fn a_table_is_found_in_every_shape_of_a_list() {
    let my = &[MySql, MariaDb];
    check(my, "SELECT * FROM { OJ a LEFT OUTER JOIN b ON a.id = b.id }", "<a <b");
    check(my, "CHECKSUM TABLE a, crm.b EXTENDED", "<a <crm.b");
    check(my, "SELECT * FROM (a, (b JOIN c ON b.id = c.id)) JOIN d ON 1 = 1", "<a <b <c <d");
    check(&[PostgreSql], "SELECT * FROM ONLY a, LATERAL (SELECT * FROM b WHERE b.id = a.id) x, ONLY (c)", "<a <b <c");
}

/// A rule of PostgreSQL does something else, or something more, than what was asked for.
#[test]
fn what_a_rule_does_is_read() {
    for (text, wanted) in [
        ("CREATE RULE r AS ON INSERT TO s.v DO INSTEAD INSERT INTO s.b (id) VALUES (new.id);", "+s.b"),
        ("CREATE RULE r AS ON UPDATE TO s.v DO INSTEAD UPDATE s.b SET n = new.n WHERE b.id = old.id;", "~s.b(n)"),
        ("CREATE RULE r AS ON DELETE TO s.v DO INSTEAD DELETE FROM s.b WHERE b.id = old.id;", "-s.b"),
        (
            "CREATE RULE r AS ON DELETE TO s.v DO ALSO ( DELETE FROM s.b; INSERT INTO s.c DEFAULT VALUES; );",
            "-s.b +s.c",
        ),
    ] {
        assert_eq!(said(&read_made(PostgreSql, text, None)), wanted, "{text}");
    }
}

/// Somebody can make a function with the name of one every database has : whoever knows what is there looks for it.
#[test]
fn a_function_with_the_name_of_one_of_the_database_is_looked_for() {
    for kind in ALL {
        let does = read(kind, "SELECT log('sent', 1), COUNT(*), tidy(2) FROM a WHERE id IN (1, 2) AND (n = 1)", None);
        assert_eq!(does.calls, BTreeSet::from([Name::of("tidy")]), "{kind:?}");
        assert_eq!(does.maybe_calls, BTreeSet::from([Name::of("log"), Name::of("count")]), "{kind:?}");
    }
}

#[test]
fn what_a_with_names_is_no_table() {
    check(&[PostgreSql], "WITH gone AS (DELETE FROM a RETURNING *) INSERT INTO b SELECT * FROM gone", "-a +b <gone");
    check(
        &[PostgreSql],
        "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t) SELECT * FROM t JOIN a ON true",
        "<t <a",
    );
}

#[test]
fn a_text_which_is_run_is_read_as_far_as_it_says_what_it_is() {
    let pg = &[PostgreSql];
    check(pg, "DO $$ BEGIN UPDATE notes SET name = 'x'; END $$", "~notes(name)");
    check(pg, "DO LANGUAGE plpgsql $body$ BEGIN DELETE FROM notes; END $body$", "-notes");
    check(pg, "BEGIN EXECUTE 'DELETE FROM ' || 'notes' || ' WHERE id = 1'; END", "-notes");
    check(
        pg,
        "BEGIN EXECUTE format('INSERT INTO %I.%I (x) VALUES (%L)', 'crm', 'notes', now()) USING 1; END",
        "+crm.notes",
    );
    check(pg, "DECLARE q text := 'DELETE FROM notes'; BEGIN q := q || ' WHERE id = 1'; EXECUTE q; END", "-notes");
    check(pg, "BEGIN EXECUTE 'DELETE FROM ' || quote_ident(which); END", "?");
    check(pg, "BEGIN EXECUTE 'DELETE FROM crm.' || quote_ident(which); END", "+crm.*");
    check(pg, "BEGIN EXECUTE 'DELETE FROM crm.log_' || to_char(now(), 'YYYY'); END", "+crm.log_*");
    check(pg, "BEGIN EXECUTE which; END", "? <?");
    check(pg, "BEGIN EXECUTE format('SELECT %I.%I()', a, b); END", "? <?");
    check(pg, r"BEGIN EXECUTE E'DELETE FROM notes WHERE a = \'x\''; END", "-notes");
    let my = &[MySql, MariaDb];
    check(my, "SET @q = CONCAT('DELETE FROM ', 'notes'); PREPARE s FROM @q; EXECUTE s;", "-notes");
    check(my, "PREPARE s FROM 'DELETE FROM notes'", "-notes");
    check(my, "CALL note_change('x')", "note_change()");
}

#[test]
fn the_body_of_a_trigger_is_read_as_the_statements_it_holds() {
    let body = "BEGIN
        IF TG_OP = 'INSERT' THEN
            INSERT INTO changes (name) VALUES ('new ' || NEW.id);
        ELSIF TG_OP = 'UPDATE' THEN
            PERFORM note_change('changed ' || NEW.id);
        ELSE
            EXECUTE format('INSERT INTO %I (name) VALUES ($1)', 'changes') USING 'gone ' || OLD.id;
        END IF;
        SELECT count(*) INTO how_many FROM changes;
        RETURN NULL;
    END";
    check(&[PostgreSql], body, "+changes +how_many <changes note_change()");
    let on = On { schema: "crm", table: "orders" };
    let of_trigger = "BEGIN EXECUTE 'INSERT INTO log_' || TG_TABLE_NAME || ' SELECT $1.*' USING NEW; RETURN NEW; END";
    assert_eq!(said(&read(PostgreSql, of_trigger, Some(on))), "+log_orders <new");
    assert_eq!(said(&read(PostgreSql, of_trigger, None)), "+log_* <new");
    let both = "BEGIN EXECUTE format('DELETE FROM %I.%I', TG_TABLE_SCHEMA, TG_TABLE_NAME || '_log'); END";
    assert_eq!(said(&read(PostgreSql, both, Some(on))), "-crm.orders_log");

    // The head of a trigger says when it runs.
    let head = "CREATE TRIGGER t AFTER INSERT ON orders FOR EACH ROW INSERT INTO changes (name) VALUES (NEW.id)";
    check(&[MySql, MariaDb], head, "+changes !");
    let of_columns = "CREATE TRIGGER t BEFORE INSERT OR UPDATE OF name, state OR DELETE ON orders FOR EACH ROW EXECUTE FUNCTION tidy()";
    check(&[PostgreSql], of_columns, "tidy() !");
    let my = "BEGIN IF OLD.id > 0 THEN INSERT INTO changes (name) VALUES (CONCAT('gone ', OLD.id)); INSERT INTO `two`.archive (name) VALUES (OLD.name); END IF; END";
    check(&[MySql, MariaDb], my, "+changes +two.archive");
    // A rule of PostgreSQL.
    let rule = "CREATE RULE too AS\n    ON INSERT TO public.notes DO  INSERT INTO ruled (id, name)\n  VALUES (new.id, new.name);";
    check(&[PostgreSql], rule, "+ruled !");
}

#[test]
fn what_looks_like_a_write_and_is_none_is_not_taken_for_one() {
    check(&[PostgreSql], "SELECT * FROM a FOR UPDATE OF a", "<a");
    check(&[MySql], "SELECT * FROM a LOCK IN SHARE MODE", "<a");
    check(&[PostgreSql], "SELECT 'x' FROM a WHERE b = $$DELETE FROM c$$", "<a");
    check(&[MySql], r"SELECT 'it\'s' FROM a; -- DELETE FROM b", "<a");
    check(&[MySql], "SELECT 5--1 FROM a", "<a");
    check(&[MySql], "SELECT 1 # DELETE FROM b\nFROM a", "<a");
    check(&[MySql], "DELETE /*! LOW_PRIORITY */ FROM a /*!50000 WHERE id = 1 */", "-a");
    check(&[PostgreSql], "SELECT 1 /* a /* DELETE FROM b */ DELETE FROM c */ FROM a", "<a");
    check(&[PostgreSql], "GRANT SELECT, INSERT, UPDATE, DELETE ON a TO b", "");
    check(&[PostgreSql], "SELECT extract(year FROM created) FROM a", "<created <a");
    check(&[MySql], "SELECT INSERT(name, 1, 2, 'x'), REPLACE(name, 'a', 'b'), TRUNCATE(x, 1) FROM a", "<a");
    check(&[PostgreSql], "SELECT count(DISTINCT x) FROM a", "<a");
    check(&[PostgreSql], "SELECT * FROM generate_series(1, 3) g JOIN a ON true", "<a");
}

#[test]
fn a_text_which_goes_to_another_database_is_read_from_there() {
    for kind in [MySql, MariaDb] {
        check(&[kind], "USE two; UPDATE a SET x = 1; DELETE FROM b.c; CALL tidy()", "~two.a(x) -b.c two.tidy()");
    }
    check(&[MySql], "SELECT * FROM a USE INDEX (i); DELETE FROM a", "<a -a");
}

#[test]
fn a_statement_which_makes_or_removes_tables_is_told_apart() {
    for text in [
        "CREATE TABLE a (id INT)",
        "ALTER TABLE a ADD b INT",
        "DROP TABLE a",
        "CREATE VIEW v AS SELECT * FROM a",
        "CREATE TRIGGER t AFTER INSERT ON a FOR EACH ROW BEGIN END",
        "DROP TRIGGER t",
        "SELECT 1; DROP VIEW v",
    ] {
        for kind in ALL {
            assert!(read(kind, text, None).defines(), "{kind:?} : {text}");
        }
    }
    assert!(read(PostgreSql, "ALTER TABLE a TRUNCATE PARTITION p", None).defines());
    for (kind, text) in [
        (PostgreSql, "CREATE TEMP TABLE a (id INT)"),
        (MySql, "CREATE TEMPORARY TABLE a (id INT)"),
        (MySql, "CREATE INDEX i ON a (x)"),
        (PostgreSql, "CREATE UNIQUE INDEX i ON a (x)"),
        (PostgreSql, "ALTER ROLE a"),
        (PostgreSql, "SELECT 1 FROM a WHERE b = 'DROP TABLE a'"),
    ] {
        assert!(!read(kind, text, None).defines(), "{kind:?} : {text}");
    }
}

#[test]
fn a_text_nobody_can_read_says_so() {
    for text in
        ["SELECT 1", "(SELECT 1)", "  with a as (select 1) select * from a", "BEGIN; SELECT 1; COMMIT", "vacuum a"]
    {
        assert!(!read_any(PostgreSql, text).is_unknown, "{text}");
    }
    for text in ["FROBNICATE a", "SELECT 1; frobnicate a", "'x'", "* from a"] {
        assert!(read_any(PostgreSql, text).is_unknown, "{text}");
    }
    assert!(!read_any(MySql, "SELECT 'a;b'; -- x\n;").is_unknown);
    // A text without an end is read to its last character.
    for text in [
        "DELETE FROM a WHERE x = 'it",
        "DELETE FROM a /* never",
        r#"DELETE FROM "a"#,
        "DELETE FROM a WHERE x = $$never",
    ] {
        assert!(said(&read(PostgreSql, text, None)).starts_with("-a"), "{text}");
    }
}

/// Which tables a statement makes, changes (`!`), makes when they are missing (`?`) or removes (`x`), in short.
fn defined(kind: Kind, text: &str) -> String {
    let does = read(kind, text, None);
    let mut said: Vec<String> = does
        .changed
        .iter()
        .map(|(Name(parts), becomes)| {
            let sign = match becomes {
                Defined::MadeIfMissing => '?',
                Defined::Removed => 'x',
                Defined::Changed => '!',
            };
            format!("{sign}{}", parts.join("."))
        })
        .collect();
    said.extend(does.changes_tables.then(|| "anything".to_owned()));
    said.extend(does.changes_indexes.then(|| "indexes".to_owned()));
    said.join(" ")
}

#[test]
fn a_statement_says_which_tables_it_makes_changes_or_removes() {
    let my = &[MySql, MariaDb][..];
    for (kinds, text, wanted) in [
        (&ALL[..], "CREATE TABLE a (id INT REFERENCES b (id))", "!a"),
        (&ALL, "CREATE TABLE IF NOT EXISTS crm.a (id INT)", "?crm.a"),
        (&ALL, "CREATE OR REPLACE VIEW v AS SELECT * FROM a", "!v"),
        (&ALL, "ALTER TABLE a ADD b INT", "!a"),
        (&ALL, "ALTER TABLE a DROP COLUMN b", "!a"),
        (&ALL, "ALTER TABLE a RENAME COLUMN b TO c", "!a"),
        (&ALL, "ALTER TABLE a RENAME TO c", "!a !c"),
        (&ALL, "DROP TABLE a", "xa"),
        (&ALL, "DROP TABLE IF EXISTS a, crm.b CASCADE", "xa xcrm.b"),
        (&ALL, "DROP VIEW v", "xv"),
        (&ALL, "DROP TABLE a; CREATE TABLE a (id INT)", "!a"),
        (&ALL, "CREATE UNIQUE INDEX i ON a (b)", "indexes"),
        (&ALL, "DROP INDEX i", "indexes"),
        (&ALL, "CREATE TRIGGER t AFTER INSERT ON a FOR EACH ROW BEGIN END", "anything"),
        (&ALL, "DROP TRIGGER t", "anything"),
        (&ALL, "CREATE FUNCTION f() RETURNS INT", "anything"),
        (&ALL, "DROP SCHEMA crm CASCADE", "anything"),
        (&ALL, "CREATE DATABASE two", "anything"),
        (&ALL, "INSERT INTO a VALUES (1)", ""),
        (&[PostgreSql], "CREATE UNLOGGED TABLE a AS SELECT * FROM b", "!a"),
        (&[PostgreSql], "CREATE MATERIALIZED VIEW IF NOT EXISTS v AS SELECT 1", "?v"),
        (&[PostgreSql], "CREATE FOREIGN TABLE a (id INT) SERVER s", "!a"),
        (&[PostgreSql], "CREATE TABLE a PARTITION OF b FOR VALUES IN (1)", "!a"),
        (&[PostgreSql], "ALTER TABLE IF EXISTS ONLY a RENAME b TO c", "!a"),
        (&[PostgreSql], "ALTER TABLE crm.a RENAME TO b", "!crm.a !crm.b"),
        (&[PostgreSql], "ALTER TABLE a ATTACH PARTITION b FOR VALUES IN (1)", "!a"),
        (&[PostgreSql], "ALTER TABLE ALL IN TABLESPACE x SET TABLESPACE y", "anything"),
        (&[PostgreSql], "ALTER TABLE a DISABLE TRIGGER t", "!a"),
        (&[PostgreSql], "CREATE POLICY p ON a USING (true)", "anything"),
        (&[PostgreSql], "CREATE TEMP TABLE a (id INT); DROP TABLE a", "xa"),
        (my, "RENAME TABLE a TO b, c TO d", "!a !b !c !d"),
        (my, "ALTER TABLE a RENAME b", "!a !b"),
        (my, "ALTER TABLE a RENAME INDEX i TO j", "!a"),
        (my, "ALTER TABLE a EXCHANGE PARTITION p WITH TABLE b", "!a !b"),
        (my, "ALTER TABLE a DROP PARTITION p", "!a"),
        (my, "USE two; DROP TABLE a", "xtwo.a"),
    ] {
        for kind in kinds {
            assert_eq!(defined(*kind, text), wanted, "{kind:?} : {text}");
        }
    }
}

#[test]
fn a_statement_which_does_something_no_row_shows_is_told_apart() {
    let acts = |kind: Kind, text: &str| read(kind, text, None).acts;
    for text in [
        "SELECT count(*), now(), lower(name) FROM a WHERE b = 'GRANT x'",
        "WITH a AS (SELECT 1) SELECT * FROM a",
        "(SELECT 1) UNION (SELECT 2)",
        "SELECT comment, lock, audit FROM a",
        "SELECT CASE WHEN a THEN comment ELSE lock END FROM a",
        "SELECT * FROM a FOR UPDATE",
        "SHOW TABLES",
        "EXPLAIN SELECT * FROM a",
        "SET x = 1; SELECT x",
        "BEGIN; SELECT 1; COMMIT",
        "",
    ] {
        for kind in ALL {
            assert!(!acts(kind, text), "{kind:?} : {text}");
        }
    }
    for (kind, text) in [
        (PostgreSql, "SELECT nextval('numbers')"),
        (PostgreSql, "SELECT pg_advisory_lock(1)"),
        (PostgreSql, "SELECT pg_notify('a', 'b')"),
        (PostgreSql, "SELECT * FROM dblink('x', 'DELETE FROM a') AS t(id int)"),
        (PostgreSql, "SELECT cron.schedule('x', '* * * * *', 'SELECT 1')"),
        (PostgreSql, "NOTIFY a"),
        (PostgreSql, "VACUUM a"),
        (PostgreSql, "SELECT 1; GRANT SELECT ON a TO b"),
        (MySql, "SELECT GET_LOCK('a', 1)"),
        (MySql, "SELECT LAST_INSERT_ID()"),
        (MySql, "SELECT * FROM a INTO OUTFILE '/tmp/a'"),
        (MariaDb, "SELECT NEXTVAL(numbers)"),
        (MariaDb, "FLUSH PRIVILEGES"),
        (MariaDb, "SELECT NEXT VALUE FOR numbers"),
    ] {
        assert!(acts(kind, text), "{kind:?} : {text}");
    }
    // What a routine or a view is made of is no statement of somebody : it acts when what it runs does.
    assert!(!read_made(PostgreSql, "UPDATE a SET b = 1", None).acts);
    assert!(read_made(PostgreSql, "BEGIN RETURN nextval('numbers'); END", None).acts);
}

#[test]
fn one_statement_which_writes_is_told_from_a_batch() {
    let is = |kind: Kind, text: &str| read(kind, text, None).is_one_write;
    for kind in ALL {
        assert!(is(kind, "INSERT INTO a (id) VALUES (1)"), "{kind:?}");
        assert!(is(kind, "UPDATE a SET b = 1 WHERE id = 1;"), "{kind:?}");
        assert!(is(kind, "DELETE FROM a WHERE id IN (SELECT id FROM b)"), "{kind:?}");
        assert!(!is(kind, "DELETE FROM a; DELETE FROM b"), "{kind:?}");
        assert!(!is(kind, "SELECT 1"), "{kind:?}");
        assert!(!is(kind, "BEGIN DELETE FROM a; END"), "{kind:?}");
    }
}

#[test]
fn the_functions_of_the_database_are_in_order_and_are_no_routines() {
    assert!(OF_THE_DATABASE.is_sorted());
    for kind in ALL {
        let does = read(kind, "SELECT lower(name), COUNT(*), coalesce(a, 1) FROM a WHERE year(b) = 2026", None);
        assert_eq!(does.calls, BTreeSet::new(), "{kind:?}");
        // One of a schema is somebody's.
        assert_eq!(read(kind, "SELECT crm.lower(name) FROM a", None).calls, BTreeSet::from([Name::of("crm.lower")]));
    }
}

#[test]
fn a_statement_which_asks_what_tables_are_made_of_is_told_apart() {
    for (kind, text) in [
        (MySql, "SHOW TABLES"),
        (MySql, "DESCRIBE a"),
        (MariaDb, "SELECT * FROM information_schema.columns WHERE table_name = 'a'"),
        (PostgreSql, "SELECT relname FROM pg_class"),
        (PostgreSql, "SELECT pg_get_viewdef('a')"),
        (PostgreSql, "EXPLAIN SELECT * FROM a"),
        (MySql, "SELECT table_name FROM sys.schema_table_statistics"),
    ] {
        assert!(read(kind, text, None).asks_catalog, "{kind:?} : {text}");
    }
    for kind in ALL {
        assert!(
            !read(kind, "SELECT show, description FROM orders o JOIN crm.people p ON true", None).asks_catalog,
            "{kind:?}"
        );
    }
}

#[test]
fn a_text_says_which_databases_its_connection_goes_to() {
    let went = |kind: Kind, text: &str| read(kind, text, None).went.into_iter().collect::<Vec<_>>();
    assert_eq!(went(MySql, "USE two; SELECT 1; USE `Three`"), ["three", "two"]);
    assert!(went(PostgreSql, "SELECT 1").is_empty());
    assert!(went(MySql, "SELECT * FROM a USE INDEX (i)").is_empty());
}

#[test]
fn what_nobody_knows_can_do_anything() {
    let does = read_any(PostgreSql, "SELECT a FROM b; SOMETHING new");
    assert!(does.is_unknown && does.writes_unknown && does.reads_unknown && does.changes_tables && does.acts);
    assert_eq!(does.reads, BTreeSet::from([Name::of("b")]));
    for kind in ALL {
        let text = "SELECT a FROM b; UPDATE b SET a = 1";
        assert_eq!(read_any(kind, text), read(kind, text, None), "{kind:?}");
    }
}

#[test]
fn a_commit_of_what_was_begun_before_a_text_is_told_apart() {
    for (kind, text, is_earlier) in [
        (PostgreSql, "COMMIT", true),
        (PostgreSql, "commit;", true),
        (PostgreSql, "END", true),
        (PostgreSql, "UPDATE a SET b = 1; END TRANSACTION", true),
        (PostgreSql, "COMMIT PREPARED 'one'", true),
        (PostgreSql, "BEGIN; UPDATE a SET b = 1; COMMIT", false),
        (PostgreSql, "BEGIN; UPDATE a SET b = 1; END", false),
        (PostgreSql, "START TRANSACTION ISOLATION LEVEL SERIALIZABLE; COMMIT", false),
        (PostgreSql, "BEGIN; COMMIT; UPDATE a SET b = 1; COMMIT", true),
        (PostgreSql, "COMMIT; BEGIN; UPDATE a SET b = 1; COMMIT", true),
        (PostgreSql, "SELECT CASE WHEN a THEN 1 END FROM b", false),
        (PostgreSql, "SELECT 'COMMIT' FROM a -- COMMIT", false),
        (PostgreSql, "DO $$ BEGIN UPDATE a SET b = 1; COMMIT; END $$", false),
        (MySql, "COMMIT", true),
        (MariaDb, "SET autocommit = 0; UPDATE a SET b = 1; COMMIT", true),
        (MySql, "BEGIN; UPDATE a SET b = 1; COMMIT AND CHAIN", false),
        (MySql, "SELECT `commit` FROM a", false),
        (MySql, "END", false),
    ] {
        assert_eq!(read_any(kind, text).ends_earlier, is_earlier, "{kind:?} : {text}");
    }
}

#[test]
fn every_word_of_the_lists_is_found_in_them() {
    let of = |word: &str| Lists::of(word, word.len());
    let mut bits = 0;
    for (list, words) in Lists::all() {
        assert_eq!((list.0.count_ones(), bits & list.0), (1, 0), "each list has a bit of its own");
        bits |= list.0;
        for word in words {
            let (small, mixed) = (word.to_lowercase(), format!("{}{}", &word[..1], word[1..].to_lowercase()));
            for written in [word, small.as_str(), mixed.as_str()] {
                let expected =
                    Lists::all().filter(|(_, words)| words.contains(word)).fold(0, |all, (list, _)| all | list.0);
                assert_eq!(of(written).0, expected, "{written}");
                // What follows it in a text says nothing.
                for after in [" ", ",", "(1)", " a name which is longer than sixteen letters"] {
                    let text = format!("{written}{after}");
                    assert_eq!(Lists::of(&text, written.len()).0, expected, "{text}");
                }
            }
            for other in [format!("{word}S"), format!("_{word}"), format!("{word}_"), word[1..].to_owned()] {
                let is_one = Lists::all().any(|(_, words)| words.contains(&other.as_str()));
                assert_eq!(of(&other) != Lists::NONE, is_one, "{other}");
            }
        }
    }
    for none in
        ["", "1", "orders", "\u{e9}t\u{e9}", "a_word_of_more_than_sixteen_letters", "sixteen_letters_", "@set", "#from"]
    {
        assert_eq!(of(none), Lists::NONE, "{none}");
    }
}

/// A text is gone through many letters at a time : what stands between quotes is the same, however long it is and wherever its
/// signs are.
#[test]
fn a_text_between_quotes_ends_where_it_ends_however_long_it_is() {
    for length in 0..70 {
        for kind in ALL {
            let text = "x".repeat(length);
            let sent = format!("'{text}' y");
            let expected = [Token::Text(Cow::Borrowed(text.as_str())), Token::Word("y", Lists::NONE)];
            assert_eq!(tokens(kind, &sent), expected, "{sent}");
            // (An end which is missing is the one of the text.)
            assert_eq!(tokens(kind, &sent[..length + 1]), expected[..1], "{sent}");
            for at in 0..length {
                let (before, after) = text.split_at(at);
                let said = format!("{before}'{after}");
                let sent = format!("'{before}''{after}' y");
                assert_eq!(tokens(kind, &sent)[0], Token::Text(Cow::Owned(said.clone())), "{kind:?} : {sent}");
                assert_eq!(tokens(kind, &sent).len(), 2, "{kind:?} : {sent}");
                let sent = format!("'{before}\\'{after}' y");
                let pieces = tokens(kind, &sent);
                if kind.is_mysql() {
                    assert_eq!((&pieces[0], pieces.len()), (&Token::Text(Cow::Owned(said)), 2), "{kind:?} : {sent}");
                } else {
                    assert_eq!(pieces[0], Token::Text(Cow::Owned(format!("{before}\\"))), "{kind:?} : {sent}");
                }
            }
        }
    }
}

#[test]
fn a_word_ends_where_its_database_says() {
    let words = |kind: Kind, text: &str| {
        let pieces = tokens(kind, text);
        let word = |token: &Token<'_>| match token {
            Token::Word(word, _) => (*word).to_owned(),
            other => format!("{other:?}"),
        };
        pieces.iter().map(word).collect::<Vec<_>>()
    };
    for (text, there) in [
        ("na\u{ef}ve caf\u{e9}", vec!["na\u{ef}ve", "caf\u{e9}"]),
        ("\u{e9}t\u{e9}\u{a0}_x$1", vec!["\u{e9}t\u{e9}", "_x$1"]),
        ("a\tb\r\nc\u{b}d", vec!["a", "b", "c", "d"]),
        ("1e5 0x1F", vec!["1e5", "0x1F"]),
    ] {
        for kind in ALL {
            assert_eq!(words(kind, text), there, "{kind:?} : {text}");
        }
    }
    assert_eq!(words(PostgreSql, "a@b"), ["a", "Sign('@')", "b"]);
    assert_eq!(words(MySql, "a#b\nc"), ["a", "c"], "the rest of the line is a comment");
}

#[test]
fn a_text_says_whether_it_ends_the_transaction_it_opens() {
    for (kind, text, is_ended) in [
        (PostgreSql, "BEGIN; INSERT INTO a VALUES (1); COMMIT", true),
        (PostgreSql, "begin; insert into a values (1); end;", true),
        (PostgreSql, "BEGIN; ROLLBACK", true),
        (PostgreSql, "START TRANSACTION; SELECT 1; ABORT", true),
        (PostgreSql, "BEGIN; SELECT CASE WHEN a THEN 1 END FROM b", false),
        (PostgreSql, "BEGIN; SAVEPOINT a; ROLLBACK TO a", false),
        (PostgreSql, "BEGIN; SAVEPOINT a; ROLLBACK WORK TO SAVEPOINT a", false),
        (PostgreSql, "BEGIN; SAVEPOINT a; ROLLBACK TO a; COMMIT", true),
        (PostgreSql, "COMMIT; BEGIN; INSERT INTO a VALUES (1)", false),
        (PostgreSql, "BEGIN; INSERT INTO a VALUES ('COMMIT') -- ; COMMIT", false),
        (PostgreSql, "BEGIN", false),
        (PostgreSql, "", false),
    ] {
        assert_eq!(ends_its_own(kind, text), is_ended, "{kind:?} : {text}");
    }
}

#[test]
fn a_text_which_only_opens_a_transaction_does_nothing_in_it() {
    for text in [
        "BEGIN",
        "begin;",
        "/* now */ START TRANSACTION ISOLATION LEVEL SERIALIZABLE;",
        "BEGIN; SET LOCAL app.tenant = 'a'; SAVEPOINT b;",
        ";; BEGIN",
    ] {
        assert!(only_opens(PostgreSql, text), "{text}");
    }
    for text in [
        "BEGIN; SELECT 1",
        "BEGIN; INSERT INTO a VALUES (1)",
        "BEGIN; SAVEPOINT a; DELETE FROM a",
        "WITH a AS (SELECT 1) SELECT * FROM a",
        "BEGIN; (SELECT 1)",
        "BEGIN; COMMIT",
    ] {
        assert!(!only_opens(PostgreSql, text), "{text}");
    }
}

#[test]
fn most_statements_of_mysql_end_a_transaction() {
    for text in [
        "SELECT 1",
        "INSERT INTO a VALUES (1); update a set b = 2;",
        "DELETE FROM a WHERE b IN (SELECT 1)",
        "SET @start = 1",
        "SAVEPOINT one",
        "/*!40101 SET NAMES utf8 */",
        "SHOW TABLES",
        "",
    ] {
        assert!(leaves_open(text), "{text}");
    }
    for text in [
        "COMMIT",
        "BEGIN",
        "START TRANSACTION",
        "SET autocommit = 1",
        "SET @@session.autocommit = ON",
        "CREATE TABLE a (b INT)",
        "UPDATE a SET b = 1; TRUNCATE TABLE c",
        "/*!40000 ALTER TABLE a ENABLE KEYS */",
        "LOCK TABLES a WRITE",
        "UNLOCK TABLES",
        "CALL anything()",
        "RENAME TABLE a TO b",
        "GRANT ALL ON a.* TO b",
        "ANALYZE TABLE a",
    ] {
        assert!(!leaves_open(text), "{text}");
    }
}
