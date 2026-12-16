-- Aggregate functions in the `select` of /rest/v1 (count(), sum(), avg()…) : off on Supabase until a project turns them on.
alter role authenticator set pgrst.db_aggregates_enabled = 'true';
notify pgrst, 'reload config';

-- The codes of Auth by SMS, with a provider of the app's own : the hook send_sms (auth.hook.send_sms of config.jsonc). A
-- real app calls its provider there, from an Edge Function. Here the code is kept in a table, where the suite reads it.
create table public.sms_outbox (
    id bigint generated always as identity primary key,
    phone text not null,
    code text not null,
    sent_at timestamptz not null default now()
);
-- No policy : the secret key alone reads it.
alter table public.sms_outbox enable row level security;

create or replace function public.keep_sms(event jsonb) returns jsonb
language plpgsql security definer set search_path = '' as $$
begin
    insert into public.sms_outbox (phone, code) values (event -> 'sms' ->> 'phone', event -> 'sms' ->> 'otp');
    return '{}'::jsonb;
end;
$$;
grant execute on function public.keep_sms(jsonb) to supabase_auth_admin;
revoke execute on function public.keep_sms(jsonb) from public, anon, authenticated;
