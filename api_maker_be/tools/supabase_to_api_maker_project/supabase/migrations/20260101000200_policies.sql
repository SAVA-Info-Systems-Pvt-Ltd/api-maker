-- Row Level Security : who sees and changes which rows.
-- The forms real projects use : own rows, membership through security definer helpers, a JWT claim, a restrictive
-- policy, anon reads, INSERT WITH CHECK, UPDATE USING + WITH CHECK, and a subquery on a table that has policies.

alter table public.profiles enable row level security;
alter table public.teams enable row level security;
alter table public.team_members enable row level security;
alter table public.projects enable row level security;
alter table public.tasks enable row level security;
alter table public.comments enable row level security;
alter table public.labels enable row level security;
alter table public.task_labels enable row level security;
alter table public.activity enable row level security;
alter table public.public_posts enable row level security;
alter table public.cron_heartbeat enable row level security;

-- Helpers. security definer : they read team_members without its own policies (no recursion).

create or replace function public.uuid_or_null(value text) returns uuid
language plpgsql immutable as $$
begin
    return value::uuid;
exception when invalid_text_representation then
    return null;
end;
$$;

create or replace function public.is_team_member(p_team uuid) returns boolean
language sql stable security definer set search_path = '' as $$
    select exists (
        select 1 from public.team_members m
        where m.team_id = p_team and m.user_id = (select auth.uid())
    );
$$;

create or replace function public.team_role_of(p_team uuid) returns public.team_role
language sql stable security definer set search_path = '' as $$
    select m.role from public.team_members m
    where m.team_id = p_team and m.user_id = (select auth.uid());
$$;

-- The claim the custom access token hook adds (migration 20260101000600).
create or replace function public.is_admin() returns boolean
language sql stable set search_path = '' as $$
    select coalesce((select auth.jwt()) ->> 'user_role', '') = 'admin';
$$;

-- profiles
create policy "Profiles are visible to signed-in users" on public.profiles
    for select to authenticated using (true);
create policy "Users update their own profile" on public.profiles
    for update to authenticated
    using ((select auth.uid()) = id)
    with check ((select auth.uid()) = id);

-- teams
create policy "Members see their teams" on public.teams
    for select to authenticated using (public.is_team_member(id) or public.is_admin());
create policy "Signed-in users create teams" on public.teams
    for insert to authenticated with check (created_by = (select auth.uid()));
create policy "Owners rename teams" on public.teams
    for update to authenticated
    using (public.team_role_of(id) = 'owner')
    with check (public.team_role_of(id) = 'owner');
create policy "Owners delete teams" on public.teams
    for delete to authenticated using (public.team_role_of(id) = 'owner');

-- team_members
create policy "Members see the members of their teams" on public.team_members
    for select to authenticated using (public.is_team_member(team_id) or public.is_admin());
create policy "Owners and admins add members" on public.team_members
    for insert to authenticated with check (public.team_role_of(team_id) in ('owner', 'admin'));
create policy "Owners remove members, members leave" on public.team_members
    for delete to authenticated
    using (public.team_role_of(team_id) = 'owner' or user_id = (select auth.uid()));

-- projects : FOR ALL, one policy for every command.
create policy "Members see projects" on public.projects
    for select to authenticated using (public.is_team_member(team_id) or public.is_admin());
create policy "Owners and admins manage projects" on public.projects
    for all to authenticated
    using (public.team_role_of(team_id) in ('owner', 'admin'))
    with check (public.team_role_of(team_id) in ('owner', 'admin'));

-- tasks
create policy "Members see tasks" on public.tasks
    for select to authenticated using (public.is_team_member(team_id) or public.is_admin());
create policy "Members add tasks to their teams as themselves" on public.tasks
    for insert to authenticated
    with check (created_by = (select auth.uid()) and public.is_team_member(team_id));
create policy "Assignee, creator or team admin edits a task" on public.tasks
    for update to authenticated
    using (
        assignee_id = (select auth.uid())
        or created_by = (select auth.uid())
        or public.team_role_of(team_id) in ('owner', 'admin')
    )
    with check (public.is_team_member(team_id));
create policy "Team owners delete tasks" on public.tasks
    for delete to authenticated using (public.team_role_of(team_id) = 'owner');
-- Restrictive : AND-ed with the permissive ones above.
create policy "Archived tasks only for admins" on public.tasks
    as restrictive for select to authenticated
    using (archived = false or public.is_admin());

-- comments : the subquery reads tasks, whose own policies apply to it.
create policy "Members read the comments of tasks they see" on public.comments
    for select to authenticated
    using (exists (select 1 from public.tasks t where t.id = task_id));
create policy "Members comment as themselves" on public.comments
    for insert to authenticated
    with check (author_id = (select auth.uid()) and exists (select 1 from public.tasks t where t.id = task_id));
create policy "Authors delete their comments" on public.comments
    for delete to authenticated using (author_id = (select auth.uid()));

-- labels : everybody reads, admins write.
create policy "Labels are readable" on public.labels
    for select to anon, authenticated using (true);
create policy "Admins manage labels" on public.labels
    for all to authenticated using (public.is_admin()) with check (public.is_admin());

-- task_labels
create policy "Members see the labels of tasks they see" on public.task_labels
    for select to authenticated using (exists (select 1 from public.tasks t where t.id = task_id));
create policy "Members label tasks they see" on public.task_labels
    for insert to authenticated with check (exists (select 1 from public.tasks t where t.id = task_id));
create policy "Members unlabel tasks they see" on public.task_labels
    for delete to authenticated using (exists (select 1 from public.tasks t where t.id = task_id));

-- activity : read by members ; written by triggers and the service role only.
create policy "Members read the activity of their teams" on public.activity
    for select to authenticated using (public.is_team_member(team_id));

-- public_posts : anyone reads what is published, admins write.
create policy "Anyone reads published posts" on public.public_posts
    for select to anon, authenticated using (published);
create policy "Admins write posts" on public.public_posts
    for all to authenticated using (public.is_admin()) with check (public.is_admin());

-- cron_heartbeat : no policy. Only the service role (and pg_cron) reach it.
