-- TeamBoard : teams, projects, tasks, comments, labels, files and live updates.
-- Types, tables, indexes, views and the grants the Data API needs.

create type public.team_role as enum ('owner', 'admin', 'member');
create type public.task_status as enum ('todo', 'doing', 'done');

-- One row per user, made by a trigger on auth.users (next migration).
create table public.profiles (
    id uuid primary key references auth.users (id) on delete cascade,
    username text unique check (username is null or username ~ '^[a-z0-9_]{3,30}$'),
    full_name text,
    avatar_url text,
    role text not null default 'member' check (role in ('member', 'admin')),
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
comment on table public.profiles is 'One row per user. role = admin gives the user_role claim admin (custom access token hook).';

create table public.teams (
    id uuid primary key default gen_random_uuid(),
    name text not null check (char_length(name) between 2 and 60),
    slug text not null unique,
    created_by uuid not null default auth.uid() references public.profiles (id) on delete cascade,
    created_at timestamptz not null default now()
);

create table public.team_members (
    team_id uuid not null references public.teams (id) on delete cascade,
    user_id uuid not null references public.profiles (id) on delete cascade,
    role public.team_role not null default 'member',
    joined_at timestamptz not null default now(),
    primary key (team_id, user_id)
);
create index team_members_user_idx on public.team_members (user_id);

create table public.projects (
    id bigint generated always as identity primary key,
    team_id uuid not null references public.teams (id) on delete cascade,
    name text not null,
    archived boolean not null default false,
    created_at timestamptz not null default now()
);
create index projects_team_idx on public.projects (team_id);

create table public.tasks (
    id bigint generated always as identity primary key,
    project_id bigint not null references public.projects (id) on delete cascade,
    team_id uuid not null references public.teams (id) on delete cascade,
    title text not null,
    description text,
    status public.task_status not null default 'todo',
    priority smallint not null default 2 check (priority between 1 and 5),
    tags text[] not null default '{}',
    estimate int4range,
    metadata jsonb not null default '{}'::jsonb,
    due_on date,
    assignee_id uuid references public.profiles (id) on delete set null,
    created_by uuid not null default auth.uid() references public.profiles (id) on delete cascade,
    archived boolean not null default false,
    search tsvector generated always as (
        to_tsvector('english', coalesce(title, '') || ' ' || coalesce(description, ''))
    ) stored,
    created_at timestamptz not null default now(),
    updated_at timestamptz not null default now()
);
create index tasks_team_idx on public.tasks (team_id);
create index tasks_project_idx on public.tasks (project_id);
create index tasks_search_idx on public.tasks using gin (search);
create index tasks_tags_idx on public.tasks using gin (tags);

create table public.comments (
    id bigint generated always as identity primary key,
    task_id bigint not null references public.tasks (id) on delete cascade,
    author_id uuid not null default auth.uid() references public.profiles (id) on delete cascade,
    body text not null check (char_length(body) > 0),
    created_at timestamptz not null default now()
);
create index comments_task_idx on public.comments (task_id);

create table public.labels (
    id smallint generated always as identity primary key,
    name text not null unique,
    color text not null check (color ~ '^#[0-9a-fA-F]{6}$')
);

-- Many-to-many : tasks <-> labels.
create table public.task_labels (
    task_id bigint not null references public.tasks (id) on delete cascade,
    label_id smallint not null references public.labels (id) on delete cascade,
    primary key (task_id, label_id)
);

-- Written by triggers and by the on-comment function. team_id has no foreign key : rows outlive their team.
create table public.activity (
    id bigint generated always as identity primary key,
    team_id uuid,
    actor_id uuid,
    kind text not null,
    details jsonb not null default '{}'::jsonb,
    created_at timestamptz not null default now()
);
create index activity_team_idx on public.activity (team_id);

create table public.public_posts (
    id bigint generated always as identity primary key,
    title text not null,
    body text not null,
    published boolean not null default false,
    created_at timestamptz not null default now()
);

-- Written every minute by pg_cron (migration 20260101000500).
create table public.cron_heartbeat (
    id bigint generated always as identity primary key,
    beat_at timestamptz not null default now()
);

-- A view read through the Data API. security_invoker : the policies of tasks apply to the reader.
create view public.task_overview with (security_invoker = true) as
    select t.id, t.title, t.status, t.priority, p.name as project_name, t.team_id
    from public.tasks t
    join public.projects p on p.id = t.project_id;

-- A second exposed schema (api.schemas of config.jsonc), read with supabase.schema('reporting').
create schema reporting;
create view reporting.team_stats with (security_invoker = true) as
    select team_id,
           count(*)::int as task_count,
           (count(*) filter (where status = 'done'))::int as done_count
    from public.tasks
    group by team_id;

-- The Data API's roles. Policies (migration 20260101000200) decide the rows.
grant usage on schema public to anon, authenticated, service_role;
grant select, insert, update, delete on all tables in schema public to anon, authenticated, service_role;
grant usage, select on all sequences in schema public to anon, authenticated, service_role;
grant usage on schema reporting to anon, authenticated, service_role;
grant select on all tables in schema reporting to authenticated, service_role;
