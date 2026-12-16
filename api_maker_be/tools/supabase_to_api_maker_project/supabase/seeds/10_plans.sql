-- The plans of TeamBoard. [db.seed] sql_paths of config.jsonc runs seed.sql, then the files of seeds/ in the order of their
-- names, once each : when the database is made, and for a file whose hash changed.
insert into public.plans (id, name, seats, price_cents) values
    ('free', 'Free', 3, 0),
    ('team', 'Team', 25, 900),
    ('business', 'Business', 250, 2900);
