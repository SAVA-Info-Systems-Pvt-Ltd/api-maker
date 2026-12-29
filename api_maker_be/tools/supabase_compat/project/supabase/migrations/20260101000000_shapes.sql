-- What the probe asks about : shapes which PostgREST documents, on both sides the same.
create schema if not exists probe;
grant usage on schema probe to anon, authenticated, service_role;

create type probe.mood as enum ('sad', 'ok', 'happy');
create domain probe.color as int;
create table probe.authors (id int primary key, name text not null, born date, mood probe.mood, tags text[], extra jsonb, rating numeric(4,2));
create table probe.books (id int primary key, author_id int references probe.authors(id), title text not null, pages int, price numeric(10,2), published timestamptz, info jsonb, during int4range, on_sale boolean, body tsvector, paint probe.color);
create table probe.reviews (book_id int references probe.books(id), nr int, stars int, note text, primary key (book_id, nr));
create table probe.shelves (id int primary key, label text, parent int references probe.shelves(id));
create table probe.shelf_books (shelf_id int references probe.shelves(id), book_id int references probe.books(id), place int, primary key (shelf_id, book_id));
create table probe.generated (id int generated always as identity primary key, a int not null default 5, b int generated always as (a * 2) stored, c text default 'none', at timestamptz default '2026-01-01T00:00:00Z');
create table probe."Odd Names" ("Id" int primary key, "first name" text, "a.b" text, "x,y" text);
create table probe.no_key (n int, t text);
create table probe.closed (id int primary key, owner text);
create table probe.bytes (id int primary key, data bytea, at_time time, span interval, uid uuid, net inet, bits bit(4), f real, d double precision, big bigint, js json, arr int[], arr2 int[][]);
create table probe.parted (id int, day date, primary key (id, day)) partition by range (day);
create table probe.parted_a partition of probe.parted for values from ('2026-01-01') to ('2027-01-01');

insert into probe.authors values
 (1,'Ann','1980-02-03','happy','{poet,novel}','{"city":"Pune","deep":{"n":1,"list":[1,2,3]}}',4.50),
 (2,'Bob',null,'ok','{}','{"city":null}',3.25),
 (3,'Çelik O''Neil','1970-12-31',null,null,null,null),
 (4,'','2000-01-01','sad','{"with,comma","with \"quote\"",null}','[1,"two",null]',0);
insert into probe.books values
 (1,1,'First light',120,9.99,'2026-01-01T10:00:00Z','{"isbn":"a1","langs":["en","hi"]}','[1,10)',true,to_tsvector('english','the first light of the morning'),255),
 (2,1,'Second wind',340,19.50,'2026-02-01T10:00:00.123456Z','{"isbn":"b2","langs":[]}','[5,20)',false,to_tsvector('english','a second strong wind'),1),
 (3,2,'Third (rail)',55,null,null,null,null,null,null,null),
 (4,null,'Orphan, alone',0,0,'1999-12-31T23:59:59+05:30','{"isbn":null}','empty',true,to_tsvector('english','an orphan book'),16711680),
 (5,3,'100% "real"',999,1000000.01,'2030-06-15T00:00:00Z','{"isbn":"e5","n":1.50}','[100,)',false,to_tsvector('simple','hundred'),0);
insert into probe.reviews values (1,1,5,'great'),(1,2,3,null),(2,1,4,'good'),(3,1,1,'bad'),(5,1,5,'five');
insert into probe.shelves values (1,'top',null),(2,'middle',1),(3,'low',1),(4,'lone',null);
insert into probe.shelf_books values (1,1,1),(1,2,2),(2,1,1),(3,3,1);
insert into probe.generated (a,c) values (1,'x'),(2,null);
insert into probe."Odd Names" values (1,'Ann','dot','comma'),(2,null,'','x');
insert into probe.no_key values (1,'a'),(1,'a'),(2,null);
insert into probe.closed values (1,'anon'),(2,'somebody');
insert into probe.bytes values (1,'\xdeadbeef','10:20:30','1 day 02:00:00','11111111-1111-4111-8111-111111111111','10.0.0.1/24','1010',1.5,0.1,9007199254740993,'{"a" : 1}','{1,2,null}','{{1,2},{3,4}}'),(2,null,null,null,null,null,null,'NaN','Infinity',null,null,null,null);
insert into probe.parted values (1,'2026-05-05');
alter table probe.closed enable row level security;
create policy see on probe.closed for select using (owner = current_user);

create view probe.book_list as select b.id, b.title, a.name as author, b.author_id from probe.books b left join probe.authors a on a.id = b.author_id;
create view probe.simple_books as select id, title, author_id, pages from probe.books;
create materialized view probe.counts as select author_id, count(*) n from probe.books group by author_id;

