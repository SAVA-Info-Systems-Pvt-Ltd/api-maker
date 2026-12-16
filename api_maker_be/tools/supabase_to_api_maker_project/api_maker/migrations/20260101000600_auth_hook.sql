-- Custom access token hook (auth.hook.custom_access_token of config.jsonc) : every token gets user_role from profiles.
-- Policies read it through public.is_admin().

create or replace function public.custom_access_token_hook(event jsonb) returns jsonb
language plpgsql stable as $$
declare
    claims jsonb;
    found_role text;
begin
    select p.role into found_role from public.profiles p where p.id = (event ->> 'user_id')::uuid;
    claims := event -> 'claims';
    claims := jsonb_set(claims, '{user_role}', to_jsonb(coalesce(found_role, 'member')));
    return jsonb_set(event, '{claims}', claims);
end;
$$;

grant usage on schema public to supabase_auth_admin;
grant execute on function public.custom_access_token_hook to supabase_auth_admin;
revoke execute on function public.custom_access_token_hook from authenticated, anon, public;
grant select on table public.profiles to supabase_auth_admin;

create policy "Auth reads roles for tokens" on public.profiles
    as permissive for select to supabase_auth_admin using (true);
