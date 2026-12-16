-- Run by `supabase db reset` after the migrations, then the files of seeds/ ([db.seed] sql_paths of config.jsonc).
-- Users, teams and tasks are made by the suite itself (tests/support/fixtures.ts), through the APIs.
-- The secrets of Vault come from [db.vault] of config.jsonc.

select public.seed_reference_data();
