// The secret key only, checked by @supabase/server (verify_jwt is false in config.jsonc).
// export default { fetch } form ; supabaseAdmin bypasses the policies.
import { withSupabase } from 'npm:@supabase/server@1'

export default {
    fetch: withSupabase({ auth: 'secret' }, async (_req, ctx) => {
        const count = async (table: string): Promise<number> => {
            const { count, error } = await ctx.supabaseAdmin.from(table).select('*', { count: 'exact', head: true })
            if (error) throw error
            return count ?? 0
        }
        const { data, error } = await ctx.supabaseAdmin.auth.admin.listUsers({ page: 1, perPage: 1000 })
        if (error) throw error
        return Response.json({
            authMode: ctx.authMode,
            teams: await count('teams'),
            tasks: await count('tasks'),
            comments: await count('comments'),
            users: data.users.length,
        })
    }),
}
