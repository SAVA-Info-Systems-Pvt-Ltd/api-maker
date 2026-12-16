-- Triggers and the functions the app calls through RPC.

-- updated_at follows every change.
create or replace function public.set_updated_at() returns trigger
language plpgsql as $$
begin
    new.updated_at := now();
    return new;
end;
$$;

create trigger profiles_set_updated_at before update on public.profiles
    for each row execute function public.set_updated_at();
create trigger tasks_set_updated_at before update on public.tasks
    for each row execute function public.set_updated_at();

-- A profile for every new user (email, phone or anonymous).
create or replace function public.handle_new_user() returns trigger
language plpgsql security definer set search_path = '' as $$
begin
    insert into public.profiles (id, username, full_name, avatar_url)
    values (
        new.id,
        new.raw_user_meta_data ->> 'username',
        new.raw_user_meta_data ->> 'full_name',
        new.raw_user_meta_data ->> 'avatar_url'
    );
    return new;
end;
$$;

create trigger on_auth_user_created after insert on auth.users
    for each row execute function public.handle_new_user();

-- Every change of a task is written to activity (security definer : members may not write it themselves).
create or replace function public.log_task_activity() returns trigger
language plpgsql security definer set search_path = '' as $$
declare
    changed public.tasks;
begin
    if tg_op = 'DELETE' then
        changed := old;
    else
        changed := new;
    end if;
    insert into public.activity (team_id, actor_id, kind, details)
    values (
        changed.team_id,
        auth.uid(),
        'task_' || lower(tg_op),
        jsonb_build_object('task_id', changed.id, 'title', changed.title)
    );
    return null;
end;
$$;

create trigger tasks_log_activity after insert or update or delete on public.tasks
    for each row execute function public.log_task_activity();

-- RPC : make a team and become its owner. security definer : it writes team_members for the caller.
create or replace function public.create_team(team_name text) returns uuid
language plpgsql security definer set search_path = '' as $$
declare
    new_id uuid;
begin
    if auth.uid() is null then
        raise exception 'Sign in first' using errcode = '42501';
    end if;
    insert into public.teams (name, slug, created_by)
    values (team_name, lower(regexp_replace(trim(team_name), '[^a-zA-Z0-9]+', '-', 'g')), auth.uid())
    returning id into new_id;
    insert into public.team_members (team_id, user_id, role) values (new_id, auth.uid(), 'owner');
    return new_id;
end;
$$;

-- RPC : full-text search. security invoker : the caller sees only the tasks its policies allow.
create or replace function public.search_tasks(query text) returns setof public.tasks
language sql stable as $$
    select * from public.tasks where search @@ websearch_to_tsquery('english', query);
$$;

-- RPC : a JSON result.
create or replace function public.task_stats(p_team uuid) returns json
language sql stable as $$
    select json_build_object(
        'total', (select count(*) from public.tasks where team_id = p_team),
        'done', (select count(*) from public.tasks where team_id = p_team and status = 'done'),
        'open', (select count(*) from public.tasks where team_id = p_team and status <> 'done')
    );
$$;

-- RPC : a scalar with a default argument.
create or replace function public.add_numbers(a integer, b integer default 1) returns integer
language sql immutable as $$
    select a + b;
$$;

-- RPC : an error with a code and a hint.
create or replace function public.fail_on_purpose() returns void
language plpgsql as $$
begin
    raise exception 'This function always fails' using errcode = 'P0001', hint = 'Call another function';
end;
$$;
