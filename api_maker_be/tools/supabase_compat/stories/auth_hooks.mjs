// The hooks of Auth, all of them on : what each one is told, and what its answer does (project/supabase/migrations/…_hooks.sql).
import { Auth, PASSWORD as PW, totp } from '../kit/people.mjs'

export const settings = Object.fromEntries([
  ...[['send_email', 'keep_email'], ['before_user_created', 'before_user'], ['custom_access_token', 'claims'], ['password_verification_attempt', 'password_attempt'], ['mfa_verification_attempt', 'factor_attempt']].flatMap(([hook, name]) => [[`auth.hook.${hook}.enabled`, true], [`auth.hook.${hook}.uri`, `pg-functions://postgres/hooks/${name}`]]),
  ['auth.email.enable_confirmations', true],
])
const wait = (time) => new Promise((next) => setTimeout(next, time))

export default async function hooks(side) {
  const auth = new Auth(side), ask = auth.ask.bind(auth), mail = (name) => auth.mail(name), people = auth.people, S = 'service'
  const HOOKS = ['before_user_created', 'send_email', 'send_sms', 'custom_access_token', 'password_verification_attempt', 'mfa_verification_attempt']
  /** What every hook was told of the steps before. */
  const told = async (about) => { for (const hook of HOOKS) await auth.heard(`${about} : ${hook}`, hook) }
  /** The hash of the last mail, which the hook was given. */
  const hashOf = async (name) => side.sql(`select event->'email_data'->>'token_hash' from hooks.heard where hook = 'send_email' and event->'user'->>'email' = '${mail(name)}' order by id desc limit 1`)
  const codeOf = async (name) => side.sql(`select event->'email_data'->>'token' from hooks.heard where hook = 'send_email' and event->'user'->>'email' = '${mail(name)}' order by id desc limit 1`)
  const enter = async (step, name) => (people[name] = await ask(step, 'POST', '/token?grant_type=password', { email: mail(name), password: PW }))
  // (The first token of a new process of Supabase's Auth tells its hook a list as `aud` ; every later one a text.)
  await ask(null, 'POST', '/admin/users', { email: mail('zoe'), password: PW, email_confirm: true }, S); await enter(null, 'zoe'); for (const hook of HOOKS) await auth.heard(null, hook)

  // ───────────── a sign-up, and who is refused
  await ask('sign up', 'POST', '/signup?redirect_to=http://localhost:3000/in', { email: mail('ann'), password: PW, data: { name: 'Ann' } }); people.ann = await ask('its code', 'POST', '/verify', { type: 'signup', email: mail('ann'), token: await codeOf('ann') }); await told('a sign-up')
  await ask('sign up, refused', 'POST', '/signup', { email: mail('refused'), password: PW }); await ask('a code, refused', 'POST', '/otp', { email: mail('refused') }); await ask('invited, refused', 'POST', '/invite', { email: mail('refused') }, S); await ask('a link, refused', 'POST', '/admin/generate_link', { type: 'signup', email: mail('refused'), password: PW }, S); await ask('made by the server, never asked', 'POST', '/admin/users', { email: mail('refused'), password: PW }, S)
  await ask('sign up, the hook broke', 'POST', '/signup', { email: mail('broken'), password: PW }); await ask('sign up, the mail does not go', 'POST', '/signup', { email: mail('unsent'), password: PW }); await ask('sign up once more', 'POST', '/signup', { email: mail('unsent'), password: PW }); await ask('a guest', 'POST', '/signup', { data: { a: 1 } }); await told('who is refused')

  // ───────────── tokens
  await ask('the server makes some', 'POST', '/admin/users', { email: mail('unclaimed'), password: PW, email_confirm: true }, S); await enter('no token for them', 'unclaimed'); side.note('they have no session', await side.sql(`select count(*) from auth.sessions s join auth.users u on u.id = s.user_id where u.email = '${mail('unclaimed')}'`))
  for (const name of ['odd']) { await ask(null, 'POST', '/admin/users', { email: mail(name), password: PW, email_confirm: true }, S); await enter(`claims which are none, ${name}`, name) }
  await enter('sign in', 'ann'); const fresh = await ask('refresh', 'POST', '/token?grant_type=refresh_token', { refresh_token: people.ann.refresh_token }); await ask('who it is', 'GET', '/user', undefined, fresh.access_token); await told('tokens')

  // ───────────── a wrong password
  for (let time = 1; time <= 4; time++) await ask(`a wrong password, ${time}`, 'POST', '/token?grant_type=password', { email: mail('ann'), password: 'wrong' })
  await enter('the right one then', 'ann'); await ask('nobody\'s password', 'POST', '/token?grant_type=password', { email: mail('nobody'), password: PW }); await ask('the session of before', 'GET', '/user', undefined, fresh.access_token); await told('a wrong password')
  await side.sql(`delete from hooks.heard where hook = 'password_verification_attempt' and event->>'user_id' = '${people.ann?.user?.id ?? fresh.user?.id}'`)

  // ───────────── mails
  await enter('sign in again', 'ann'); await ask('a code', 'POST', '/otp?redirect_to=http://localhost:3000/a', { email: mail('ann') }); await ask('its hash', 'POST', '/verify', { type: 'email', token_hash: await hashOf('ann') }); await wait(1100)
  await ask('recover', 'POST', '/recover', { email: mail('ann') }); await ask('invite', 'POST', '/invite', { email: mail('bob'), data: { by: 'Ann' } }, S); await ask('reauthenticate', 'GET', '/reauthenticate', undefined, 'ann'); await told('mails')
  await ask('another address', 'PUT', '/user', { email: mail('anna') }, 'ann'); await told('another address'); await ask('another password', 'PUT', '/user', { password: 'Second-Passw0rd!' }, 'ann'); await told('another password')
  await ask('a phone', 'PUT', '/user', { phone: `1999${side.number.slice(-7)}` }, 'ann'); await ask('a phone which gets no SMS', 'PUT', '/user', { phone: '15551239666' }, 'ann'); await ask('sign up by a phone which gets no SMS', 'POST', '/signup', { phone: '15551238666', password: PW }); await told('phones')

  // ───────────── a wrong code of a factor
  const factor = await ask('a factor', 'POST', '/factors', { factor_type: 'totp', friendly_name: 'App' }, 'ann'), challenge = await ask(null, 'POST', `/factors/${factor.id}/challenge`, {}, 'ann')
  const back = await ask('it is verified', 'POST', `/factors/${factor.id}/verify`, { challenge_id: challenge.id, code: totp(factor.totp?.secret ?? 'AAAA') }, 'ann'); if (back.access_token) people.ann = back
  await told('a factor')
  const next = await ask(null, 'POST', `/factors/${factor.id}/challenge`, {}, 'ann')
  for (let time = 1; time <= 3; time++) await ask(`a wrong code, ${time}`, 'POST', `/factors/${factor.id}/verify`, { challenge_id: next.id, code: '000000' }, 'ann')
  await ask('the session after it', 'GET', '/user', undefined, 'ann'); await told('a wrong code'); await auth.log('the log')

  // ───────────── claims without a user, which one side refuses
  await ask(null, 'POST', '/admin/users', { email: mail('lost'), password: PW, email_confirm: true }, S); await enter('claims without a user', 'lost')
}
