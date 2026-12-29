# Import of the Supabase project teamboard

Compatibility : **99 %** (230 of 232 objects, functions and settings work as they did on Supabase).

The engine answers Supabase's APIs on the database itself : the SQL of the migrations is applied as it is, the policies are enforced by PostgreSQL (`[policies] mode = "native"`).

## Summary

| What | Count | Needs a look |
|---|---:|---:|
| Changes of tables | 1 | 0 |
| Comments | 7 | 0 |
| Cron jobs | 2 | 0 |
| Database webhooks | 1 | 0 |
| Extensions | 4 | 0 |
| Functions | 28 | 0 |
| Indexes | 8 | 0 |
| Other statements | 4 | 0 |
| Policies | 44 | 0 |
| Realtime publications | 1 | 0 |
| Rights | 30 | 0 |
| Roles | 1 | 0 |
| Row level security | 16 | 0 |
| Schemas | 2 | 0 |
| Storage buckets | 1 | 0 |
| Tables | 14 | 0 |
| Triggers | 4 | 0 |
| Types | 2 | 0 |
| Views | 2 | 0 |
| Edge Functions | 6 | 0 |
| Settings which are not Supabase's defaults | 54 | 2 |

## Needs a look

- The setting `auth.rate_limit.email_sent` : The mails of an hour are not counted : your mail provider does it. [auth.email] max_frequency is followed.
- The setting `auth.rate_limit.sms_sent` : The SMS of an hour are not counted : your SMS provider does it. [auth.sms] max_frequency is followed.

## Mails, SMS and the hooks of Auth

