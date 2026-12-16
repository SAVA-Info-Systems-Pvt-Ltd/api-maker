import type { TeamBoardClient } from '../client'
import type { Database } from '../database.types'

type TeamRole = Database['public']['Enums']['team_role']

/** The teams the caller sees, with their members. */
export function listTeams(db: TeamBoardClient) {
    return db.from('teams').select('name, slug, team_members(user_id, role)').order('name')
}

/** A new team, the caller its owner (RPC, security definer). */
export function createTeam(db: TeamBoardClient, name: string) {
    return db.rpc('create_team', { team_name: name })
}

export function addMember(db: TeamBoardClient, teamId: string, userId: string, role: TeamRole = 'member') {
    return db.from('team_members').insert({ team_id: teamId, user_id: userId, role }).select('role').single()
}

export function leaveTeam(db: TeamBoardClient, teamId: string, userId: string) {
    return db.from('team_members').delete().eq('team_id', teamId).eq('user_id', userId).select('role')
}

/** Counts of a team's tasks (RPC returning JSON). */
export function teamStats(db: TeamBoardClient, teamId: string) {
    return db.rpc('task_stats', { p_team: teamId })
}

/** A message to everybody listening on the team's private channel, sent by the database. */
export function announce(db: TeamBoardClient, teamId: string, text: string) {
    return db.rpc('announce_to_team', { p_team: teamId, p_text: text })
}
