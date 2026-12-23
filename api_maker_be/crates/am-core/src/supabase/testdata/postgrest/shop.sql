-- The database of `answers.jsonl` : a small shop of projects and tasks. The requests of that file were asked of PostgREST 16.7 (the
-- version of Supabase CLI 3.6.0) on this schema, on 16 Dec 2026, connected as Supabase's role `authenticator` (with its
-- `safeupdate` and its time limits) ; `rest_answers_tests.rs` asks the engine the same.
drop schema if exists shop cascade;
create schema shop;
grant usage on schema shop to anon, authenticated, service_role;
create table shop.clients (id int primary key, name text not null, country text);
create table shop.projects (id int primary key, name text not null, client_id int references shop.clients(id), budget numeric(10,2), started date, meta jsonb);
create table shop.tasks (id int primary key, project_id int references shop.projects(id), title text not null, estimate numeric, points int, done boolean not null default false, due timestamptz, info jsonb);
create table shop.people (id int primary key, name text not null, rate numeric);
create table shop.task_people (task_id int references shop.tasks(id), person_id int references shop.people(id), primary key (task_id, person_id));
create table shop.details (project_id int primary key references shop.projects(id), cost numeric, note text);
create table shop.secret_sales (id int primary key, region text, amount numeric, owner text);
insert into shop.clients values (1,'Acme','IN'),(2,'Globex','US'),(3,'Empty',null);
insert into shop.projects values (1,'Telescope',1,1000.50,'2026-01-05','{"tier":"gold","score":7}'),(2,'Rocket',1,2500,'2026-03-01','{"tier":"gold","score":9}'),(3,'Rover',2,null,'2026-02-01','{"tier":"silver","score":4}'),(4,'Idle',null,10,null,null);
insert into shop.tasks values
 (1,1,'Polish mirror',3.5,3,true ,'2026-04-01 10:00+00','{"points":5,"kind":"a"}'),
 (2,1,'Mount',2,5,false,'2026-04-03 10:00+00','{"points":1,"kind":"b"}'),
 (3,2,'Launch pad',8,8,false,null,'{"points":2,"kind":"a"}'),
 (4,2,'Fuel',null,1,true,'2026-05-01 00:00+00','{"points":3,"kind":"a"}'),
 (5,3,'Wheels',1.25,2,false,null,null),
 (6,null,'Orphan',4,null,false,null,'{"points":9}');
insert into shop.people values (1,'alice',50),(2,'bob',40.5),(3,'carol',null);
insert into shop.task_people values (1,1),(1,2),(2,1),(3,2),(3,3),(5,3);
insert into shop.details values (1,99.5,'x'),(2,10,'y');
insert into shop.secret_sales values (1,'north',10,'anon'),(2,'north',20,'anon'),(3,'south',5,'other'),(4,'south',7,'anon');
create view shop.open_tasks with (security_invoker=true) as select id, project_id, title, estimate from shop.tasks where not done;
create function shop.tasks_of(project int) returns setof shop.tasks language sql stable as $$ select * from shop.tasks where project_id = project $$;
create function shop.total_of(project int) returns numeric language sql stable as $$ select sum(estimate) from shop.tasks where project_id = project $$;
grant all on all tables in schema shop to anon, authenticated, service_role;
grant execute on all functions in schema shop to anon, authenticated, service_role;
alter table shop.secret_sales enable row level security;
create policy "own" on shop.secret_sales for select using (owner = current_user);
create table shop.votes (id int primary key, project_id int references shop.projects(id), count int);
insert into shop.votes values (1,1,10),(2,1,5),(3,2,7);
create or replace function shop.label(shop.projects) returns text language sql stable as $$ select upper($1.name) $$;
create or replace function shop.boss(shop.projects) returns setof shop.clients rows 1 language sql stable as $$ select * from shop.clients where id = $1.client_id $$;
create or replace function shop.recent(shop.projects) returns setof shop.tasks language sql stable as $$ select * from shop.tasks where project_id = $1.id and not done $$;
create or replace function shop.slow() returns int language sql volatile as $$ select 1 from pg_sleep(5) $$;
grant all on shop.votes to anon, authenticated, service_role;
grant execute on all functions in schema shop to anon, authenticated, service_role;
-- Functions which name the columns of their rows themselves.
create function shop.found(word text, most int default 10) returns table (kind text, id int, "Name" text, score numeric, at date) language plpgsql stable as $$ begin return query select 'project', p.id, p.name, 1.5, date '2026-01-02' from shop.projects p where p.name ilike '%' || word || '%' union all select 'task', t.id, t.title, t.estimate, null from shop.tasks t where t.title ilike '%' || word || '%' order by 1, 2 limit most; end $$;
create function shop.ids_of(project int) returns table (id int) language sql stable as $$ select t.id from shop.tasks t where t.project_id = project order by t.id $$;
create function shop.first_of(project int, out id int, out title text) language sql stable as $$ select t.id, t.title from shop.tasks t where t.project_id = project order by t.id limit 1 $$;
create function shop.how_many(out total int) language sql stable as $$ select count(*)::int from shop.tasks $$;
create function shop.squared(inout n int, out square int) language sql immutable as $$ select n, n * n $$;
create function shop.pairs(inout n int, out twice int) returns setof record language sql immutable as $$ select g, g * 2 from generate_series(1, n) g $$;
create function shop.whole(project int) returns table (task shop.tasks, place bigint) language sql stable as $$ select t, row_number() over (order by t.id) from shop.tasks t where t.project_id = project order by t.id $$;
create function shop.loose() returns record language sql immutable as $$ select 1, 'one'::text $$;
-- Columns which hold no JSON, and are read as JSON : an array, a row of another table.
create table shop.boxes (id int primary key, sizes int[], owner shop.clients, words text[]);
insert into shop.boxes values (1,'{3,5}',row(1,'Acme','IN'),'{red,"dark blue"}'),(2,'{7}',row(2,'Globex','US'),null),(3,null,null,'{}');
grant all on shop.boxes to anon, authenticated, service_role;
grant execute on all functions in schema shop to anon, authenticated, service_role;
