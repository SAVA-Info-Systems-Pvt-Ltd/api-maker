-- Storage : a public bucket for avatars, a private one for the files of a team.
-- Paths : avatars/<user id>/<file>, attachments/<team id>/<file or folders>.

insert into storage.buckets (id, name, public, file_size_limit, allowed_mime_types)
values
    ('avatars', 'avatars', true, 1048576, array['image/png', 'image/jpeg', 'image/webp']),
    ('attachments', 'attachments', false, 5242880, null)
on conflict (id) do nothing;

-- avatars
create policy "Anyone reads avatars" on storage.objects
    for select to anon, authenticated using (bucket_id = 'avatars');
create policy "Users upload into their own avatar folder" on storage.objects
    for insert to authenticated
    with check (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text);
create policy "Users replace their own avatars" on storage.objects
    for update to authenticated
    using (bucket_id = 'avatars' and owner_id = (select auth.uid())::text)
    with check (bucket_id = 'avatars' and (storage.foldername(name))[1] = (select auth.uid())::text);
create policy "Users delete their own avatars" on storage.objects
    for delete to authenticated
    using (bucket_id = 'avatars' and owner_id = (select auth.uid())::text);

-- attachments : the first folder is the team.
create policy "Members read their team's files" on storage.objects
    for select to authenticated
    using (bucket_id = 'attachments' and public.is_team_member(public.uuid_or_null((storage.foldername(name))[1])));
create policy "Members upload their team's files" on storage.objects
    for insert to authenticated
    with check (bucket_id = 'attachments' and public.is_team_member(public.uuid_or_null((storage.foldername(name))[1])));
create policy "Members move and replace their team's files" on storage.objects
    for update to authenticated
    using (bucket_id = 'attachments' and public.is_team_member(public.uuid_or_null((storage.foldername(name))[1])))
    with check (bucket_id = 'attachments' and public.is_team_member(public.uuid_or_null((storage.foldername(name))[1])));
create policy "Team owners delete their team's files" on storage.objects
    for delete to authenticated
    using (bucket_id = 'attachments' and public.team_role_of(public.uuid_or_null((storage.foldername(name))[1])) = 'owner');
