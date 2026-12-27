-- The functions given.jsonl was recorded on (PostgREST 14.18 and 16.7) : what they are given comes from the address of a `GET`.
DROP SCHEMA IF EXISTS given CASCADE;
CREATE SCHEMA given;
CREATE FUNCTION given.add_all(VARIADIC v int[]) RETURNS int LANGUAGE sql IMMUTABLE AS $$ SELECT sum(x)::int FROM unnest(v) x $$;
CREATE FUNCTION given.words(VARIADIC w text[]) RETURNS text LANGUAGE sql IMMUTABLE AS $$ SELECT array_to_string(w, '|', '-') $$;
CREATE FUNCTION given.key_of(doc json, key text) RETURNS text LANGUAGE sql IMMUTABLE AS $$ SELECT doc ->> key $$;
CREATE FUNCTION given.same(doc jsonb) RETURNS jsonb LANGUAGE sql IMMUTABLE AS $$ SELECT doc $$;
CREATE FUNCTION given.among(ids int[]) RETURNS SETOF int LANGUAGE sql STABLE AS $$ SELECT x FROM unnest(ids) x ORDER BY x $$;
CREATE FUNCTION given.said(what text, times int DEFAULT 1, loud boolean DEFAULT false) RETURNS text LANGUAGE sql IMMUTABLE AS $$ SELECT repeat(CASE WHEN loud THEN upper(what) ELSE what END, times) $$;
CREATE FUNCTION given.day(at timestamptz, on_day date DEFAULT NULL) RETURNS text LANGUAGE sql STABLE AS $$ SELECT (at AT TIME ZONE 'UTC')::text || coalesce(' ' || on_day::text, '') $$;
CREATE TABLE given.many (n int PRIMARY KEY);
INSERT INTO given.many SELECT generate_series(1, 20000);
ANALYZE given.many;
CREATE FUNCTION given.above(low int) RETURNS SETOF given.many LANGUAGE sql STABLE AS $$ SELECT * FROM given.many WHERE n > low $$;
GRANT USAGE ON SCHEMA given TO anon;
GRANT SELECT ON given.many TO anon;
GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA given TO anon;