- Mails : your settings name no provider, and the mail server built into supabase.com is made for tests. Before people use the app on the Internet, set your own provider : `npx api-maker hook new send-email --provider=resend` (or `sendgrid`, `postmark`, `smtp`, `http`).
- SMS : your hook `send_sms` sends them, as on Supabase (`pg-functions://postgres/public/keep_sms`).
- On your machine nothing has to be set : the mail catcher keeps every mail and every SMS (http://127.0.0.1:54324, and the page Mail and SMS of the admin panel), so any address and any number signs in.
- The hook `custom_access_token` is called as on Supabase (`pg-functions://postgres/public/custom_access_token_hook`).

## Edge Functions

Served at `/functions/v1/<name>` from `edge_functions/<name>/`, run by Deno as they are : each a process of its own in a sandbox of the project, with the permissions a function has on Supabase (Sandbox Settings > Edge Functions of the panel changes them). They are not custom APIs : the panel shows them in its Supabase section.

| Function | verify_jwt | Packages |
|---|---|---|
| `admin-report` | false | `npm:@supabase/server@1` |
| `hello` | false | - |
| `live` | false | `npm:@supabase/supabase-js@2` |
| `on-comment` | false | `npm:@supabase/supabase-js@2` |
| `signed-webhook` | false | - |
| `task-digest` | true | `jsr:@supabase/supabase-js@2` |

## supabase/migrations/20260101000000_types_and_tables.sql

| Line | Object | Became |
|---:|---|---|
| 4 | type `public.team_role` | kept as SQL, applied in the order of the migrations |
| 5 | type `public.task_status` | kept as SQL, applied in the order of the migrations |
| 8 | table `public.profiles` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 17 | comment on a table | kept as SQL, applied in the order of the migrations |
| 19 | table `public.teams` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 27 | table `public.team_members` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 34 | index `team_members_user_idx` on `public.team_members` | kept as SQL, applied in the order of the migrations |
| 36 | table `public.projects` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 43 | index `projects_team_idx` on `public.projects` | kept as SQL, applied in the order of the migrations |
| 45 | table `public.tasks` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 66 | index `tasks_team_idx` on `public.tasks` | kept as SQL, applied in the order of the migrations |
| 67 | index `tasks_project_idx` on `public.tasks` | kept as SQL, applied in the order of the migrations |
| 68 | index `tasks_search_idx` on `public.tasks` | kept as SQL, applied in the order of the migrations |
| 69 | index `tasks_tags_idx` on `public.tasks` | kept as SQL, applied in the order of the migrations |
| 71 | table `public.comments` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 78 | index `comments_task_idx` on `public.comments` | kept as SQL, applied in the order of the migrations |
| 80 | table `public.labels` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 87 | table `public.task_labels` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 94 | table `public.activity` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 102 | index `activity_team_idx` on `public.activity` | kept as SQL, applied in the order of the migrations |
| 104 | table `public.public_posts` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 113 | table `public.cron_heartbeat` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 119 | view `public.task_overview` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 125 | schema `reporting` | kept as SQL, applied in the order of the migrations |
| 126 | view `reporting.team_stats` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 134 | `grant usage on schema public to anon, authenticated, service_role` | rights of the roles : the engine runs each request as its role |
| 135 | `grant select, insert, update, delete on all tables in schema public to anon, aut…` | rights of the roles : the engine runs each request as its role |
| 136 | `grant usage, select on all sequences in schema public to anon, authenticated, se…` | rights of the roles : the engine runs each request as its role |
| 137 | `grant usage on schema reporting to anon, authenticated, service_role` | rights of the roles : the engine runs each request as its role |
| 138 | `grant select on all tables in schema reporting to authenticated, service_role` | rights of the roles : the engine runs each request as its role |

## supabase/migrations/20260101000100_functions_and_triggers.sql

| Line | Object | Became |
|---:|---|---|
| 4 | function `public.set_updated_at` | kept as SQL ; callable by /rest/v1/rpc |
| 12 | trigger `profiles_set_updated_at` on `public.profiles` | kept as SQL : the trigger runs in PostgreSQL |
| 14 | trigger `tasks_set_updated_at` on `public.tasks` | kept as SQL : the trigger runs in PostgreSQL |
| 18 | function `public.handle_new_user` | kept as SQL ; callable by /rest/v1/rpc |
| 32 | trigger `on_auth_user_created` on `auth.users` | kept as SQL : the trigger runs in PostgreSQL |
| 36 | function `public.log_task_activity` | kept as SQL ; callable by /rest/v1/rpc |
| 57 | trigger `tasks_log_activity` on `public.tasks` | kept as SQL : the trigger runs in PostgreSQL |
| 61 | function `public.create_team` | kept as SQL ; callable by /rest/v1/rpc |
| 78 | function `public.search_tasks` | kept as SQL ; callable by /rest/v1/rpc |
| 84 | function `public.task_stats` | kept as SQL ; callable by /rest/v1/rpc |
| 94 | function `public.add_numbers` | kept as SQL ; callable by /rest/v1/rpc |
| 100 | function `public.fail_on_purpose` | kept as SQL ; callable by /rest/v1/rpc |

## supabase/migrations/20260101000200_policies.sql

| Line | Object | Became |
|---:|---|---|
| 5 | row level security turned on for `public.profiles` | row level security : enforced by PostgreSQL for every role |
| 6 | row level security turned on for `public.teams` | row level security : enforced by PostgreSQL for every role |
| 7 | row level security turned on for `public.team_members` | row level security : enforced by PostgreSQL for every role |
| 8 | row level security turned on for `public.projects` | row level security : enforced by PostgreSQL for every role |
| 9 | row level security turned on for `public.tasks` | row level security : enforced by PostgreSQL for every role |
| 10 | row level security turned on for `public.comments` | row level security : enforced by PostgreSQL for every role |
| 11 | row level security turned on for `public.labels` | row level security : enforced by PostgreSQL for every role |
| 12 | row level security turned on for `public.task_labels` | row level security : enforced by PostgreSQL for every role |
| 13 | row level security turned on for `public.activity` | row level security : enforced by PostgreSQL for every role |
| 14 | row level security turned on for `public.public_posts` | row level security : enforced by PostgreSQL for every role |
| 15 | row level security turned on for `public.cron_heartbeat` | row level security : enforced by PostgreSQL for every role |
| 19 | function `public.uuid_or_null` | kept as SQL ; callable by /rest/v1/rpc |
| 28 | function `public.is_team_member` | kept as SQL ; callable by /rest/v1/rpc |
| 36 | function `public.team_role_of` | kept as SQL ; callable by /rest/v1/rpc |
| 43 | function `public.is_admin` | kept as SQL ; callable by /rest/v1/rpc |
| 49 | policy "Profiles are visible to signed-in users" (select) on `public.profiles` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 51 | policy "Users update their own profile" (update) on `public.profiles` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 57 | policy "Members see their teams" (select) on `public.teams` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 59 | policy "Signed-in users create teams" (insert) on `public.teams` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 61 | policy "Owners rename teams" (update) on `public.teams` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 65 | policy "Owners delete teams" (delete) on `public.teams` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 69 | policy "Members see the members of their teams" (select) on `public.team_members` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 71 | policy "Owners and admins add members" (insert) on `public.team_members` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 73 | policy "Owners remove members, members leave" (delete) on `public.team_members` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 78 | policy "Members see projects" (select) on `public.projects` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 80 | policy "Owners and admins manage projects" (all) on `public.projects` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 86 | policy "Members see tasks" (select) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 88 | policy "Members add tasks to their teams as themselves" (insert) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 91 | policy "Assignee, creator or team admin edits a task" (update) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 99 | policy "Team owners delete tasks" (delete) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 102 | policy "Archived tasks only for admins" (select) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 107 | policy "Members read the comments of tasks they see" (select) on `public.comments` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 110 | policy "Members comment as themselves" (insert) on `public.comments` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 113 | policy "Authors delete their comments" (delete) on `public.comments` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 117 | policy "Labels are readable" (select) on `public.labels` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 119 | policy "Admins manage labels" (all) on `public.labels` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 123 | policy "Members see the labels of tasks they see" (select) on `public.task_labels` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 125 | policy "Members label tasks they see" (insert) on `public.task_labels` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 127 | policy "Members unlabel tasks they see" (delete) on `public.task_labels` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 131 | policy "Members read the activity of their teams" (select) on `public.activity` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 135 | policy "Anyone reads published posts" (select) on `public.public_posts` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 137 | policy "Admins write posts" (all) on `public.public_posts` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |

## supabase/migrations/20260101000300_storage.sql

| Line | Object | Became |
|---:|---|---|
| 4 | buckets `avatars`, `attachments` | a bucket : served by /storage/v1 |
| 11 | policy "Anyone reads avatars" (select) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 13 | policy "Users upload into their own avatar folder" (insert) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 16 | policy "Users replace their own avatars" (update) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 20 | policy "Users delete their own avatars" (delete) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 25 | policy "Members read their team's files" (select) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 28 | policy "Members upload their team's files" (insert) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 31 | policy "Members move and replace their team's files" (update) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |
| 35 | policy "Team owners delete their team's files" (delete) on `storage.objects` | a policy of Storage : enforced by PostgreSQL on /storage/v1 |

## supabase/migrations/20260101000400_realtime.sql

| Line | Object | Became |
|---:|---|---|
| 3 | publication `supabase_realtime` : public.tasks, public.comments | realtime : the changes of these tables reach postgres_changes subscribers |
| 6 | change of `public.tasks` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 9 | policy "Members listen on their team channel" (select) on `realtime.messages` | a policy of Realtime : decides who joins and sends on private channels |
| 15 | policy "Members send on their team channel" (insert) on `realtime.messages` | a policy of Realtime : decides who joins and sends on private channels |
| 23 | function `public.announce_to_team` | kept as SQL ; callable by /rest/v1/rpc |

## supabase/migrations/20260101000500_cron_webhooks_vault.sql

| Line | Object | Became |
|---:|---|---|
| 3 | extension `pg_cron` | kept as SQL, applied in the order of the migrations |
| 4 | extension `pg_net` | kept as SQL, applied in the order of the migrations |
| 7 | cron job `teamboard-heartbeat` (* * * * *) | kept in PostgreSQL : pg_cron runs the job |
| 9 | cron job `teamboard-trim-activity` (0 3 * * *) | kept in PostgreSQL : pg_cron runs the job |
| 17 | function `public.notify_comment_webhook` | kept as SQL : the function a database webhook runs |
| 44 | trigger `comments_notify_webhook` on `public.comments` | a database webhook : kept as a trigger, pg_net calls its URL ([webhooks] mode = "database") |
| 48 | function `public.sample_secret_length` | kept as SQL ; callable by /rest/v1/rpc |
| 52 | `revoke execute on function public.sample_secret_length() from public, anon, auth…` | rights of the roles : the engine runs each request as its role |
| 53 | `grant execute on function public.sample_secret_length() to service_role` | rights of the roles : the engine runs each request as its role |

## supabase/migrations/20260101000600_auth_hook.sql

| Line | Object | Became |
|---:|---|---|
| 4 | function `public.custom_access_token_hook` | kept as SQL ; callable by /rest/v1/rpc |
| 17 | `grant usage on schema public to supabase_auth_admin` | rights of the roles : the engine runs each request as its role |
| 18 | `grant execute on function public.custom_access_token_hook to supabase_auth_admin` | rights of the roles : the engine runs each request as its role |
| 19 | `revoke execute on function public.custom_access_token_hook from authenticated, a…` | rights of the roles : the engine runs each request as its role |
| 20 | `grant select on table public.profiles to supabase_auth_admin` | rights of the roles : the engine runs each request as its role |
| 22 | policy "Auth reads roles for tokens" (select) on `public.profiles` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |

## supabase/migrations/20260101000700_test_support.sql

| Line | Object | Became |
|---:|---|---|
| 4 | function `public.seed_reference_data` | kept as SQL ; callable by /rest/v1/rpc |
| 18 | `revoke execute on function public.seed_reference_data() from public, anon, authe…` | rights of the roles : the engine runs each request as its role |
| 21 | function `public.reset_sample_data` | kept as SQL ; callable by /rest/v1/rpc |
| 34 | `revoke execute on function public.reset_sample_data() from public, anon, authent…` | rights of the roles : the engine runs each request as its role |
| 35 | `grant execute on function public.reset_sample_data() to service_role` | rights of the roles : the engine runs each request as its role |

## supabase/migrations/20260101000800_graphql_and_queues.sql

| Line | Object | Became |
|---:|---|---|
| 5 | extension `pg_graphql` | GraphQL : /graphql/v1 answers with pg_graphql, as the caller's role |
| 8 | extension `pgmq` | Queues : pgmq ; apps reach them through the functions of pgmq_public ([api] schemas exposes it) |
| 9 | `select pgmq …` | kept as SQL (select pgmq) |
| 13 | schema `pgmq_public` | kept as SQL, applied in the order of the migrations |
| 14 | `grant usage on schema pgmq_public to postgres, anon, authenticated, service_role` | rights of the roles : the engine runs each request as its role |
| 16 | function `pgmq_public.pop` | kept as SQL ; callable by /rest/v1/rpc |
| 19 | comment on a function | kept as SQL, applied in the order of the migrations |
| 21 | function `pgmq_public.send` | kept as SQL ; callable by /rest/v1/rpc |
| 24 | comment on a function | kept as SQL, applied in the order of the migrations |
| 26 | function `pgmq_public.send_batch` | kept as SQL ; callable by /rest/v1/rpc |
| 29 | comment on a function | kept as SQL, applied in the order of the migrations |
| 31 | function `pgmq_public.archive` | kept as SQL ; callable by /rest/v1/rpc |
| 34 | comment on a function | kept as SQL, applied in the order of the migrations |
| 36 | function `pgmq_public.delete` | kept as SQL ; callable by /rest/v1/rpc |
| 39 | comment on a function | kept as SQL, applied in the order of the migrations |
| 41 | function `pgmq_public.read` | kept as SQL ; callable by /rest/v1/rpc |
| 44 | comment on a function | kept as SQL, applied in the order of the migrations |
| 46 | `grant execute on function pgmq_public.pop(text), pgmq_public.send(text, jsonb, i…` | rights of the roles : the engine runs each request as its role |
| 51 | `do $$
declare
  found regprocedure;
begin
  -- Every form of the functions the wrappers call : their arguments change between the versions of pgmq.
  for found in select p.oid::regprocedure from pg_proc p
    where p.pronamespace = 'pgmq'::regnamespace and p.proname in ('pop', 'send', 'send_batch', 'archive', 'delete', 'read')
  loop
    execute format('grant execute on function %s to postgres, service_role, anon, authenticated', found);
  end loop;
end $$ …` | kept as SQL (do $$
declare
  found regprocedure;
begin
  -- Every form of the functions the wrappers call : their arguments change between the versions of pgmq.
  for found in select p.oid::regprocedure from pg_proc p
    where p.pronamespace = 'pgmq'::regnamespace and p.proname in ('pop', 'send', 'send_batch', 'archive', 'delete', 'read')
  loop
    execute format('grant execute on function %s to postgres, service_role, anon, authenticated', found);
  end loop;
end $$) |
| 63 | `grant all privileges on all tables in schema pgmq to postgres, service_role` | rights of the roles : the engine runs each request as its role |
| 64 | default privileges | rights of the roles : the engine runs each request as its role |
| 65 | `grant usage on schema pgmq to postgres, anon, authenticated, service_role` | rights of the roles : the engine runs each request as its role |
| 66 | `grant usage, select, update on all sequences in schema pgmq to anon, authenticat…` | rights of the roles : the engine runs each request as its role |
| 67 | default privileges | rights of the roles : the engine runs each request as its role |
| 70 | `grant select, insert, update, delete on table pgmq.q_task_jobs to authenticated` | rights of the roles : the engine runs each request as its role |
| 71 | `grant select, insert on table pgmq.a_task_jobs to authenticated` | rights of the roles : the engine runs each request as its role |
| 72 | row level security turned on for `pgmq.q_task_jobs` | row level security : enforced by PostgreSQL for every role |
| 73 | row level security turned on for `pgmq.a_task_jobs` | row level security : enforced by PostgreSQL for every role |
| 74 | policy "Members use the jobs" (all) on `pgmq.q_task_jobs` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 75 | policy "Members archive the jobs" (all) on `pgmq.a_task_jobs` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 78 | function `public.reset_sample_data` | kept as SQL ; callable by /rest/v1/rpc |

## supabase/migrations/20260101000900_aggregates_and_own_sms.sql

| Line | Object | Became |
|---:|---|---|
| 2 | setting `pgrst.db_aggregates_enabled` of the role `authenticator` | the setting pgrst.db_aggregates_enabled : read from the database by /rest/v1 |
| 3 | `notify pgrst …` | kept as SQL (notify pgrst) |
| 7 | table `public.sms_outbox` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 14 | row level security turned on for `public.sms_outbox` | row level security : enforced by PostgreSQL for every role |
| 16 | function `public.keep_sms` | kept as SQL ; callable by /rest/v1/rpc |
| 23 | `grant execute on function public.keep_sms(jsonb) to supabase_auth_admin` | rights of the roles : the engine runs each request as its role |
| 24 | `revoke execute on function public.keep_sms(jsonb) from public, anon, authenticat…` | rights of the roles : the engine runs each request as its role |

## supabase/migrations/20260101001000_settings_of_the_project.sql

| Line | Object | Became |
|---:|---|---|
| 7 | table `public.plans` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 14 | row level security turned on for `public.plans` | row level security : enforced by PostgreSQL for every role |
| 15 | policy "Anyone reads the plans" (select) on `public.plans` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 20 | table `public.feedback` | kept as SQL ; served by /rest/v1 (PostgREST's grammar) |
| 26 | row level security turned on for `public.feedback` | row level security : enforced by PostgreSQL for every role |
| 27 | policy "People read their own feedback" (select) on `public.feedback` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 29 | policy "People send feedback as themselves" (insert) on `public.feedback` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 32 | `grant select, insert, update, delete on public.plans, public.feedback to anon, a…` | rights of the roles : the engine runs each request as its role |
| 36 | `grant usage on schema reporting to teamboard_report` | rights of the roles : the engine runs each request as its role |
| 37 | `grant select on reporting.team_stats, public.tasks to teamboard_report` | rights of the roles : the engine runs each request as its role |
| 38 | policy "Reporting tools read every task" (select) on `public.tasks` | a policy : enforced by PostgreSQL ([policies] mode = "native"), as PostgREST does |
| 42 | function `public.project_setup` | kept as SQL ; callable by /rest/v1/rpc |
| 70 | `revoke execute on function public.project_setup() from public, anon, authenticat…` | rights of the roles : the engine runs each request as its role |
| 71 | `grant execute on function public.project_setup() to service_role` | rights of the roles : the engine runs each request as its role |
| 74 | function `public.reset_sample_data` | kept as SQL ; callable by /rest/v1/rpc |

## supabase/seed.sql

| Line | Object | Became |
|---:|---|---|
| 5 | `select public …` | kept as SQL (select public) |

## Files

| File | From | Done |
|---|---|---|
| `migrations/20260101000000_types_and_tables.sql` | supabase/migrations/20260101000000_types_and_tables.sql | unchanged |
| `migrations/20260101000100_functions_and_triggers.sql` | supabase/migrations/20260101000100_functions_and_triggers.sql | unchanged |
| `migrations/20260101000200_policies.sql` | supabase/migrations/20260101000200_policies.sql | unchanged |
| `migrations/20260101000300_storage.sql` | supabase/migrations/20260101000300_storage.sql | unchanged |
| `migrations/20260101000400_realtime.sql` | supabase/migrations/20260101000400_realtime.sql | unchanged |
| `migrations/20260101000500_cron_webhooks_vault.sql` | supabase/migrations/20260101000500_cron_webhooks_vault.sql | unchanged |
| `migrations/20260101000600_auth_hook.sql` | supabase/migrations/20260101000600_auth_hook.sql | unchanged |
| `migrations/20260101000700_test_support.sql` | supabase/migrations/20260101000700_test_support.sql | unchanged |
| `migrations/20260101000800_graphql_and_queues.sql` | supabase/migrations/20260101000800_graphql_and_queues.sql | unchanged |
| `migrations/20260101000900_aggregates_and_own_sms.sql` | supabase/migrations/20260101000900_aggregates_and_own_sms.sql | unchanged |
| `migrations/20260101001000_settings_of_the_project.sql` | supabase/migrations/20260101001000_settings_of_the_project.sql | unchanged |
| `src/instances/supabase/supabase.yaml` | supabase/config.jsonc | unchanged |
| `src/auth_providers/supabase/supabase.yaml` | supabase/config.jsonc | unchanged |
| `src/auth_providers/supabase/supabase.ts` | supabase/config.jsonc | unchanged |
| `src/groups/anon/anon.yaml` | the roles of Supabase | unchanged |
| `src/groups/authenticated/authenticated.yaml` | the roles of Supabase | unchanged |
| `src/groups/service_role/service_role.yaml` | the roles of Supabase | unchanged |
| `src/web_socket_events/supabaserealtimepublictasks/supabaserealtimepublictasks.yaml` | supabase/migrations (alter publication supabase_realtime) | unchanged |
| `src/web_socket_events/supabaserealtimepublictasks/supabaserealtimepublictasks.ts` | supabase/migrations (alter publication supabase_realtime) | unchanged |
| `src/web_socket_events/supabaserealtimepubliccomments/supabaserealtimepubliccomments.yaml` | supabase/migrations (alter publication supabase_realtime) | unchanged |
| `src/web_socket_events/supabaserealtimepubliccomments/supabaserealtimepubliccomments.ts` | supabase/migrations (alter publication supabase_realtime) | unchanged |
| `edge_functions/_shared/cors.ts` | supabase/functions/_shared/cors.ts | unchanged |
| `edge_functions/_shared/keys.ts` | supabase/functions/_shared/keys.ts | unchanged |
| `edge_functions/admin-report/index.ts` | supabase/functions/admin-report/index.ts | unchanged |
| `edge_functions/hello/index.ts` | supabase/functions/hello/index.ts | unchanged |
| `edge_functions/live/index.ts` | supabase/functions/live/index.ts | unchanged |
| `edge_functions/live/note.txt` | supabase/functions/live/note.txt | unchanged |
| `edge_functions/on-comment/index.ts` | supabase/functions/on-comment/index.ts | unchanged |
| `edge_functions/signed-webhook/index.ts` | supabase/functions/signed-webhook/index.ts | unchanged |
| `edge_functions/task-digest/index.ts` | supabase/functions/task-digest/index.ts | unchanged |
| `.gitignore` | api-maker | unchanged |
| `AGENTS.md` | api-maker | unchanged |
| `types/database.types.ts` | the database | written |
