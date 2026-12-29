-- Where a function says that it went on after its answer (`later`).
create table hooks.later (line text, at timestamptz default clock_timestamp());
create function public.later(line text) returns void language sql security definer set search_path = '' as $$ insert into hooks.later (line) values (line) $$;
revoke execute on function public.later(text) from public, anon, authenticated;
grant execute on function public.later(text) to service_role;
