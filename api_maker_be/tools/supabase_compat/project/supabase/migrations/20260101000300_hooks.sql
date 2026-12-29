-- What the hooks of Auth were told : a story reads it (kit/people.mjs), and what each one answers. A person whose address starts with
-- « refused » is shut out by all of them.
create schema hooks;
grant usage on schema hooks to supabase_auth_admin;
create table hooks.heard (id bigint generated always as identity primary key, hook text not null, event jsonb not null);
grant select on hooks.heard to supabase_auth_admin;

create function hooks.hear(hook text, event jsonb) returns void language sql security definer set search_path = '' as
  $$ insert into hooks.heard (hook, event) values (hook, event) $$;

create function hooks.keep_sms(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
begin
  perform hooks.hear('send_sms', event);
  if event->'user'->>'phone' like '%666' then return '{"error": {"http_code": 422, "message": "no SMS to this number"}}'; end if;
  return '{}';
end $$;

create function hooks.keep_email(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
begin
  perform hooks.hear('send_email', event);
  if event->'user'->>'email' like 'unsent%' then return '{"error": {"http_code": 503, "message": "no mail to this address"}}'; end if;
  return '{}';
end $$;

create function hooks.before_user(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
begin
  perform hooks.hear('before_user_created', event);
  if event->'user'->>'email' like 'refused%' then return '{"error": {"http_code": 403, "message": "nobody of this name"}}'; end if;
  if event->'user'->>'email' like 'broken%' then raise exception 'the hook broke'; end if;
  return '{}';
end $$;

create function hooks.claims(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
declare
  claims jsonb := event->'claims';
begin
  perform hooks.hear('custom_access_token', event);
  if claims->>'email' like 'unclaimed%' then return '{"error": {"http_code": 403, "message": "no token for this person"}}'; end if;
  if claims->>'email' like 'lost%' then return jsonb_build_object('claims', claims - 'sub'); end if;
  if claims->>'email' like 'odd%' then return jsonb_build_object('claims', claims || '{"aal": "aal9"}'); end if;
  return jsonb_build_object('claims', jsonb_set(claims, '{level}', '"gold"') - 'user_metadata' || jsonb_build_object('user_metadata', claims->'user_metadata' || '{"hook": true}'));
end $$;

create function hooks.password_attempt(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
declare
  tries int;
  whose text := event->>'user_id';
begin
  perform hooks.hear('password_verification_attempt', event);
  select count(*) into tries from hooks.heard h where h.hook = 'password_verification_attempt' and h.event->>'user_id' = whose and not (h.event->>'valid')::boolean;
  if tries > 2 then return '{"decision": "reject", "message": "too many tries", "should_logout_user": true}'; end if;
  return '{"decision": "continue"}';
end $$;

create function hooks.factor_attempt(event jsonb) returns jsonb language plpgsql set search_path = '' as $$
declare
  tries int;
  whose text := event->>'user_id';
begin
  perform hooks.hear('mfa_verification_attempt', event);
  select count(*) into tries from hooks.heard h where h.hook = 'mfa_verification_attempt' and h.event->>'user_id' = whose and not (h.event->>'valid')::boolean;
  if tries > 1 then return '{"decision": "reject"}'; end if;
  return '{"decision": "continue"}';
end $$;

-- (Auth calls them, and nobody else.)
revoke execute on all functions in schema hooks from public, anon, authenticated;
grant execute on all functions in schema hooks to supabase_auth_admin;
