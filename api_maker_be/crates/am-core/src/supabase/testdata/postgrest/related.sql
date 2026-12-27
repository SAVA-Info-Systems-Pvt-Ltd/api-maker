-- What an embedded table may be : foreign keys within a schema, to another exposed schema and to one which is not, two
-- between the same tables, to the table itself, one-to-one, junction tables, views on either side, functions of a row.
DROP SCHEMA IF EXISTS related, related_other, related_hidden CASCADE;
CREATE SCHEMA related;
CREATE SCHEMA related_other;
CREATE SCHEMA related_hidden;

CREATE TABLE related_other.people (id int PRIMARY KEY, name text NOT NULL, email text);
CREATE TABLE related_hidden.secrets (id int PRIMARY KEY, word text);
CREATE TABLE related.teams (
  id int PRIMARY KEY, name text,
  lead_id int REFERENCES related_other.people(id),
  secret_id int REFERENCES related_hidden.secrets(id));
CREATE TABLE related_other.badges (id int PRIMARY KEY, label text, team_id int REFERENCES related.teams(id));
CREATE TABLE related_hidden.papers (id int PRIMARY KEY, team_id int REFERENCES related.teams(id));
-- The people of the other schema, under their name.
CREATE VIEW related.people AS SELECT id, name FROM related_other.people;
CREATE VIEW related.teams_view AS SELECT id, name, lead_id FROM related.teams;

CREATE TABLE related.games (
  id int PRIMARY KEY, name text,
  home_id int CONSTRAINT games_home_fkey REFERENCES related.teams(id),
  away_id int CONSTRAINT games_away_fkey REFERENCES related.teams(id));
CREATE TABLE related.matches (id int PRIMARY KEY, name text, team_id int CONSTRAINT matches_team_fkey REFERENCES related.teams(id));
CREATE VIEW related.matches_view AS SELECT id, name, team_id AS of_team FROM related.matches;

CREATE TABLE related.staff (
  id int PRIMARY KEY, name text,
  boss_id int CONSTRAINT staff_boss_fkey REFERENCES related.staff(id),
  mentor_id int CONSTRAINT staff_mentor_fkey REFERENCES related.staff(id));
CREATE TABLE related.folders (id int PRIMARY KEY, name text, parent_id int CONSTRAINT folders_parent_fkey REFERENCES related.folders(id));

CREATE TABLE related.team_notes (team_id int PRIMARY KEY REFERENCES related.teams(id), note text);
CREATE TABLE related.team_logos (id int PRIMARY KEY, url text, team_id int UNIQUE CONSTRAINT logos_team_fkey REFERENCES related.teams(id));

CREATE TABLE related.players (id int PRIMARY KEY, name text);
CREATE TABLE related.team_players (
  team_id int CONSTRAINT tp_team_fkey REFERENCES related.teams(id),
  player_id int CONSTRAINT tp_player_fkey REFERENCES related.players(id), shirt int, PRIMARY KEY (team_id, player_id));
CREATE TABLE related.clubs (id int PRIMARY KEY, name text);
CREATE TABLE related.club_players (
  club_id int REFERENCES related.clubs(id), player_id int REFERENCES related.players(id), PRIMARY KEY (club_id, player_id));
CREATE TABLE related.club_guests (
  club_id int REFERENCES related.clubs(id), player_id int REFERENCES related.players(id), PRIMARY KEY (club_id, player_id));
CREATE TABLE related.fields (id int PRIMARY KEY, name text);
-- Junction tables of the other schema, and of the one which is not exposed.
CREATE TABLE related_other.club_fields (
  club_id int REFERENCES related.clubs(id), field_id int REFERENCES related.fields(id), PRIMARY KEY (club_id, field_id));
CREATE TABLE related_hidden.team_fields (
  team_id int REFERENCES related.teams(id), field_id int REFERENCES related.fields(id), PRIMARY KEY (team_id, field_id));

CREATE FUNCTION related.best_player(related.teams) RETURNS SETOF related.players LANGUAGE sql STABLE ROWS 1 AS
  $$ SELECT p.* FROM related.players p JOIN related.team_players t ON t.player_id = p.id WHERE t.team_id = $1.id ORDER BY t.shirt LIMIT 1 $$;
CREATE FUNCTION related.badges_of(related.teams) RETURNS SETOF related_other.badges LANGUAGE sql STABLE AS
  $$ SELECT b.* FROM related_other.badges b WHERE b.team_id = $1.id $$;
CREATE FUNCTION related_other.elsewhere(related.teams) RETURNS SETOF related.players LANGUAGE sql STABLE AS
  $$ SELECT p.* FROM related.players p $$;
-- Rows in an order of its own.
CREATE FUNCTION related.ranking() RETURNS SETOF related.teams LANGUAGE sql STABLE AS
  $$ SELECT t.* FROM related.teams t ORDER BY t.id DESC $$;

INSERT INTO related_other.people VALUES (1, 'Ann', 'ann@example.com'), (2, 'Bob', 'bob@example.com');
INSERT INTO related_hidden.secrets VALUES (1, 'hush');
INSERT INTO related.teams VALUES (1, 'Reds', 1, 1), (2, 'Blues', 2, NULL), (3, 'Greens', NULL, NULL);
INSERT INTO related_other.badges VALUES (1, 'gold', 1);
INSERT INTO related_hidden.papers VALUES (1, 1);
INSERT INTO related.games VALUES (1, 'opening', 1, 2), (2, 'final', 2, 1);
INSERT INTO related.matches VALUES (1, 'friendly', 1);
INSERT INTO related.staff VALUES (1, 'Zoe', NULL, NULL), (2, 'Yan', 1, 1), (3, 'Xia', 1, 2);
INSERT INTO related.folders VALUES (1, 'root', NULL), (2, 'docs', 1), (3, 'pictures', 1);
INSERT INTO related.team_notes VALUES (1, 'first');
INSERT INTO related.team_logos VALUES (1, 'red.png', 1);
INSERT INTO related.players VALUES (1, 'Kim'), (2, 'Lee');
INSERT INTO related.team_players VALUES (1, 1, 7), (1, 2, 3);
INSERT INTO related.clubs VALUES (1, 'Town');
INSERT INTO related.club_players VALUES (1, 1);
INSERT INTO related.club_guests VALUES (1, 2);
INSERT INTO related.fields VALUES (1, 'North');
INSERT INTO related_other.club_fields VALUES (1, 1);
INSERT INTO related_hidden.team_fields VALUES (1, 1);

GRANT USAGE ON SCHEMA related, related_other, related_hidden TO anon, authenticated, service_role;
GRANT ALL ON ALL TABLES IN SCHEMA related, related_other, related_hidden TO anon, authenticated, service_role;
