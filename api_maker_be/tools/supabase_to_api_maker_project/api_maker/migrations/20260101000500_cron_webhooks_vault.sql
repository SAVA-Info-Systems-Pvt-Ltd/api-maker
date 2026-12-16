-- pg_cron jobs, a database webhook through pg_net, and a Vault secret read by an RPC.

create extension if not exists pg_cron;
create extension if not exists pg_net with schema extensions;

-- Every minute : a heartbeat row (the slow test of the suite waits for one).
select cron.schedule('teamboard-heartbeat', '* * * * *', $$insert into public.cron_heartbeat default values$$);
-- Every night : old activity goes.
select cron.schedule(
    'teamboard-trim-activity',
    '0 3 * * *',
    $$delete from public.activity where created_at < now() - interval '90 days'$$
);

-- A database webhook : each new comment a user writes is sent to the on-comment Edge Function.
-- Its address and secret are in Vault (seed.sql writes them for a local run).
create or replace function public.notify_comment_webhook() returns trigger
language plpgsql security definer set search_path = '' as $$
declare
    base_url text;
    shared_secret text;
begin
    -- Comments written by the service role (imports, the suite's own data) send nothing.
    if coalesce((select auth.jwt()) ->> 'role', '') = 'service_role' then
        return new;
    end if;
    select decrypted_secret into base_url from vault.decrypted_secrets where name = 'project_url';
    select decrypted_secret into shared_secret from vault.decrypted_secrets where name = 'webhook_secret';
    if base_url is null then
        return new;
    end if;
    perform net.http_post(
        url := base_url || '/functions/v1/on-comment',
        headers := jsonb_build_object(
            'Content-Type', 'application/json',
            'x-webhook-secret', coalesce(shared_secret, '')
        ),
        body := jsonb_build_object('type', 'INSERT', 'table', 'comments', 'record', to_jsonb(new))
    );
    return new;
end;
$$;

create trigger comments_notify_webhook after insert on public.comments
    for each row execute function public.notify_comment_webhook();

-- RPC for the service role only : proves Vault works without showing the secret.
create or replace function public.sample_secret_length() returns integer
language sql stable security definer set search_path = '' as $$
    select length(decrypted_secret) from vault.decrypted_secrets where name = 'sample_api_key';
$$;
revoke execute on function public.sample_secret_length() from public, anon, authenticated;
grant execute on function public.sample_secret_length() to service_role;
