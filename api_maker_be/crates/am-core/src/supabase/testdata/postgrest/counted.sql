-- The tables counted.jsonl was recorded on (PostgREST 14.18 and 16.7, 1000 rows a page at most) : more rows than a page may have,
-- and what the planner knows of them.
DROP SCHEMA IF EXISTS counted CASCADE;
CREATE SCHEMA counted;
CREATE TABLE counted.numbers (n int PRIMARY KEY, kind text NOT NULL, note text);
INSERT INTO counted.numbers SELECT g, CASE WHEN g % 10 = 0 THEN 'ten' ELSE 'other' END, 'note ' || g FROM generate_series(1, 2500) g;
CREATE TABLE counted.few (id int PRIMARY KEY, n int REFERENCES counted.numbers (n));
INSERT INTO counted.few SELECT g, g FROM generate_series(1, 40) g;
-- What the planner thinks of this one is not what it holds : it was asked before the last rows came.
CREATE TABLE counted.grown (n int PRIMARY KEY) WITH (autovacuum_enabled = false);
INSERT INTO counted.grown SELECT g FROM generate_series(1, 1200) g;
ANALYZE counted.grown;
INSERT INTO counted.grown SELECT g FROM generate_series(1201, 2000) g;
CREATE FUNCTION counted.above(low int) RETURNS SETOF counted.numbers LANGUAGE sql STABLE AS $$ SELECT * FROM counted.numbers WHERE n > low $$;
CREATE FUNCTION counted.one_to(most int) RETURNS SETOF int LANGUAGE sql STABLE AS $$ SELECT generate_series(1, most) $$;
CREATE FUNCTION counted.found(low int) RETURNS SETOF counted.numbers LANGUAGE plpgsql AS $$ BEGIN RETURN QUERY SELECT * FROM counted.numbers WHERE n > low; END $$;
GRANT USAGE ON SCHEMA counted TO anon;
GRANT ALL ON ALL TABLES IN SCHEMA counted TO anon;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA counted TO anon;
ANALYZE counted.numbers;
ANALYZE counted.few;
