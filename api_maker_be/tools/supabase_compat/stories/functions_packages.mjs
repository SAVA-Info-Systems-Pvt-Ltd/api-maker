// Edge Functions whose packages come from npm, jsr and other addresses, as the ones of real apps do. It needs the Internet : the
// packages are fetched at the first call.
import { Auth } from '../kit/people.mjs'

export const internet = true

export default async function packages(side) {
  const run = side.run, F = '/functions/v1'
  const ask = async (step, method, path, { as = null, headers = {}, body } = {}) => {
    const got = await side.ask(null, method, `${F}${path}`, { as, headers, body })
    side.note(step, { status: got.status, body: got.text, type: got.headers.get('content-type'), by: got.headers.get('x-by') }); return got
  }
  await ask('packages from everywhere', 'GET', '/packages'); await ask('a route with a name', 'GET', '/packages/item/7?of=9'); await ask('no route', 'GET', '/packages/nothing')
  await ask('what is sent is checked', 'POST', '/packages/checked', { body: { name: 'Ann', age: 7 } }); await ask('and refused', 'POST', '/packages/checked', { body: { name: 'A', age: 'x' } })
  await ask('Express', 'GET', '/express/hello/Ann'); await ask('Express, sent JSON', 'POST', '/express', { body: { a: [1] } }); await ask('Express, no route', 'GET', '/express/nothing')
  const auth = new Auth(side); await auth.signUp('ann'); await ask('the database, by its own protocol and by supabase-js', 'POST', `/database?line=${run}`, { as: auth.people.ann.access_token }); await ask('and for nobody', 'POST', `/database?line=${run}-2`)
}
