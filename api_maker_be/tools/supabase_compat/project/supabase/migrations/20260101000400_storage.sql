-- Who may do what in Storage : everybody in a folder of their own (`own-…`), and everybody reads the shared buckets (`shared-…`).
create policy "own folder, read" on storage.objects for select to authenticated using (bucket_id like 'own-%' and (storage.foldername(name))[1] = (select auth.uid()::text));
create policy "own folder, write" on storage.objects for insert to authenticated with check (bucket_id like 'own-%' and (storage.foldername(name))[1] = (select auth.uid()::text));
create policy "own folder, change" on storage.objects for update to authenticated using (bucket_id like 'own-%' and owner_id = (select auth.uid()::text)) with check (bucket_id like 'own-%' and (storage.foldername(name))[1] = (select auth.uid()::text));
create policy "own folder, remove" on storage.objects for delete to authenticated using (bucket_id like 'own-%' and owner_id = (select auth.uid()::text));
create policy "shared, read" on storage.objects for select to anon, authenticated using (bucket_id like 'shared-%');
create policy "own buckets are seen" on storage.buckets for select to authenticated using (name like 'own-%');

-- What Storage tells the database of a request : a policy which everybody passes keeps it (buckets `told-…`).
create function hooks.told() returns boolean language plpgsql security definer set search_path = '' as $$
declare
  headers jsonb := nullif(current_setting('request.headers', true), '')::jsonb;
  claims jsonb := nullif(current_setting('request.jwt.claims', true), '')::jsonb;
begin
  insert into hooks.heard (hook, event) values ('storage', jsonb_build_object(
    'operation', current_setting('storage.operation', true), 'method', current_setting('request.method', true), 'path', current_setting('request.path', true),
    'role', current_setting('role', true), 'role of the claims', current_setting('request.jwt.claim.role', true), 'user', current_setting('request.jwt.claim.sub', true), 'claims', claims - 'iat' - 'exp',
    'a token', current_setting('request.jwt', true) like 'eyJ%', 'mine', headers->>'x-mine', 'headers', jsonb_build_array(headers ? 'authorization', headers ? 'x-forwarded-for', headers ? 'x-forwarded-path', headers ? 'x-forwarded-host', headers ? 'content-type')));
  return true;
end $$;
grant usage on schema hooks to authenticated;
grant execute on function hooks.told() to authenticated;
create policy "told, read" on storage.objects for select to authenticated using (bucket_id like 'told-%' and hooks.told());
create policy "told, write" on storage.objects for insert to authenticated with check (bucket_id like 'told-%' and hooks.told());
create policy "told, change" on storage.objects for update to authenticated using (bucket_id like 'told-%' and hooks.told());
create policy "told, remove" on storage.objects for delete to authenticated using (bucket_id like 'told-%' and hooks.told());
create policy "told, buckets" on storage.buckets for select to authenticated using (name like 'told-%' and hooks.told());

-- And one which lets pass what says of itself what the story expects (buckets `strict-…`).
create table hooks.expected (line text);
create function hooks.is_expected() returns boolean language sql stable security definer set search_path = '' as $$
  select exists (select 1 from hooks.expected where line = concat_ws(' ', current_setting('storage.operation', true), current_setting('request.method', true), current_setting('request.path', true)))
$$;
grant execute on function hooks.is_expected() to authenticated;
create policy "strict" on storage.objects for all to authenticated using (bucket_id like 'strict-%' and hooks.is_expected()) with check (bucket_id like 'strict-%' and hooks.is_expected());
