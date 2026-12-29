// Asks the database, by its own protocol and by supabase-js : asked by the story `functions_packages`.
import { createClient } from 'jsr:@supabase/supabase-js@2'
import postgres from 'npm:postgres@3.4.5'

const sql = postgres(Deno.env.get('SUPABASE_DB_URL')!, { prepare: false, max: 1 })
const admin = createClient(Deno.env.get('SUPABASE_URL')!, Deno.env.get('SUPABASE_SERVICE_ROLE_KEY')!)

Deno.serve(async (request) => {
  const line = new URL(request.url).searchParams.get('line')!
  await sql`insert into hooks.later (line) values (${line})`
  const { error } = await admin.rpc('later', { line })
  const [{ count }] = await sql`select count(*)::int from hooks.later where line = ${line}`
  const asked = createClient(Deno.env.get('SUPABASE_URL')!, Deno.env.get('SUPABASE_ANON_KEY')!, { global: { headers: { Authorization: request.headers.get('authorization') ?? '' } } })
  const { data: { user } } = await asked.auth.getUser((request.headers.get('authorization') ?? '').replace('Bearer ', ''))
  return Response.json({ count, error: error?.message ?? null, user: user?.email ?? null })
})
