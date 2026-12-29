// The mails of Auth where every address has to be confirmed : their templates and links, and the ones which tell what changed.
import { Auth, PASSWORD as PW, totp } from '../kit/people.mjs'
import { Provider } from '../kit/provider.mjs'

export const settings = { 'auth.email.enable_confirmations': true, 'auth.sms.enable_confirmations': true, 'auth.email.secure_password_change': true }

/** Everything a template may ask of a person. */
const DATA = {
  name: 'Ann O\'Brien <b> & "Co"', language: 'de', color: 'teal', site: 'https://shop.example/a path/?q=1&r=é#top', bad: 'javascript:alert(1)', count: 3, price: 12.5, yes: true,
  items: [{ name: 'Tea', count: 2, free: false }, { name: 'Cup+', count: 1, free: true }], address: { city: 'Köln', zip: '50667' },
}

export default async function mails(side) {
  const auth = new Auth(side), ask = auth.ask.bind(auth), mail = (name) => auth.mail(name), people = auth.people, S = 'service'
  const phone = (one) => `1777${one}${side.number.slice(-6)}`
  /** The link of a mail, opened as a browser does. */
  const open = async (step, letter) => ask(step, 'GET', letter.link.slice(letter.link.indexOf('/verify')))

  // ───────────── a sign-up
  await ask('sign up', 'POST', '/signup?redirect_to=http://localhost:3000/welcome', { email: mail('ann'), password: PW, data: DATA })
  const first = await auth.letter('the mail of a sign-up', mail('ann'))
  await ask('sign in before it is confirmed', 'POST', '/token?grant_type=password', { email: mail('ann'), password: PW })
  await ask('sign up again at once', 'POST', '/signup', { email: mail('ann'), password: PW })
  await new Promise((next) => setTimeout(next, 1100))
  await ask('sign up again', 'POST', '/signup', { email: mail('ann'), password: 'Another-Passw0rd!', data: { name: 'Eve' } })
  const second = await auth.letter('the mail of a sign-up once more', mail('ann'))
  await open('the first link', first); await open('the second link', second); await open('the second link again', second)
  await ask('sign up when confirmed', 'POST', '/signup', { email: mail('ann'), password: PW }); await auth.letter('no mail when confirmed', mail('ann'), { none: true })
  people.ann = await ask('sign in', 'POST', '/token?grant_type=password', { email: mail('ann'), password: PW })
  await auth.log('the log of a sign-up')

  await ask('sign up, no place to go', 'POST', '/signup?redirect_to=http://evil.example/', { email: mail('ben'), password: PW }); const ben = await auth.letter('its mail', mail('ben'))
  await ask('resend at once', 'POST', '/resend', { type: 'signup', email: mail('ben') }); await new Promise((next) => setTimeout(next, 1100))
  await ask('resend', 'POST', '/resend', { type: 'signup', email: mail('ben') }); const again = await auth.letter('the mail which was sent again', mail('ben'))
  await ask('the old hash', 'POST', '/verify', { type: 'signup', token_hash: ben.hash }); people.ben = await ask('the new hash', 'POST', '/verify', { type: 'signup', token_hash: again.hash })
  await ask('sign up for a flow', 'POST', '/signup?redirect_to=http://localhost:3000/cb?a=1%26b=2', { email: mail('cid'), password: PW, code_challenge: 'E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM', code_challenge_method: 's256' })
  await open('the link of a flow', await auth.letter('the mail of a flow', mail('cid')))
  const code = new URL(auth.location).searchParams.get('code')
  await ask('the code of a flow, another verifier', 'POST', '/token?grant_type=pkce', { auth_code: code, code_verifier: 'x'.repeat(43) }); await ask('the code of a flow', 'POST', '/token?grant_type=pkce', { auth_code: code, code_verifier: 'dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk' })
  await auth.log('the log of codes')

  // ───────────── a code to sign in, a new password
  await ask('a code', 'POST', '/otp?redirect_to=http://localhost:3000/there?x=1%26y=a%2Bb', { email: mail('ann') }); const link = await auth.letter('the mail of a code', mail('ann')); await open('its link', link)
  await ask('a code for somebody without a name', 'POST', '/magiclink', { email: mail('ben') }); await auth.letter('their mail', mail('ben'))
  await ask('a code for somebody new', 'POST', '/otp', { email: mail('dan'), data: { name: 'Dan' } }); const dan = await auth.letter('the mail of somebody new', mail('dan')); people.dan = await ask('their hash', 'POST', '/verify', { type: 'email', token_hash: dan.hash })
  await new Promise((next) => setTimeout(next, 1100))
  await ask('recover', 'POST', '/recover?redirect_to=http://localhost:3000/reset', { email: mail('ann') }); const reset = await auth.letter('the mail of a recovery', mail('ann'))
  await ask('the hash of a recovery', 'POST', '/verify', { type: 'recovery', token_hash: reset.hash })
  await ask('invite', 'POST', '/invite', { email: mail('eva'), data: { by: 'Ann & Ben' } }, S); await open('the link of an invitation', await auth.letter('the mail of an invitation', mail('eva')))
  await ask('invite nobody\'s guest', 'POST', '/invite', { email: mail('fay') }, S); await auth.letter('the mail of an invitation of nobody', mail('fay'))
  await auth.log('the log of a code, a recovery and invitations')
  await ask(null, 'PUT', '/user', { data: { broken: true } }, 'ben'); await new Promise((next) => setTimeout(next, 1100))
  await ask('a code whose mail can not be written', 'POST', '/otp', { email: mail('ben') }); await auth.letter('the mail which can not be written', mail('ben'), { none: true })
  await auth.log()

  // ───────────── what changes is told
  await ask('another password', 'PUT', '/user', { password: 'Second-Passw0rd!' }, 'ann'); await auth.letter('a password changed', mail('ann'))
  await side.sql(`update auth.sessions set created_at = now() - interval '2 days' where user_id = '${people.ann.user.id}'`)
  await ask('a password a day later', 'PUT', '/user', { password: PW }, 'ann'); await ask('reauthenticate', 'GET', '/reauthenticate', undefined, 'ann')
  const nonce = await auth.letter('the mail of a nonce', mail('ann')); await ask('a password with a wrong nonce', 'PUT', '/user', { password: PW, nonce: '000000' }, 'ann'); await ask('a password with a nonce', 'PUT', '/user', { password: PW, nonce: nonce.code }, 'ann'); await auth.letter('a password changed once more', mail('ann'))
  await ask('data', 'PUT', '/user', { data: { full_name: 'Ann B.' } }, 'ann'); await auth.log('the log of a password')

  await ask('another address', 'PUT', '/user', { email: mail('anna') }, 'ann')
  const old = await auth.letter('the mail to the old address', mail('ann')), next = await auth.letter('the mail to the new address', mail('anna'))
  await open('the link of the old address', old); await auth.letter('nothing is told yet', mail('ann'), { none: true }); await open('the link of the new address', next); await auth.letter('an address changed', mail('ann'))
  await ask('who it is now', 'GET', '/user', undefined, 'ann'); await auth.log('the log of an address')

  await ask('a phone', 'PUT', '/user', { phone: phone(1) }, 'ann'); await ask('the code of a phone', 'POST', '/verify', { type: 'phone_change', phone: phone(1), token: await auth.codeOf(phone(1)) }); await auth.letter('a phone is a new sign-in', mail('anna'))
  await new Promise((done) => setTimeout(done, 1100))
  await ask('another phone', 'PUT', '/user', { phone: phone(2) }, 'ann'); await ask('the code of another phone', 'POST', '/verify', { type: 'phone_change', phone: phone(2), token: await auth.codeOf(phone(2)) }); await auth.letter('a phone changed', mail('anna')); await auth.letter('and no more is told', mail('anna'), { none: true })
  await auth.log('the log of a phone')

  // ───────────── identities and factors
  const provider = await Provider.of(side)
  const user = { id: Number(side.number), login: 'ann', name: 'Ann', email: mail('anna'), avatar_url: 'https://pic.example/ann.png' }
  await ask('link', 'GET', '/user/identities/authorize?provider=github', undefined, 'ann')
  const state = new URL(auth.location).searchParams.get('state')
  await ask('the provider sends back', 'GET', `/callback?state=${state}&code=${provider.flow({ token: { access_token: 'of-ann', token_type: 'bearer', scope: 'user:email' }, pages: { '/api/v3/user': user, '/api/v3/user/emails': [{ email: mail('anna'), primary: true, verified: true }] } })}`)
  await auth.letter('an identity was linked', mail('anna'))
  const linked = (await ask('who has it', 'GET', '/user', undefined, 'ann')).identities?.find((one) => one.provider === 'github')
  await ask('unlink', 'DELETE', `/user/identities/${linked?.identity_id}`, undefined, 'ann'); await auth.letter('an identity was unlinked', mail('anna'))
  await auth.log('the log of an identity')

  const factor = await ask('a factor', 'POST', '/factors', { factor_type: 'totp', friendly_name: 'App' }, 'ann'); await auth.letter('a factor which was never used is not told', mail('anna'), { none: true })
  const challenge = await ask('its challenge', 'POST', `/factors/${factor.id}/challenge`, {}, 'ann')
  people.ann = await ask('it is verified', 'POST', `/factors/${factor.id}/verify`, { challenge_id: challenge.id, code: totp(factor.totp.secret) }, 'ann'); await auth.letter('a factor is there', mail('anna'))
  await ask('recovery codes', 'POST', '/factors/recovery-codes', {}, 'ann'); await auth.letter('recovery codes are there', mail('anna'))
  await ask('other recovery codes', 'POST', '/factors/recovery-codes/regenerate', undefined, 'ann'); await auth.letter('other ones are not told', mail('anna'), { none: true })
  await ask('no recovery codes', 'DELETE', '/factors/recovery-codes', undefined, 'ann'); await auth.letter('recovery codes are gone', mail('anna'))
  await ask('recovery codes once more', 'POST', '/factors/recovery-codes', {}, 'ann'); await auth.letter('they are there again', mail('anna'))
  await ask('the factor goes', 'DELETE', `/factors/${factor.id}`, undefined, 'ann'); await auth.letter('a factor is gone', mail('anna')); await auth.letter('the codes which went with it are not told', mail('anna'), { none: true })
  await auth.log('the log of factors')

  // ───────────── a phone alone, which has no mail
  await ask('sign up by phone', 'POST', '/signup', { phone: phone(3), password: PW }); people.gus = await ask('its code', 'POST', '/verify', { type: 'sms', phone: phone(3), token: await auth.codeOf(phone(3)) })
  await ask('a code to a phone', 'POST', '/otp', { phone: phone(3) }); await ask('the code signs in', 'POST', '/verify', { type: 'sms', phone: phone(3), token: await auth.codeOf(phone(3)) })
  await ask('a code to a new phone', 'POST', '/otp', { phone: phone(4), channel: 'sms' }); await ask('resend it at once', 'POST', '/resend', { type: 'sms', phone: phone(4) }); await new Promise((done) => setTimeout(done, 1100)); await ask('resend it', 'POST', '/resend', { type: 'sms', phone: phone(4) })
  await ask('sign out', 'POST', '/logout', undefined, 'gus'); await auth.heard('what was sent by SMS', 'send_sms'); await auth.log('the log of a phone alone')
  await provider.close()
}
