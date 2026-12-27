-- Functions of every kind PostgREST can call or not, views written by triggers and rules, domains and arrays of them, computed
-- fields, composite types : what `gen types typescript` says of each.
drop schema if exists callables cascade; create schema callables;
drop schema if exists callables_other cascade; create schema callables_other;
create domain callables.label as text check (value <> '');
create domain callables.labels as text[];
create type callables.pair as (a int, b callables.label, c text[], d jsonb);
create type callables.mood as enum ('good', 'bad');
create type callables_other.hidden_mood as enum ('up', 'down');
create table callables.posts (id bigint generated always as identity primary key, title text not null, one callables.label, many callables.label[], base callables.labels, how_long interval, pairs callables.pair, moods callables.mood[], other callables_other.hidden_mood, extra jsonb not null default '{}', slug text generated always as (lower(title)) stored);
create table callables.authors (id bigint primary key, post_id bigint references callables.posts(id), name text not null);
create table callables_other.things (id bigint primary key, note text);
-- A field of a row, computed ; one more, of a type which may be anything ; one whose name is a column's.
create function callables.excerpt(callables.posts) returns text language sql stable as $$ select left($1.title, 5) $$;
create function callables.as_json(p callables.posts) returns jsonb language sql stable as $$ select to_jsonb(p) $$;
create function callables.title(p callables.posts) returns text language sql stable as $$ select p.title $$;
create function callables.authors_of(p callables.posts) returns setof callables.authors language sql stable as $$ select * from callables.authors where post_id = p.id $$;
create function callables.first_author(p callables.posts) returns setof callables.authors rows 1 language sql stable as $$ select * from callables.authors where post_id = p.id limit 1 $$;
create function callables.post_of(a callables.authors) returns callables.posts language sql stable as $$ select * from callables.posts where id = a.post_id $$;
-- Arguments with and without names.
create function callables.no_names(int, int) returns int language sql as $$ select 1 $$;
create function callables.one_no_name(int) returns int language sql as $$ select 1 $$;
create function callables.takes_json(jsonb) returns int language sql as $$ select 1 $$;
create function callables.takes_text(text) returns int language sql as $$ select 1 $$;
create function callables.takes_text_or_nothing(text default 'x') returns int language sql as $$ select 1 $$;
create function callables.takes_row(callables.authors) returns int language sql as $$ select 1 $$;
create function callables.half_named(a int, text default 'x') returns int language sql as $$ select 1 $$;
-- Ways to call one name, and the ones PostgREST can not tell apart.
create function callables.ways(z int, b text) returns int language sql as $$ select 1 $$;
create function callables.ways(a int, b text, c text) returns text language sql as $$ select '' $$;
create function callables.ways(a int) returns text language sql as $$ select '' $$;
create function callables.which(id int) returns int language sql as $$ select 1 $$;
create function callables.which(id text) returns int language sql as $$ select 1 $$;
create function callables.which(id uuid) returns int language sql as $$ select 1 $$;
create function callables.maybe() returns int language sql as $$ select 1 $$;
create function callables.maybe(text default 'x') returns bigint language sql as $$ select 1::bigint $$;
-- What functions take and give.
create function callables.kinds(one callables.label, many callables.label[], p callables.pair, m callables.mood, i interval, r callables.posts, rs callables.posts[], variadic v text[]) returns callables.label language sql as $$ select 'a' $$;
create function callables.gives_pair() returns callables.pair language sql as $$ select null::callables.pair $$;
create function callables.gives_pairs() returns setof callables.pair language sql as $$ select null::callables.pair $$;
create function callables.gives_other() returns setof callables_other.things language sql as $$ select * from callables_other.things $$;
create function callables.gives_record() returns record language sql as $$ select 1, 2 $$;
create function callables.gives_records() returns setof record language sql as $$ select 1, 2 $$;
create function callables.gives_table() returns table (z callables.label, a interval, m callables.mood) language sql as $$ select 'a'::callables.label, '1 day'::interval, 'good'::callables.mood $$;
create function callables.gives_outs(out a int, out b text) language sql as $$ select 1, '' $$;
create function callables.gives_out(out a int) language sql as $$ select 1 $$;
create function callables.gives_anything(a anyelement) returns anyelement language sql as $$ select a $$;
create function callables.gives_void() returns void language sql as $$ select $$;
create function callables.gives_set() returns setof text language sql as $$ select '' $$;
create function callables.on_change() returns trigger language plpgsql as $$ begin return new; end $$;
-- Views which are written by a trigger, by a rule, by PostgreSQL alone, not at all.
create view callables.v_plain as select id, title, upper(title) as loud from callables.posts;
create view callables.v_insert as select p.id, p.title, count(*) as n from callables.posts p group by p.id;
create trigger t instead of insert on callables.v_insert for each row execute function callables.on_change();
create view callables.v_update as select p.id, p.title, count(*) as n from callables.posts p group by p.id;
create trigger t instead of update on callables.v_update for each row execute function callables.on_change();
create view callables.v_rule as select p.title, count(*) as n from callables.posts p group by p.title;
create rule r as on insert to callables.v_rule do instead insert into callables.posts (title) values (new.title);
create view callables.v_never as select count(*) as n from callables.posts;
