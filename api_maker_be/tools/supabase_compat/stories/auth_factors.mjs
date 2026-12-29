// What a person signs in with beside a password : passkeys, a security key, a phone, codes to come back with.
import { Authenticator } from '../kit/authenticator.mjs'
import { Auth, PASSWORD as PW, totp } from '../kit/people.mjs'

const NOBODY = '11111111-1111-4111-8111-111111111111', PAGE = 'http://localhost:3000', EVIL = 'http://evil.test'
const wait = (time) => new Promise((next) => setTimeout(next, time))

export default async function factors(side) {
  const auth = new Auth(side), ask = auth.ask.bind(auth), mail = (name) => auth.mail(name), people = auth.people, S = 'service'
  const each = async (about, method, path, cases, as) => { for (const [name, body] of cases) await ask(`${about}, ${name}`, method, path, body, as) }
  for (const name of ['ann', 'bob', 'eve', 'fay', 'gus']) await auth.signUp(name)
  const id = (name) => people[name].user.id

  // ───────────── passkeys : one is made
  const O = '/passkeys/registration/options', V = '/passkeys/registration/verify', LO = '/passkeys/authentication/options', LV = '/passkeys/authentication/verify'
  const one = new Authenticator({ aaguid: Buffer.from('fbfc3007154e4ecc8c0b6e020557d7bd', 'hex') }), two = new Authenticator({ synced: false })
  /** A challenge, answered. */
  const make = async (step, credential, as = 'ann') => { const got = await ask(null, 'POST', O, {}, as); return ask(step, 'POST', V, { challenge_id: got.challenge_id, credential: credential(got.options?.challenge) }, as) }
  await ask('options without a user', 'POST', O, {}); const first = await ask('options', 'POST', O, {}, 'ann'); await ask('options, no body', 'POST', O, undefined, 'ann')
  await each('verify', 'POST', V, [['no body', undefined], ['no challenge', { credential: {} }], ['no credential', { challenge_id: first.challenge_id }], ['odd challenge', { challenge_id: 'x', credential: {} }], ['challenge of nobody', { challenge_id: NOBODY, credential: one.register(first.options.challenge) }], ['empty credential', { challenge_id: first.challenge_id, credential: {} }], ['the challenge once more', { challenge_id: first.challenge_id, credential: one.register(first.options.challenge) }]], 'ann')
  await make('for another page', (challenge) => one.register(challenge, { origin: EVIL })); await make('of another challenge', () => one.register(first.options.challenge))
  { const got = await ask(null, 'POST', O, {}, 'ann'); await ask('the challenge of somebody else', 'POST', V, { challenge_id: got.challenge_id, credential: one.register(got.options.challenge) }, 'bob') }
  { const got = await ask(null, 'POST', O, {}, 'ann'); await side.sql(`update auth.webauthn_challenges set expires_at = now() - interval '1 second' where id = '${got.challenge_id}'`); await ask('a challenge which is over', 'POST', V, { challenge_id: got.challenge_id, credential: one.register(got.options.challenge) }, 'ann') }
  const made = await make('a passkey', (challenge) => one.register(challenge)); await ask('options with one', 'POST', O, {}, 'ann')
  const other = await make('another passkey', (challenge) => two.register(challenge))
  await ask('listed', 'GET', '/passkeys', undefined, 'ann'); await ask('listed, of another', 'GET', '/passkeys', undefined, 'bob'); await ask('listed, of nobody', 'GET', '/passkeys')
  await ask('listed by the server', 'GET', `/admin/users/${id('ann')}/passkeys`, undefined, S); await ask('listed by the server, nobody', 'GET', `/admin/users/${NOBODY}/passkeys`, undefined, S); await ask('listed by the server, no id', 'GET', '/admin/users/x/passkeys', undefined, S); await ask('listed by a user as the server', 'GET', `/admin/users/${id('ann')}/passkeys`, undefined, 'ann')
  await each('renamed', 'PATCH', `/passkeys/${made.id}`, [['', { friendly_name: 'My phone' }], ['empty', { friendly_name: '' }], ['too long', { friendly_name: 'n'.repeat(121) }], ['long', { friendly_name: 'é'.repeat(120) }], ['no body', undefined], ['no text', { friendly_name: 5 }]], 'ann')
  await ask('renamed, no id', 'PATCH', '/passkeys/x', { friendly_name: 'a' }, 'ann'); await ask('renamed, nobody\'s', 'PATCH', `/passkeys/${NOBODY}`, { friendly_name: 'a' }, 'ann'); await ask('renamed by another', 'PATCH', `/passkeys/${made.id}`, { friendly_name: 'a' }, 'bob')

  // ───────────── passkeys : one signs in
  const enter = async (step, credential) => { const got = await ask(null, 'POST', LO, {}); return ask(step, 'POST', LV, { challenge_id: got.challenge_id, credential: credential(got.options.challenge) }) }
  const handle = id('ann')
  await ask('sign-in options', 'POST', LO, {}); await each('sign-in', 'POST', LV, [['no body', undefined], ['no challenge', { credential: {} }], ['no credential', { challenge_id: NOBODY }], ['a challenge of nobody', { challenge_id: NOBODY, credential: one.sign(first.options.challenge, { handle }) }]])
  await enter('sign-in from another page', (challenge) => one.sign(challenge, { origin: EVIL, handle })); await enter('sign-in without saying who', (challenge) => one.sign(challenge)); await enter('sign-in as another', (challenge) => one.sign(challenge, { handle: id('bob') })); await enter('sign-in with a wrong signature', (challenge) => one.sign(challenge, { handle, spoil: true })); await enter('sign-in of a stranger', (challenge) => new Authenticator().sign(challenge, { handle }))
  await enter('signed in', (challenge) => one.sign(challenge, { handle })); await enter('signed in, the counter of before', (challenge) => one.sign(challenge, { handle, still: true })); await enter('signed in, the other one', (challenge) => two.sign(challenge, { handle }))
  await ask(null, 'PUT', `/admin/users/${id('ann')}`, { ban_duration: '1h' }, S); await enter('sign-in of somebody shut out', (challenge) => one.sign(challenge, { handle })); await ask(null, 'PUT', `/admin/users/${id('ann')}`, { ban_duration: 'none' }, S)
  await ask('listed when used', 'GET', '/passkeys', undefined, 'ann')
  await ask('removed by another', 'DELETE', `/passkeys/${other.id}`, undefined, 'bob'); await ask('removed', 'DELETE', `/passkeys/${other.id}`, undefined, 'ann'); await ask('removed again', 'DELETE', `/passkeys/${other.id}`, undefined, 'ann'); await ask('removed, no id', 'DELETE', '/passkeys/x', undefined, 'ann')
  await ask('removed by the server, no id', 'DELETE', `/admin/users/${id('ann')}/passkeys/x`, undefined, S); await ask('removed by the server, of another', 'DELETE', `/admin/users/${id('bob')}/passkeys/${made.id}`, undefined, S); await ask('removed by the server', 'DELETE', `/admin/users/${id('ann')}/passkeys/${made.id}`, undefined, S); await ask('listed when all are gone', 'GET', '/passkeys', undefined, 'ann')
  { const guest = (people.guest = await ask(null, 'POST', '/signup', {})); await ask('options of a guest', 'POST', O, {}, 'guest'); await ask('passkeys of a guest', 'GET', '/passkeys', undefined, 'guest'); void guest }
  for (const [method, path] of [['GET', O], ['PUT', '/passkeys'], ['POST', `/passkeys/${made.id}`], ['GET', '/passkeys/a/b']]) await ask(`${method} ${path.replace(made.id, '<id>')}`, method, path, undefined, 'ann')
  await auth.log('the log of passkeys')

  // ───────────── a security key as the second factor
  const F = (factor, what = '') => `/factors${factor ? `/${factor}` : ''}${what}`, W = { rpId: 'localhost', rpOrigins: [PAGE] }, key = new Authenticator()
  const asked = (challenge) => challenge.webauthn?.credential_options?.publicKey?.challenge
  const factor = await ask('a key', 'POST', F(), { factor_type: 'webauthn', friendly_name: 'Key' }, 'bob'); const nameless = await ask('a key without a name', 'POST', F(), { factor_type: 'webauthn' }, 'bob'); await ask('a key of the same name', 'POST', F(), { factor_type: 'webauthn', friendly_name: 'Key' }, 'bob'); await ask('a key which was never used goes', 'DELETE', F(nameless.id), undefined, 'bob')
  await ask('its challenge, nothing said', 'POST', F(factor.id, '/challenge'), {}, 'bob'); await ask('its challenge, for another page', 'POST', F(factor.id, '/challenge'), { webauthn: { rpId: 'evil.test', rpOrigins: [EVIL] } }, 'bob')
  const opened = await ask('its challenge', 'POST', F(factor.id, '/challenge'), { webauthn: W }, 'bob'), answer = (type, credential_response, challenge_id = opened.id) => ({ challenge_id, webauthn: { type, ...W, credential_response } })
  await each('verify a key', 'POST', F(factor.id, '/verify'), [['nothing of it', { challenge_id: opened.id }], ['odd type', answer('x', {})], ['no credential', answer('create')], ['odd credential', answer('create', {})], ['the wrong type', answer('request', key.sign(asked(opened)))]], 'bob')
  const raised = await ask('a key is verified', 'POST', F(factor.id, '/verify'), answer('create', key.register(asked(opened))), 'bob'); people.low = people.bob; if (raised.access_token) people.bob = raised
  await ask('its user', 'GET', '/user', undefined, 'bob')
  const again = async (step, credential) => { const next = await ask(null, 'POST', F(factor.id, '/challenge'), { webauthn: W }, 'bob'); return ask(step, 'POST', F(factor.id, '/verify'), answer('request', credential(asked(next)), next.id), 'bob') }
  await ask('its next challenge', 'POST', F(factor.id, '/challenge'), { webauthn: W }, 'bob'); await again('a stranger\'s key', (challenge) => new Authenticator().sign(challenge)); await again('a key of another page', (challenge) => key.sign(challenge, { origin: EVIL }))
  { const back = await again('the key again', (challenge) => key.sign(challenge)); if (back.access_token) people.bob = back }
  people.low = await ask(null, 'POST', '/token?grant_type=password', { email: mail('bob'), password: PW })
  await ask('another factor with a password alone', 'POST', F(), { factor_type: 'totp', friendly_name: 'T' }, 'low'); await ask('another password with a password alone', 'PUT', '/user', { password: 'Other-Passw0rd!' }, 'low'); await ask('a passkey with a password alone', 'POST', O, {}, 'low'); await ask('the key goes with a password alone', 'DELETE', F(factor.id), undefined, 'low'); await ask('the key goes', 'DELETE', F(factor.id), undefined, 'bob'); await ask('the key goes again', 'DELETE', F(factor.id), undefined, 'bob')
  await auth.log('the log of a key')

  // ───────────── a phone as the second factor
  const phone = `1888${side.number.slice(-7)}`
  await each('a phone', 'POST', F(), [['none', { factor_type: 'phone', friendly_name: 'P' }], ['odd', { factor_type: 'phone', phone: 'abc', friendly_name: 'P' }]], 'eve')
  const begun = await ask('a phone', 'POST', F(), { factor_type: 'phone', phone: `+${phone}`, friendly_name: 'P' }, 'eve'); const mine = await ask('the same phone begun again', 'POST', F(), { factor_type: 'phone', phone, friendly_name: 'P2' }, 'eve'); await ask('the one which was begun first', 'POST', F(begun.id, '/challenge'), {}, 'eve')
  await each('its challenge', 'POST', F(mine.id, '/challenge'), [['odd way', { channel: 'post' }], ['by SMS', { channel: 'sms' }]], 'eve'); await ask('its challenge at once', 'POST', F(mine.id, '/challenge'), {}, 'eve'); await wait(1100)
  const sent = await ask('its challenge, nothing said of the way', 'POST', F(mine.id, '/challenge'), undefined, 'eve'), code = await auth.codeOf(phone)
  await each('verify a phone', 'POST', F(mine.id, '/verify'), [['no code', { challenge_id: sent.id }], ['a wrong code', { challenge_id: sent.id, code: '000000' }], ['a challenge of nobody', { challenge_id: NOBODY, code }], ['no challenge', { code }]], 'eve')
  { const back = await ask('a phone is verified', 'POST', F(mine.id, '/verify'), { challenge_id: sent.id, code }, 'eve'); if (back.access_token) people.eve = back }
  await ask('its challenge is used', 'POST', F(mine.id, '/verify'), { challenge_id: sent.id, code }, 'eve'); await ask('the same phone is a factor', 'POST', F(), { factor_type: 'phone', phone, friendly_name: 'P3' }, 'eve'); await ask('who has a phone', 'GET', '/user', undefined, 'eve')
  await ask('its factors, told the server', 'GET', `/admin/users/${id('eve')}/factors`, undefined, S); await ask('the server changes it', 'PUT', `/admin/users/${id('eve')}/factors/${mine.id}`, { phone: '15550002222', friendly_name: 'New' }, S); await ask('the server changes it, an odd number', 'PUT', `/admin/users/${id('eve')}/factors/${mine.id}`, { phone: 'abc' }, S); await ask('the server takes it', 'DELETE', `/admin/users/${id('eve')}/factors/${mine.id}`, undefined, S); await ask('the server takes it again', 'DELETE', `/admin/users/${id('eve')}/factors/${mine.id}`, undefined, S)
  await ask('who has no phone now', 'GET', '/user', undefined, 'eve'); await auth.heard('the codes which were sent', 'send_sms'); await auth.log('the log of a phone')

  // ───────────── an app, and codes to come back with
  const app = await ask('an app', 'POST', F(), { factor_type: 'totp', friendly_name: 'App', issuer: 'Shop' }, 'fay'); side.note('its address', app.totp?.uri?.replace(/secret=.*/, 'secret=…'))
  { const first = await ask(null, 'POST', F(app.id, '/challenge'), {}, 'fay'); await side.sql(`update auth.mfa_challenges set created_at = now() - interval '6 minutes' where id = '${first.id}'`); await ask('a challenge which is old', 'POST', F(app.id, '/verify'), { challenge_id: first.id, code: totp(app.totp.secret) }, 'fay') }
  { const next = await ask(null, 'POST', F(app.id, '/challenge'), {}, 'fay'); await side.sql(`update auth.mfa_challenges set ip_address = '9.9.9.9' where id = '${next.id}'`); await ask('a challenge asked for elsewhere', 'POST', F(app.id, '/verify'), { challenge_id: next.id, code: totp(app.totp.secret) }, 'fay') }
  const challenge = await ask(null, 'POST', F(app.id, '/challenge'), {}, 'fay'); people.first = people.fay; people.second = await ask(null, 'POST', '/token?grant_type=password', { email: mail('fay'), password: PW })
  people.fay = await ask('the app is verified', 'POST', F(app.id, '/verify'), { challenge_id: challenge.id, code: totp(app.totp.secret) }, 'fay')
  await ask('another session of before', 'GET', '/user', undefined, 'second'); await ask('the refresh token of before', 'POST', '/token?grant_type=refresh_token', { refresh_token: people.first.refresh_token })
  const codes = await ask('codes', 'POST', F('recovery-codes'), { friendly_name: 'Paper' }, 'fay'); await ask('codes, their state', 'GET', F('recovery-codes'), undefined, 'fay')
  people.low = await ask(null, 'POST', '/token?grant_type=password', { email: mail('fay'), password: PW }); await ask('codes with a password alone', 'POST', F('recovery-codes', '/regenerate'), undefined, 'low')
  await wait(1100)
  people.back = await ask('one comes back with a code', 'POST', F('recovery-codes', '/verify'), { code: ` ${(codes.codes ?? [''])[0].toUpperCase()} ` }, 'low'); side.note('the last way comes first', JSON.parse(Buffer.from((people.back.access_token ?? 'x.e30').split('.')[1], 'base64url')).amr?.map(({ method }) => method) ?? []); await ask('codes in a session of a code', 'DELETE', F('recovery-codes'), undefined, 'back'); await ask('codes, one is used', 'GET', F('recovery-codes'), undefined, 'back')
  people.low = await ask(null, 'POST', '/token?grant_type=password', { email: mail('fay'), password: PW })
  for (let time = 1; time <= 6; time++) await ask(`a wrong code, ${time}`, 'POST', F('recovery-codes', '/verify'), { code: 'abcdefghijklmnop' }, 'low')
  await ask('a right code after too many', 'POST', F('recovery-codes', '/verify'), { code: (codes.codes ?? [])[1] }, 'low'); await side.sql(`update auth.mfa_recovery_code_sets set verification_locked_until = now() - interval '1 second' where user_id = '${id('first')}'`); await ask('a wrong code later', 'POST', F('recovery-codes', '/verify'), { code: 'abcdefghijklmnop' }, 'low'); await ask('a right code later', 'POST', F('recovery-codes', '/verify'), { code: (codes.codes ?? [])[1] }, 'low')
  await ask('the server takes the app', 'DELETE', `/admin/users/${id('first')}/factors/${app.id}`, undefined, S); await ask('who has no codes then', 'GET', `/admin/users/${id('first')}`, undefined, S)
  await auth.log('the log of an app')

  // ───────────── too many factors, and a number of the settings
  for (let number = 1; number <= 12; number++) await ask(number > 9 ? `factor ${number}` : null, 'POST', F(), { factor_type: 'totp', friendly_name: `f${number}` }, 'gus')
  await ask('a code for a number of the settings', 'POST', '/otp', { phone: '+15550002222' }); await ask('a wrong code for it', 'POST', '/verify', { type: 'sms', phone: '+15550002222', token: '111111' }); const by = await ask('the right one', 'POST', '/verify', { type: 'sms', phone: '+15550002222', token: '654321' }); if (by.user) await ask(null, 'DELETE', `/admin/users/${by.user.id}`, {}, S)
  await auth.log('the log of the rest')
}
