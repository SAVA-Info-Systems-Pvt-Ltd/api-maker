-- What the settings of supabase/config.jsonc and the files beside it serve, read by the group settings of the suite
-- (tests/settings.test.ts) : the plans the files of supabase/seeds/ write, the feedback of people who sign in with another
-- service ([auth.third_party]), what the role of supabase/roles.sql reads, and what the settings wrote into the database.

-- The plans of TeamBoard : written by supabase/seeds/*.sql ([db.seed] sql_paths) when the database is made. The suite's
-- reset leaves them.
create table public.plans (
    id text primary key,
    name text not null,
    seats integer not null check (seats > 0),
    price_cents integer not null check (price_cents >= 0),
    recommended boolean not null default false
);
alter table public.plans enable row level security;
create policy "Anyone reads the plans" on public.plans for select to anon, authenticated using (true);

-- Feedback of the people of a customer's company directory. They sign in there, not with Supabase Auth : their tokens
-- come from another service ([auth.third_party.custom.directory] of config.jsonc), and their `sub` is no user of Auth
-- (auth.uid() is a uuid). The policies read auth.jwt() ->> 'sub', as Supabase's docs say for such tokens.
create table public.feedback (
    id bigint generated always as identity primary key,
    author text not null default (auth.jwt() ->> 'sub'),
    body text not null check (char_length(body) between 1 and 500),
    created_at timestamptz not null default now()
);
alter table public.feedback enable row level security;
create policy "People read their own feedback" on public.feedback
    for select to authenticated using (author = (select auth.jwt() ->> 'sub'));
create policy "People send feedback as themselves" on public.feedback
    for insert to authenticated with check (author = (select auth.jwt() ->> 'sub'));

grant select, insert, update, delete on public.plans, public.feedback to anon, authenticated, service_role;

-- The role of the reporting tools, made by supabase/roles.sql before the migrations : the stats of the teams, and the
-- tasks they count.
grant usage on schema reporting to teamboard_report;
grant select on reporting.team_stats, public.tasks to teamboard_report;
create policy "Reporting tools read every task" on public.tasks for select to teamboard_report using (true);

-- What the settings wrote into the database, for the service role : the secrets of Vault, with the SHA-256 of their values
-- ([db.vault]), the files of the seed with their hash ([db.seed]), and the roles of supabase/roles.sql.
create or replace function public.project_setup() returns jsonb
language plpgsql stable security definer set search_path = '' as $$
begin
    return jsonb_build_object(
        'vault', (
            select coalesce(jsonb_agg(jsonb_build_object(
                'name', name,
                'sha256', encode(sha256(convert_to(decrypted_secret, 'UTF8')), 'hex')
            ) order by name), '[]'::jsonb)
            from vault.decrypted_secrets
        ),
        'seeds', (
            select coalesce(jsonb_agg(jsonb_build_object('path', path, 'hash', hash) order by path), '[]'::jsonb)
            from supabase_migrations.seed_files
        ),
        'roles', (
            select coalesce(jsonb_agg(jsonb_build_object(
                'name', rolname,
                'login', rolcanlogin,
                'inherit', rolinherit,
                'reads_team_stats', has_table_privilege(oid, 'reporting.team_stats', 'select')
            ) order by rolname), '[]'::jsonb)
            from pg_catalog.pg_roles
            where rolname like 'teamboard\_%'
        )
    );
end;
$$;
revoke execute on function public.project_setup() from public, anon, authenticated;
grant execute on function public.project_setup() to service_role;

-- The reset of the suite empties the feedback too. The plans stay : the seed wrote them once.
create or replace function public.reset_sample_data() returns void
language plpgsql security definer set search_path = '' as $$
begin
    if coalesce((select auth.jwt()) ->> 'role', '') <> 'service_role' then
        raise exception 'The service role only' using errcode = '42501';
    end if;
    truncate table
        public.activity, public.comments, public.task_labels, public.tasks, public.projects,
        public.team_members, public.teams, public.cron_heartbeat, public.labels, public.public_posts,
        public.feedback
        restart identity cascade;
    perform pgmq.purge_queue('task_jobs');
    perform public.seed_reference_data();
end;
$$;
