// What a function sees of a request, and each kind of answer : asked by the story `functions`.
Deno.serve(async (request: Request) => {
  const url = new URL(request.url)
  const kind = url.searchParams.get('kind')
  if (request.method === 'OPTIONS') return new Response('ok', { headers: { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'authorization, x-client-info, apikey, content-type' } })
  if (kind === 'text') return new Response('just text')
  if (kind === 'bytes') return new Response(new Uint8Array([0, 1, 254, 255]), { headers: { 'content-type': 'application/octet-stream' } })
  if (kind === 'nothing') return new Response(null, { status: 204 })
  if (kind === 'moved') return new Response(null, { status: 302, headers: { location: 'http://localhost:3000/there' } })
  if (kind === 'teapot') return Response.json({ tea: true }, { status: 418, headers: { 'x-tea': 'green' } })
  if (kind === 'throws') throw new Error('it failed')
  if (kind === 'form') { const form = await request.formData(); return Response.json([...form].map(([name, value]) => [name, typeof value === 'string' ? value : `${value.name} ${value.type} ${value.size}`])) }
  if (kind === 'events') {
    const lines = ['data: one\n\n', 'data: two\n\n']
    return new Response(new ReadableStream({ async start(to) { for (const line of lines) { to.enqueue(new TextEncoder().encode(line)); await new Promise((next) => setTimeout(next, 20)) } to.close() } }), { headers: { 'content-type': 'text/event-stream' } })
  }
  if (kind === 'html') return new Response('<b>a page</b>', { headers: { 'content-type': 'text/html' } })
  if (kind === 'cookies') { const headers = new Headers({ 'content-type': 'text/plain' }); headers.append('set-cookie', 'a=1; Path=/'); headers.append('set-cookie', 'b=2; HttpOnly'); return new Response('two cookies', { headers }) }
  if (kind === 'packed') return new Response(new Blob(['packed '.repeat(200)]).stream().pipeThrough(new CompressionStream('gzip')), { headers: { 'content-type': 'text/plain', 'content-encoding': 'gzip' } })
  if (kind === 'long') return new Response('long '.repeat(2000), { headers: { 'cache-control': 'public, max-age=60', etag: '"x"' } })
  if (kind === 'headers-odd') return new Response('odd', { headers: { 'x-odd': 'a, b;c="d"', server: 'mine', 'access-control-allow-origin': 'https://a.test', vary: 'origin' } })
  if (kind === 'letters') return new Response('letters', { headers: { 'x-name': 'J\u00fcrgen', 'x-seen': request.headers.get('x-name') ?? 'nothing' } })
  if (kind === 'typed') return new Response('typed', { headers: { 'content-type': url.searchParams.get('as') ?? '' } })
  if (kind === 'none') return undefined as unknown as Response
  if (kind === 'rejects') { void Promise.reject(new Error('nobody waits for it')); await new Promise((next) => setTimeout(next, 20)); return new Response('still here') }
  if (kind === 'hash') { const bytes = new Uint8Array(await request.arrayBuffer()); return Response.json({ size: bytes.length, hash: [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map((byte) => byte.toString(16).padStart(2, '0')).join('') }) }
  if (kind === 'headers') return Response.json(Object.fromEntries([...request.headers].map(([name, value]) => [name, name === 'host' ? 'its host' : value]).sort()))
  if (kind === 'query') return Response.json({ query: url.search })
  if (kind === 'named') return Response.json({ slug: Deno.env.get('SUPABASE_FUNCTION_SLUG') ?? null, region: typeof Deno.env.get('SB_REGION'), execution: /^[0-9a-f-]{36}$/.test(Deno.env.get('SB_EXECUTION_ID') ?? ''), deployment: typeof Deno.env.get('DENO_DEPLOYMENT_ID') })
  if (kind === 'environment') return Response.json(Object.keys(Deno.env.toObject()).filter((name) => /^(SUPABASE|SB|DENO)_/.test(name)).sort())
  return Response.json({ method: request.method, path: url.pathname, query: url.search, type: request.headers.get('content-type'), probe: request.headers.get('x-probe'), body: request.body ? await request.text() : null })
})
