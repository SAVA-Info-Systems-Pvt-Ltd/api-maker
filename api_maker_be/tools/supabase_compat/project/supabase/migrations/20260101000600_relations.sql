-- More than one way between the same tables, and the other kinds of relations PostgREST finds.
create table probe.actors (id int primary key, name text unique not null, born int);
create table probe.films (id int primary key, title text not null, director int references probe.actors(id), writer int references probe.actors(id), star text references probe.actors(name));
create table probe.parts_played (film_id int references probe.films(id), actor_id int references probe.actors(id), called text, primary key (film_id, actor_id));
create table probe.stand_ins (film_id int references probe.films(id), actor_id int references probe.actors(id), primary key (film_id, actor_id));
create table probe.follows (follower int references probe.actors(id), followed int references probe.actors(id), since int, primary key (follower, followed));
-- One to one : by a primary key which is a foreign key, and by a unique one.
create table probe.posters (film_id int primary key references probe.films(id), url text);
create table probe.budgets (id int primary key, film_id int unique references probe.films(id), amount numeric);
-- A key of two columns.
create table probe.scenes (film_id int references probe.films(id), nr int, place text, primary key (film_id, nr));
create table probe.takes (id int primary key, film_id int, scene_nr int, good boolean, foreign key (film_id, scene_nr) references probe.scenes(film_id, nr));
create view probe.film_list as select id, title, director, writer from probe.films;
create view probe.known_actors as select id, name from probe.actors where born is not null;

insert into probe.actors values (1, 'Ann', 1970), (2, 'Bob', 1980), (3, 'Cid', null), (4, 'Dee', 1990);
insert into probe.films values (1, 'One', 1, 2, 'Dee'), (2, 'Two', 2, 2, null), (3, 'Three', null, 1, 'Ann');
insert into probe.parts_played values (1, 3, 'king'), (1, 4, 'queen'), (2, 4, null);
insert into probe.stand_ins values (1, 2), (3, 4);
insert into probe.follows values (1, 2, 2020), (2, 1, 2021), (3, 1, 2022), (4, 4, 2023);
insert into probe.posters values (1, 'one.png'), (3, null);
insert into probe.budgets values (1, 1, 10.50), (2, 2, 0);
insert into probe.scenes values (1, 1, 'roof'), (1, 2, 'cellar'), (2, 1, 'sea');
insert into probe.takes values (1, 1, 1, true), (2, 1, 1, false), (3, 2, 1, true), (4, null, null, null);
grant select, insert, update, delete on probe.actors, probe.films, probe.parts_played, probe.stand_ins, probe.follows, probe.posters, probe.budgets, probe.scenes, probe.takes, probe.film_list, probe.known_actors to anon, authenticated, service_role;
analyze;
