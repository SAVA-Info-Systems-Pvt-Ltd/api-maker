// A person who was made on Supabase and moved with their rows : `node kit/moved.mjs` makes them on Supabase's side (supabase.sh up) and
// writes what its Auth kept of them to kit/moved.json, with the keys only they have. The story auth_moved gives each side these rows.
import { createPrivateKey } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { Authenticator } from './authenticator.mjs'
import { Auth, PASSWORD, totp } from './people.mjs'

const FILE = new URL('moved.json', import.meta.url)
/** The tables which hold a person, and the columns the database makes by itself. */
const TABLES = [['users', 'id', ['confirmed_at']], ['identities', 'user_id', ['email']], ['sessions', 'user_id'], ['refresh_tokens', 'user_id', ['id']], ['mfa_factors', 'user_id'], ['webauthn_credentials', 'user_id'], ['mfa_recovery_code_sets', 'user_id'], ['one_time_tokens', 'user_id']]
const OF_OTHERS = { mfa_amr_claims: 'session_id in (select id from auth.sessions where user_id =', mfa_recovery_codes: 'mfa_recovery_code_set_id in (select id from auth.mfa_recovery_code_sets where user_id =' }

/** What the file holds : the rows by their table, and what the person has. An authenticator is one again. */
export function moved() {
  const said = JSON.parse(readFileSync(FILE, 'utf8'))
  const alive = ({ key, id, ...rest }) => { const one = new Authenticator(); return Object.assign(one, rest, { id: Buffer.from(id, 'base64url'), aaguid: Buffer.alloc(16), key: createPrivateKey({ key, format: 'jwk' }) }) }
  return { ...said, passkey: alive(said.passkey), securityKey: alive(said.securityKey) }
}

/** Gives a side the rows of the person ; the ones of an earlier run go. */
export async function give(side, { id, rows }) {
  await side.sql(`delete from auth.users where id = '${id}'`, 'supabase_admin')
  for (const [table, list] of Object.entries(rows)) {
    const names = Object.keys(list[0] ?? {}).map((name) => `"${name}"`).join(', ')
    if (names) await side.sql(`insert into auth.${table} (${names}) select ${names} from json_populate_recordset(null::auth.${table}, $rows$${JSON.stringify(list)}$rows$)`, 'supabase_admin')
  }
  // (What was made in the last minutes there is as fresh here.)
  await side.sql(`update auth.users set recovery_sent_at = now() where id = '${id}'; update auth.sessions set refreshed_at = now(), updated_at = now() where user_id = '${id}'`, 'supabase_admin')
}

if (process.argv[1]?.endsWith('kit/moved.mjs')) {
  const { Side } = await import('../side.mjs')
  const side = new Side('supabase', `r${Date.now().toString(36)}`), auth = new Auth(side), ask = auth.ask.bind(auth), people = auth.people, W = { rpId: 'localhost', rpOrigins: ['http://localhost:3000'] }
  const email = 'moved@example.com'; await side.sql(`delete from auth.users where email = '${email}'`)
  people.one = await ask(null, 'POST', '/signup', { email, password: PASSWORD, data: { name: 'Mo Ved', full_name: 'Mo Ved' } }); const id = people.one.user.id
  const passkey = new Authenticator(), key = new Authenticator({ synced: false })
  const made = await ask(null, 'POST', '/passkeys/registration/options', {}, 'one'); await ask(null, 'POST', '/passkeys/registration/verify', { challenge_id: made.challenge_id, credential: passkey.register(made.options.challenge) }, 'one')
  const factor = await ask(null, 'POST', '/factors', { factor_type: 'webauthn', friendly_name: 'Key' }, 'one'), opened = await ask(null, 'POST', `/factors/${factor.id}/challenge`, { webauthn: W }, 'one')
  people.one = await ask(null, 'POST', `/factors/${factor.id}/verify`, { challenge_id: opened.id, webauthn: { type: 'create', ...W, credential_response: key.register(opened.webauthn.credential_options.publicKey.challenge) } }, 'one')
  const app = await ask(null, 'POST', '/factors', { factor_type: 'totp', friendly_name: 'App' }, 'one'), asked = await ask(null, 'POST', `/factors/${app.id}/challenge`, {}, 'one')
  people.one = await ask(null, 'POST', `/factors/${app.id}/verify`, { challenge_id: asked.id, code: totp(app.totp.secret) }, 'one')
  const { codes } = await ask(null, 'POST', '/factors/recovery-codes', {}, 'one'), first = people.one.refresh_token; people.one = await ask(null, 'POST', '/token?grant_type=refresh_token', { refresh_token: first })
  await ask(null, 'POST', '/recover?redirect_to=http://localhost:3000/reset', { email }); const link = await auth.letter(null, email)
  const rows = {}, read = async (table, where, made = []) => { rows[table] = JSON.parse(await side.sql(`select coalesce(json_agg(to_jsonb(t) ${made.map((name) => `- '${name}'`).join(' ')}), '[]') from auth.${table} t where ${where}`)) }
  for (const [table, column, own] of TABLES) await read(table, `${column}::text = '${id}'`, own)
  for (const [table, where] of Object.entries(OF_OTHERS)) await read(table, `${where} '${id}')`)
  await side.sql(`delete from auth.users where id = '${id}'`); side.close()
  const kept = (one) => ({ id: one.id.toString('base64url'), count: one.count, synced: one.synced, verifies: one.verifies, key: one.key.export({ format: 'jwk' }) })
  writeFileSync(FILE, `${JSON.stringify({ id, email, refresh_token: people.one.refresh_token, old_refresh_token: first, app: { id: app.id, secret: app.totp.secret }, factor: factor.id, codes, link: link.hash, passkey: kept(passkey), securityKey: kept(key), rows }, null, 1)}\n`)
  console.log(Object.entries(rows).map(([table, list]) => `${table} ${list.length}`).join(', '))
}
