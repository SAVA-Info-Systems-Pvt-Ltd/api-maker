-- For the conformance suite only : the reference rows, and a reset the suite calls before each test file.
-- Both are ordinary functions to the importer : they stay in PostgreSQL.

create or replace function public.seed_reference_data() returns void
language plpgsql security definer set search_path = '' as $$
begin
    insert into public.labels (name, color) values
        ('bug', '#d73a4a'),
        ('feature', '#0e8a16'),
        ('docs', '#0075ca'),
        ('urgent', '#b60205');
    insert into public.public_posts (title, body, published) values
        ('Welcome to TeamBoard', 'Teams, projects and tasks in one place.', true),
        ('Roadmap draft', 'Not ready yet.', false),
        ('Release notes 1.0', 'The first release.', true);
end;
$$;
revoke execute on function public.seed_reference_data() from public, anon, authenticated;

-- The service role only. Empties the app's tables (ids start at 1 again) and writes the reference rows again.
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
    perform public.seed_reference_data();
end;
$$;
revoke execute on function public.reset_sample_data() from public, anon, authenticated;
grant execute on function public.reset_sample_data() to service_role;
