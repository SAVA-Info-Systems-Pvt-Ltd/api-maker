import type { TeamBoardClient } from '../client'
import type { Database } from '../database.types'

type TaskInsert = Database['public']['Tables']['tasks']['Insert']
type TaskUpdate = Database['public']['Tables']['tasks']['Update']

/** The board : tasks with their project, assignee and labels. */
export function board(db: TeamBoardClient) {
    return db
        .from('tasks')
        .select('id, title, status, priority, project:projects(name), assignee:profiles!tasks_assignee_id_fkey(username), labels(name)')
        .order('id')
}

export function openTasks(db: TeamBoardClient) {
    return db.from('tasks').select('id, title, status').neq('status', 'done').order('priority').order('id')
}

export function createTask(db: TeamBoardClient, task: TaskInsert) {
    return db.from('tasks').insert(task).select('id, title, status, created_by').single()
}

export function updateTask(db: TeamBoardClient, id: number, change: TaskUpdate) {
    return db.from('tasks').update(change).eq('id', id).select('id, title, status, team_id')
}

export function deleteTask(db: TeamBoardClient, id: number) {
    return db.from('tasks').delete().eq('id', id).select('id, title')
}

/** Full-text search through the RPC (the caller's policies apply inside it). */
export function searchTasks(db: TeamBoardClient, query: string) {
    return db.rpc('search_tasks', { query }).select('title').order('title')
}

export function comment(db: TeamBoardClient, taskId: number, authorId: string, body: string) {
    return db.from('comments').insert({ task_id: taskId, author_id: authorId, body }).select('id, body').single()
}

/** The view, which applies the policies of tasks to its reader. */
export function overview(db: TeamBoardClient) {
    return db.from('task_overview').select('*').order('id')
}
