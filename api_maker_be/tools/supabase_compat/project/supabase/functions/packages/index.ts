// Packages from everywhere : asked by the story `functions_packages`.
import 'jsr:@supabase/functions-js@2/edge-runtime.d.ts'
import { encodeBase64 } from 'jsr:@std/encoding@1/base64'
import { Hono } from 'npm:hono@4'
import { cors } from 'npm:hono@4/cors'
import { z } from 'npm:zod@3'
import { join } from 'https://deno.land/std@0.224.0/path/mod.ts'
import { customAlphabet } from 'https://esm.sh/nanoid@5.0.7'

const app = new Hono().basePath('/packages')
app.use('*', cors({ origin: 'https://a.test' }))
app.get('/', (c) => c.json({ hono: true, base64: encodeBase64('a?>'), path: join('a', '..', 'b'), id: customAlphabet('a', 5)() }))
app.post('/checked', async (c) => {
  const read = z.object({ name: z.string().min(2), age: z.number().int() }).safeParse(await c.req.json())
  return read.success ? c.json(read.data, 201) : c.json(read.error.issues.map(({ path, code }) => [path.join('.'), code]), 422)
})
app.get('/item/:id', (c) => c.text(`item ${c.req.param('id')} ${c.req.query('of')}`))
app.notFound((c) => c.text('nobody here', 404))
Deno.serve(app.fetch)