-- Columns and relations which are computed.
create function probe.shout(probe.authors) returns text language sql stable as $$ select upper($1.name) $$;
create function probe.main_author(probe.books) returns setof probe.authors rows 1 language sql stable as $$ select * from probe.authors where id = $1.author_id $$;
create function probe.good_reviews(probe.books) returns setof probe.reviews language sql stable as $$ select * from probe.reviews where book_id = $1.id and stars >= 4 $$;

-- Domain representations.
create function probe.color_to_json(probe.color) returns json language sql immutable as $$ select to_json('#' || lpad(to_hex($1::int), 6, '0')) $$;
create function probe.color_from_json(json) returns probe.color language sql immutable as $$ select ('x' || lpad(replace($1 #>> '{}', '#', ''), 8, '0'))::bit(32)::int::probe.color $$;
create function probe.color_from_text(text) returns probe.color language sql immutable as $$ select ('x' || lpad(replace($1, '#', ''), 8, '0'))::bit(32)::int::probe.color $$;
create cast (probe.color as json) with function probe.color_to_json(probe.color) as implicit;
create cast (json as probe.color) with function probe.color_from_json(json) as implicit;
create cast (text as probe.color) with function probe.color_from_text(text) as implicit;

-- Media type handlers.
create domain probe."text/html" as text;
create domain probe."application/octet-stream" as bytea;
create domain probe."text/plain" as text;
create domain probe."*/*" as bytea;
create function probe.page() returns probe."text/html" language sql stable as $$ select '<h1>hi</h1>'::probe."text/html" $$;
create function probe.raw() returns probe."application/octet-stream" language sql stable as $$ select '\xdeadbeef'::probe."application/octet-stream" $$;
create function probe.plain() returns probe."text/plain" language sql stable as $$ select 'just text'::probe."text/plain" $$;
create function probe.any_kind() returns probe."*/*" language plpgsql stable as $$ begin perform set_config('response.headers', '[{"Content-Type": "text/calendar"}]', true); return 'BEGIN:VCALENDAR'::bytea; end $$;

-- Functions of each kind.
create function probe.add_them(a int, b int) returns int language sql immutable as $$ select a + b $$;
create function probe.greet(name text default 'you') returns text language sql immutable as $$ select 'hello ' || name $$;
create function probe.nothing() returns void language sql as $$ select $$;
create function probe.as_json() returns json language sql immutable as $$ select '{"a":[1,2]}'::json $$;
create function probe.null_json() returns json language sql immutable as $$ select null::json $$;
create function probe.one_book(which int) returns probe.books language sql stable as $$ select * from probe.books where id = which $$;
create function probe.many_books(min_pages int) returns setof probe.books language sql stable as $$ select * from probe.books where pages >= min_pages order by id $$;
create function probe.names() returns setof text language sql stable as $$ select name from probe.authors order by id $$;
create function probe.table_of(n int) returns table (i int, sq int) language sql immutable as $$ select g, g * g from generate_series(1, n) g $$;
create function probe.outs(a int, out b int, out c text) language sql immutable as $$ select a + 1, 'c' || a $$;
create function probe.body_json(json) returns json language sql immutable as $$ select $1 $$;
create function probe.body_text(text) returns text language sql immutable as $$ select 'got ' || $1 $$;
create function probe.body_bytes(bytea) returns int language sql immutable as $$ select length($1) $$;
create function probe.over(a int) returns text language sql immutable as $$ select 'one int' $$;
create function probe.over(a int, b int) returns text language sql immutable as $$ select 'two ints' $$;
create function probe.over(a text, c text) returns text language sql immutable as $$ select 'two texts' $$;
create function probe.unclear(a int) returns text language sql immutable as $$ select 'int' $$;
create function probe.unclear(a text) returns text language sql immutable as $$ select 'text' $$;
create function probe.sum_all(variadic v int[]) returns int language sql immutable as $$ select sum(x)::int from unnest(v) x $$;
create function probe.takes_array(ids int[]) returns int[] language sql immutable as $$ select ids $$;
create function probe.takes_mood(m probe.mood) returns probe.mood language sql immutable as $$ select m $$;
create function probe.takes_row(b jsonb) returns jsonb language sql immutable as $$ select b $$;
create function probe.changes_it() returns int language plpgsql volatile as $$ begin update probe.no_key set t = t where n = 1; return 1; end $$;
create function probe.fails_plain() returns int language plpgsql as $$ begin raise exception 'it failed' using detail = 'the detail', hint = 'the hint'; end $$;
create function probe.fails_code() returns int language plpgsql as $$ begin raise exception 'no payment' using errcode = 'PT402', detail = 'quota', hint = 'pay'; end $$;
create function probe.fails_pgrst() returns int language plpgsql as $$ begin raise sqlstate 'PGRST' using message = '{"code":"123","message":"Payment Required","details":"Quota exceeded","hint":"Upgrade your plan"}', detail = '{"status":402,"headers":{"X-Powered-By":"Nerd Rage"}}'; end $$;
create function probe.fails_pgrst_bad() returns int language plpgsql as $$ begin raise sqlstate 'PGRST' using message = 'not json', detail = 'nor this'; end $$;
create function probe.fails_words() returns int language plpgsql as $$ begin raise sqlstate 'PGRST' using message = '{"code":"123","message":"Pay"}', detail = '{"status":402,"headers":{"X-Own":"1"},"status_text":"Pay first"}'; end $$;
create function probe.fails_words_bad() returns int language plpgsql as $$ begin raise sqlstate 'PGRST' using message = '{"code":"123","message":"Pay"}', detail = '{"status":402,"headers":{},"status_text":4}'; end $$;
create function probe.fails_auth() returns int language plpgsql as $$ begin raise insufficient_privilege using message = 'not you'; end $$;
create function probe.fails_check() returns int language plpgsql as $$ begin raise check_violation using message = 'bad value'; end $$;
create function probe.status_teapot() returns json language plpgsql as $$ begin perform set_config('response.status', '418', true); perform set_config('response.headers', '[{"X-Tea": "green"}, {"Cache-Control": "no-store"}]', true); return '{"tea":true}'; end $$;
create function probe.who_asks() returns json language sql stable as $$ select json_build_object('role', current_user, 'claims', current_setting('request.jwt.claims', true)::json ->> 'role', 'method', current_setting('request.method', true), 'path', current_setting('request.path', true), 'x', current_setting('request.headers', true)::json ->> 'x-probe', 'cookie', current_setting('request.cookies', true)::jsonb) $$;
-- SQL which signs tokens itself reads the secret of the project from the settings of the database.
create function probe.secret_seen() returns text language sql stable as $$ select md5(current_setting('app.settings.jwt_secret')) || ' ' || current_setting('app.settings.jwt_exp') $$;
create function probe.zone() returns text language sql stable as $$ select current_setting('timezone') $$;
-- What reaches the database of a request : the names of its headers.
create function probe.headers_seen() returns json language sql stable as $$ select json_agg(name order by name) from json_object_keys(current_setting('request.headers', true)::json) name $$;
-- Settings of a function which count for the whole transaction of its call.
create function probe.how_long() returns text language sql stable set statement_timeout = '4321ms' as $$ select current_setting('statement_timeout') $$;
create function probe.how_long_really() returns text language sql stable as $$ select current_setting('statement_timeout') $$;
create function probe.alone() returns text language sql stable set default_transaction_isolation = 'serializable' as $$ select current_setting('transaction_isolation') $$;
create function probe.says(headers text, status text default null) returns json language plpgsql as $$ begin if headers is not null then perform set_config('response.headers', headers, true); end if; if status is not null then perform set_config('response.status', status, true); end if; return '{"said":true}'; end $$;
create function probe.takes_letters(c character, b bit) returns text language sql immutable as $$ select c || b::text $$;
create function probe.with_embed() returns setof probe.books language sql stable as $$ select * from probe.books order by id desc $$;

-- More rows than an answer may have (`max_rows`), a table a role may read some columns of only, a default which comes from a domain.
create table probe.wholes (id int primary key);
create table probe.parts (id int primary key, whole int references probe.wholes(id));
insert into probe.wholes values (1), (2);
insert into probe.parts select n, 1 from generate_series(1, 1100) n;
create table probe.partly (id int primary key, shown text, hidden text default 'secret');
insert into probe.partly values (1, 'yes', 'no');
create domain probe.rank as int default 7;
-- A constraint which is checked at the end of a transaction.
create table probe.later (id int primary key, whole int references probe.wholes(id) deferrable initially deferred);
create table probe.ranked (id int primary key, place probe.rank, word text default 'none');

grant all on all tables in schema probe to anon, authenticated, service_role;
revoke all on probe.partly from anon, authenticated;
grant select (id, shown), insert, update, delete on probe.partly to anon, authenticated;
grant usage on all sequences in schema probe to anon, authenticated, service_role;
grant execute on all functions in schema probe to anon, authenticated, service_role;
analyze;
