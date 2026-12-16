-- Realtime : database changes of tasks and comments, private team channels, a broadcast from the database.

alter publication supabase_realtime add table public.tasks, public.comments;

-- Updates and deletes carry the whole old row.
alter table public.tasks replica identity full;

-- Private channels named team:<team id> : members only.
create policy "Members listen on their team channel" on realtime.messages
    for select to authenticated
    using (
        (select realtime.topic()) like 'team:%'
        and public.is_team_member(public.uuid_or_null(split_part((select realtime.topic()), ':', 2)))
    );
create policy "Members send on their team channel" on realtime.messages
    for insert to authenticated
    with check (
        (select realtime.topic()) like 'team:%'
        and public.is_team_member(public.uuid_or_null(split_part((select realtime.topic()), ':', 2)))
    );

-- RPC : a broadcast sent by the database to a private team channel.
create or replace function public.announce_to_team(p_team uuid, p_text text) returns void
language plpgsql security definer set search_path = '' as $$
begin
    if not public.is_team_member(p_team) then
        raise exception 'Only members announce to a team' using errcode = '42501';
    end if;
    perform realtime.send(
        jsonb_build_object('text', p_text, 'by', auth.uid()),
        'announcement',
        'team:' || p_team::text,
        true
    );
end;
$$;
