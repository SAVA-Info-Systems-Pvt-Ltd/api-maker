-- GraphQL and Queues, as a Supabase project turns them on.
--
-- GraphQL : pg_graphql is off in a new Supabase project. Turned on, /graphql/v1 answers on the tables of public, as the
-- caller's role : the policies of the tables decide what each one reads and writes.
create extension if not exists pg_graphql;

-- Queues : pgmq, and a queue for the jobs of the tasks (a mail to send, a thumbnail to make).
create extension if not exists pgmq;
select pgmq.create('task_jobs');

-- The functions supabase-js calls (supabase.schema('pgmq_public').rpc(...)) : the SQL Supabase's dashboard runs when
-- the queues are exposed to the API. config.jsonc exposes the schema pgmq_public.
create schema if not exists pgmq_public;
grant usage on schema pgmq_public to postgres, anon, authenticated, service_role;

create or replace function pgmq_public.pop(queue_name text)
  returns setof pgmq.message_record language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.pop(queue_name := queue_name); end; $$;
comment on function pgmq_public.pop(queue_name text) is 'Retrieves and locks the next message from the specified queue.';

create or replace function pgmq_public.send(queue_name text, message jsonb, sleep_seconds integer default 0)
  returns setof bigint language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.send(queue_name := queue_name, msg := message, delay := sleep_seconds); end; $$;
comment on function pgmq_public.send(queue_name text, message jsonb, sleep_seconds integer) is 'Sends a message to the specified queue, optionally delaying its availability by a number of seconds.';

create or replace function pgmq_public.send_batch(queue_name text, messages jsonb[], sleep_seconds integer default 0)
  returns setof bigint language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.send_batch(queue_name := queue_name, msgs := messages, delay := sleep_seconds); end; $$;
comment on function pgmq_public.send_batch(queue_name text, messages jsonb[], sleep_seconds integer) is 'Sends a batch of messages to the specified queue, optionally delaying their availability by a number of seconds.';

create or replace function pgmq_public.archive(queue_name text, message_id bigint)
  returns boolean language plpgsql set search_path = ''
as $$ begin return pgmq.archive(queue_name := queue_name, msg_id := message_id); end; $$;
comment on function pgmq_public.archive(queue_name text, message_id bigint) is 'Archives a message by moving it from the queue to a permanent archive.';

create or replace function pgmq_public.delete(queue_name text, message_id bigint)
  returns boolean language plpgsql set search_path = ''
as $$ begin return pgmq.delete(queue_name := queue_name, msg_id := message_id); end; $$;
comment on function pgmq_public.delete(queue_name text, message_id bigint) is 'Permanently deletes a message from the specified queue.';

create or replace function pgmq_public.read(queue_name text, sleep_seconds integer, n integer)
  returns setof pgmq.message_record language plpgsql set search_path = ''
as $$ begin return query select * from pgmq.read(queue_name := queue_name, vt := sleep_seconds, qty := n); end; $$;
comment on function pgmq_public.read(queue_name text, sleep_seconds integer, n integer) is 'Reads up to "n" messages from the specified queue with an optional "sleep_seconds" (visibility timeout).';

grant execute on function pgmq_public.pop(text), pgmq_public.send(text, jsonb, integer),
  pgmq_public.send_batch(text, jsonb[], integer), pgmq_public.archive(text, bigint),
  pgmq_public.delete(text, bigint), pgmq_public.read(text, integer, integer)
  to postgres, service_role, anon, authenticated;

do $$
declare
  found regprocedure;
begin
  -- Every form of the functions the wrappers call : their arguments change between the versions of pgmq.
  for found in select p.oid::regprocedure from pg_proc p
    where p.pronamespace = 'pgmq'::regnamespace and p.proname in ('pop', 'send', 'send_batch', 'archive', 'delete', 'read')
  loop
    execute format('grant execute on function %s to postgres, service_role, anon, authenticated', found);
  end loop;
end $$;

grant all privileges on all tables in schema pgmq to postgres, service_role;
alter default privileges in schema pgmq grant all privileges on tables to postgres, service_role;
grant usage on schema pgmq to postgres, anon, authenticated, service_role;
grant usage, select, update on all sequences in schema pgmq to anon, authenticated, service_role;
alter default privileges in schema pgmq grant usage, select, update on sequences to anon, authenticated, service_role;

-- Members send and read the jobs : grants, and row level security with a policy, as for any table.
grant select, insert, update, delete on table pgmq.q_task_jobs to authenticated;
grant select, insert on table pgmq.a_task_jobs to authenticated;
alter table pgmq.q_task_jobs enable row level security;
alter table pgmq.a_task_jobs enable row level security;
create policy "Members use the jobs" on pgmq.q_task_jobs for all to authenticated using (true) with check (true);
create policy "Members archive the jobs" on pgmq.a_task_jobs for all to authenticated using (true) with check (true);

-- The reset of the suite empties the queue too (its ids go on : the suite never records them).
create or replace function public.reset_sample_data() returns void
language plpgsql security definer set search_path = '' as $$
begin
    if coalesce((select auth.jwt()) ->> 'role', '') <> 'service_role' then
        raise exception 'The service role only' using errcode = '42501';
    end if;
    truncate table
        public.activity, public.comments, public.task_labels, public.tasks, public.projects,
        public.team_members, public.teams, public.cron_heartbeat, public.labels, public.public_posts
        restart identity cascade;
    perform pgmq.purge_queue('task_jobs');
    perform public.seed_reference_data();
end;
$$;
