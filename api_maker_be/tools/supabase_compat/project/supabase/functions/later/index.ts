// Answers, and goes on (`EdgeRuntime.waitUntil`) : asked by the story `functions`.
Deno.serve((request) => {
  const line = new URL(request.url).searchParams.get('line')
  const key = Deno.env.get('SUPABASE_SERVICE_ROLE_KEY')!
  const work = async () => {
    await new Promise((next) => setTimeout(next, 300))
    const got = await fetch(`${Deno.env.get('SUPABASE_URL')}/rest/v1/rpc/later`, { method: 'POST', headers: { apikey: key, authorization: `Bearer ${key}`, 'content-type': 'application/json' }, body: JSON.stringify({ line }) })
    await got.body?.cancel()
  }
  EdgeRuntime.waitUntil(work())
  return Response.json({ answered: true }, { status: 202 })
})
