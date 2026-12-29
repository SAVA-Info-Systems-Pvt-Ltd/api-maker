// Somebody who was made on Supabase, whose rows were moved (kit/moved.json) : everything they sign in with is still good.
import { moved, give } from '../kit/moved.mjs'
import { Auth, PASSWORD as PW, totp } from '../kit/people.mjs'

export default async function auth_moved(side) {
  const auth = new Auth(side), ask = auth.ask.bind(auth), people = auth.people, one = moved(), W = { rpId: 'localhost', rpOrigins: ['http://localhost:3000'] }
  await give(side, one)
  await ask('as the server sees them', 'GET', `/admin/users/${one.id}`, undefined, 'service')
  people.open = await ask('the session which was open', 'POST', '/token?grant_type=refresh_token', { refresh_token: one.refresh_token }); await ask('its user', 'GET', '/user', undefined, 'open')
  await ask('a token from before that one', 'POST', '/token?grant_type=refresh_token', { refresh_token: one.old_refresh_token })
  await ask('a link which was sent before the move', 'GET', `/verify?token=${one.link}&type=recovery&redirect_to=http://localhost:3000/reset`)
  await ask('a wrong password', 'POST', '/token?grant_type=password', { email: one.email, password: 'wrong' }); people.low = await ask('the password', 'POST', '/token?grant_type=password', { email: one.email, password: PW })
  { const got = await ask(null, 'POST', '/passkeys/authentication/options', {}); await ask('the passkey', 'POST', '/passkeys/authentication/verify', { challenge_id: got.challenge_id, credential: one.passkey.sign(got.options.challenge, { handle: one.id }) }); await ask('its passkeys', 'GET', '/passkeys', undefined, 'open') }
  { const got = await ask('the security key is asked', 'POST', `/factors/${one.factor}/challenge`, { webauthn: W }, 'low'), signed = one.securityKey.sign(got.webauthn?.credential_options?.publicKey?.challenge); await ask('the security key', 'POST', `/factors/${one.factor}/verify`, { challenge_id: got.id, webauthn: { type: 'request', ...W, credential_response: signed } }, 'low') }
  people.low = await ask(null, 'POST', '/token?grant_type=password', { email: one.email, password: PW }); { const got = await ask(null, 'POST', `/factors/${one.app.id}/challenge`, {}, 'low'); await ask('the app', 'POST', `/factors/${one.app.id}/verify`, { challenge_id: got.id, code: totp(one.app.secret) }, 'low') }
  people.low = await ask(null, 'POST', '/token?grant_type=password', { email: one.email, password: PW }); people.back = await ask('a code to come back with', 'POST', '/factors/recovery-codes/verify', { code: one.codes[0] }, 'low'); await ask('the codes which are left', 'GET', '/factors/recovery-codes', undefined, 'back')
  await ask('another password', 'PUT', '/user', { password: 'Moved-Passw0rd!' }, 'back'); await ask('the other password signs in', 'POST', '/token?grant_type=password', { email: one.email, password: 'Moved-Passw0rd!' })
  await side.sql(`delete from auth.users where id = '${one.id}'`, 'supabase_admin')
}
