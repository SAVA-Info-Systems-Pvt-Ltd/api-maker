// Sign-in with other providers, on a side of the comparison : each provider the settings switch on, played by kit/provider.mjs (what Auth
// asks it is compared too), flows with and without PKCE, what goes wrong on the way back, accounts which are linked, invitations, ID
// tokens, and the providers a project makes itself.
import { createHash } from 'node:crypto'
import { Auth, PASSWORD } from '../kit/people.mjs'
import { Provider, idToken } from '../kit/provider.mjs'
import { sorted } from '../side.mjs'

const VERIFIER = 'a-verifier-of-the-story-which-is-long-enough-0123456789'
const s256 = (text) => createHash('sha256').update(text).digest('base64url')
const PAGE = 'http://localhost:3000/welcome'
const NOBODY = '00000000-0000-4000-8000-000000000000'

export default async function tell(side) {
  const auth = new Auth(side), ask = (...given) => auth.ask(...given), provider = await Provider.of(side), number = Number(side.number)
  /** The number of somebody else : another beginning, and the last digits of the run. */
  const another = (first) => Number(`${first}${side.number.slice(-7)}`)
  const query = (address) => new URL(address, 'http://nowhere').searchParams
  const fragment = (address) => new URLSearchParams(address?.split('#')[1] ?? '')

  /** What the database holds of a user, by their id. */
  const kept = async (step, id) => {
    const row = await side.sql(`select jsonb_build_object('email', u.email, 'confirmed', u.email_confirmed_at is not null, 'password', u.encrypted_password is not null and u.encrypted_password <> '', 'app', u.raw_app_meta_data, 'user', u.raw_user_meta_data, 'identities', (select jsonb_agg(jsonb_build_object('provider', provider, 'id', provider_id, 'data', identity_data) order by provider, provider_id) from auth.identities i where i.user_id = u.id)) from auth.users u where u.id = '${id ?? NOBODY}'`)
    side.note(step, row ? sorted(JSON.parse(row)) : 'nobody')
  }
  /** A whole sign-in : to the page of the provider, back with a code, what was asked of it, who is kept. */
  const signIn = async (step, name, { more = '', flow = {}, back = (code, state) => `code=${code}&state=${state}`, as } = {}) => {
    const code = provider.flow(flow)
    if (as) await ask(`${step} : to its page`, 'GET', `/user/identities/authorize?provider=${name}&redirect_to=${PAGE}${more}`, undefined, as)
    else await ask(`${step} : to its page`, 'GET', `/authorize?provider=${name}&redirect_to=${PAGE}${more}`)
    if (!auth.location) return {}
    const sent = query(auth.location), state = sent.get('state') ?? (await side.sql('select id from auth.flow_state order by created_at desc limit 1'))
    await ask(`${step} : back`, 'GET', `/callback?${back(code, state)}`)
    const asked = provider.asked(code).map((one) => {
      const verifier = one.form?.code_verifier
      return verifier ? { ...one, form: { ...one.form, code_verifier: s256(verifier) === sent.get('code_challenge') ? '<right>' : '<wrong>' } } : one
    })
    side.note(`${step} : what it was asked`, asked)
    const session = Object.fromEntries(fragment(auth.location)), page = auth.location
    if (session.access_token) {
      const { sub } = JSON.parse(Buffer.from(session.access_token.split('.')[1], 'base64url'))
      await kept(`${step} : who is kept`, sub)
      return { ...session, id: sub, page, state }
    }
    return { page, state }
  }

  // Each provider, as its API answers.
  const mail = (name) => auth.mail(name), picture = 'https://pictures.test/me.png'
  const person = { first_name: 'Ada', last_name: 'Lovelace' }
  const answers = {
    github: { pages: { '/api/v3/user': { id: number, login: 'ada', name: 'Ada Lovelace', email: 'public@example.com', avatar_url: picture }, '/api/v3/user/emails': [{ email: `other-${mail('github')}`, primary: false, verified: false }, { email: mail('github').toUpperCase(), primary: true, verified: true }, { email: '', primary: false, verified: true }] } },
    gitlab: { pages: { '/api/v4/user': { id: number, name: 'Ada Lovelace', email: mail('gitlab'), avatar_url: picture, confirmed_at: '2024-01-01T00:00:00Z' }, '/api/v4/user/emails': [{ id: 1, email: `other-${mail('gitlab')}` }] } },
    bitbucket: { pages: { '/2.0/user': { uuid: `{${number}}`, display_name: 'Ada', avatar: { href: picture }, links: { avatar: { href: 'x' } } }, '/2.0/user/emails': { values: [{ email: mail('bitbucket'), is_primary: true, is_confirmed: true }] } } },
    discord: { pages: { '/api/users/@me': { id: String(number), username: 'ada', discriminator: '1337', global_name: 'Ada', avatar: 'a_0123', email: mail('discord'), verified: true } } },
    facebook: { pages: { '/me': { id: String(number), ...person, name: 'ada.l', email: mail('facebook'), picture: { data: { url: picture } } } } },
    figma: { pages: { '/v1/me': { id: String(number), handle: 'Ada', email: mail('figma'), img_url: picture } } },
    fly: { pages: { '/oauth/token/info': { resource_owner_id: 'r1', user_id: String(number), user_name: 'Ada', email: mail('fly'), organizations: [{ id: 'o1', role: 'admin', more: 1 }], scope: ['read'], application: { uid: 'a1' }, expires_in: 7200, created_at: 1700000000 } } },
    kakao: { pages: { '/v2/user/me': { id: number, kakao_account: { profile: { nickname: 'Ada', profile_image_url: picture }, email: mail('kakao'), is_email_valid: true, is_email_verified: true } } } },
    keycloak: { pages: { '/realms/one/protocol/openid-connect/userinfo': { sub: `k-${number}`, name: 'Ada', email: mail('keycloak'), email_verified: true, preferred_username: 'ada', groups: ['a', 'b'], nested: { deep: true } } } },
    notion: { pages: { '/v1/users/me': { bot: { owner: { user: { id: `n-${number}`, name: 'Ada', avatar_url: picture, person: { email: mail('notion') } } } } } } },
    slack_oidc: { pages: { '/api/openid.connect.userInfo': { 'https://slack.com/user_id': `s-${number}`, 'https://slack.com/team_id': 'T1', email: mail('slack'), email_verified: true, name: 'Ada', picture } } },
    snapchat: { pages: { '/v1/me': { data: { me: { externalId: `c-${number}`, displayName: 'Ada', bitmoji: { avatar: picture }, email: mail('snapchat') } } } } },
    spotify: { pages: { '/me': { id: `p-${number}`, display_name: 'Ada', email: mail('spotify'), images: [{ url: 'small', height: 64, width: 64 }, { url: 'large', height: 300, width: 300 }, { url: 'same', height: 300, width: 300 }] } } },
    twitch: { pages: { '/helix/users': { data: [{ id: `t-${number}`, login: 'ada', display_name: 'Ada', type: '', broadcaster_type: 'partner', description: 'hi', profile_image_url: picture, offline_image_url: '', view_count: 5, email: mail('twitch'), created_at: '2020-01-01T00:00:00Z' }] } } },
    workos: { token: { profile: { id: `w-${number}`, connection_id: 'c1', organization_id: 'g1', connection_type: 'OktaSAML', email: mail('workos'), ...person, idp_id: 'i', raw_attributes: {} } } },
    x: { pages: { '/2/users/me': { data: { id: String(number), name: 'Ada', username: 'ada', confirmed_email: mail('x'), profile_image_url: picture, url: 'https://t.co/x', created_at: '2020-01-01T00:00:00.000Z' } } } },
    zoom: { pages: { '/v2/users/me': { id: `z-${number}`, ...person, email: mail('zoom'), verified: 1, login_type: '100', pic_url: picture } } },
  }
  for (const [name, flow] of Object.entries(answers)) await signIn(name, name, { more: '&scopes=one,two&prompt=consent&state=mine&workos_provider=GoogleOAuth', flow })
  // (Their page and nothing more : who they are is asked of their own servers.)
  for (const name of ['google', 'apple', 'azure', 'linkedin_oidc', 'vercel_marketplace', 'google&scope=openid&nonce=n&redirect_uri=http://evil.test&CLIENT_ID=x&response_type=token&code_verifier=x', 'GitHub', 'linkedin', 'slack', 'nobody', '', 'custom:nobody', 'CUSTOM:nobody'])
    await ask(`to the page of ${name || 'none'}`, 'GET', `/authorize?provider=${name}`)
  for (const [step, more] of Object.entries({ 'a page which is not allowed': '&redirect_to=http://evil.test/x', 'said to skip the way': '&skip_http_redirect=true', 'half of PKCE': `&code_challenge=${s256(VERIFIER)}`, 'a short challenge': '&code_challenge=x&code_challenge_method=s256', 'another way of PKCE': `&code_challenge=${s256(VERIFIER)}&code_challenge_method=s512`, 'an invitation of nobody': '&invite_token=nothing' }))
    await ask(`to the page of github, ${step}`, 'GET', `/authorize?provider=github${more}`)

  // Twitter speaks OAuth 1.0a.
  const twitter = { pages: { '/1.1/account/verify_credentials.json': { id_str: String(number), screen_name: 'ada', name: 'Ada', email: mail('twitter'), profile_image_url_https: picture } } }
  const oauth1 = (code, state) => `state=${state}&oauth_token=${code}&oauth_verifier=v1`
  await signIn('twitter', 'twitter', { flow: twitter, back: oauth1 })
  await signIn('twitter, said no', 'twitter', { flow: twitter, back: (code, state) => `state=${state}&denied=${code}` })
  provider.flow({ refuses: true })
  await ask('twitter gives no token', 'GET', '/authorize?provider=twitter')

  // Azure and the others whose ID token says who somebody is : another issuer than Azure's, whose keys are there.
  const realm = provider.realm('one'), both = provider.realm('both')
  const who = { iss: realm, sub: `a-${number}`, aud: 'azure-client', name: 'Ada', preferred_username: 'ada', email: mail('azure'), email_verified: true, updated_at: 1700000000, given_name: 'Ada', custom: 1 }
  await signIn('azure, an issuer of its own', 'azure', { flow: { token: { id_token: idToken(who) } } })
  await signIn('azure, no ID token', 'azure', {})
  await signIn('azure, for an app of the project', 'azure', { flow: { token: { id_token: idToken({ ...who, aud: 'azure-app' }) } } })
  await signIn('azure, a stranger signed it', 'azure', { flow: { token: { id_token: idToken(who, 'stranger') } } })
  await signIn('azure, too late', 'azure', { flow: { token: { id_token: idToken({ ...who, exp: 1700000000 }) } } })
  await signIn('azure, it never ends', 'azure', { flow: { token: { id_token: idToken({ ...who, exp: undefined }) } } })
  await signIn('azure, no token at all', 'azure', { flow: { token: { id_token: 'x.y.z' } } })
  await signIn('azure, a way of signing nobody said', 'azure', { flow: { token: { id_token: idToken(who, 'ec') } } })
  await signIn('azure, a way of signing which was said', 'azure', { flow: { token: { id_token: idToken({ ...who, iss: both }, 'ec') } } })
  await signIn('azure, of another access token', 'azure', { flow: { token: { id_token: idToken({ ...who, at_hash: 'AAAAAAAAAAAAAAAAAAAAAA' }) } } })
  await signIn('linkedin, signed by somebody else', 'linkedin_oidc', { flow: { token: { id_token: idToken({ ...who, iss: 'https://www.linkedin.com/oauth' }) } } })
  await signIn('linkedin, no ID token', 'linkedin_oidc', {})
  await signIn('vercel, no ID token', 'vercel_marketplace', {})

  // How the tokens are asked for, and given.
  const github = answers.github, again = { pages: github.pages }
  await signIn('github takes no client in the header', 'github', { flow: { ...again, basic: false } })
  await signIn('github gives a form', 'github', { flow: { ...again, as_form: true } })
  await signIn('github gives another kind of token', 'github', { flow: { ...again, token: { token_type: 'token', refresh_token: 'refresh-1' } } })
  await signIn('github gives no token', 'github', { flow: { ...again, refuses: true } })
  await signIn('github gives an empty token', 'github', { flow: { ...again, token: { access_token: '' } } })
  await signIn('github says an error with its token', 'github', { flow: { ...again, token: { error: 'nope' } } })
  await signIn('github does not know the user', 'github', { flow: { pages: {} } })
  await signIn('github says no email', 'github', { flow: { pages: { ...github.pages, '/api/v3/user': { id: another(20) }, '/api/v3/user/emails': [] } } })
  await signIn('snapchat says no email', 'snapchat', { flow: { pages: { '/v1/me': { data: { me: { externalId: `d-${number}`, displayName: 'Nobody' } } } } } })
  await signIn('discord, no picture', 'discord', { flow: { pages: { '/api/users/@me': { id: `e-${number}`, username: 'b', discriminator: '12', email: mail('discord2') } } } })
  await signIn('discord, no picture and no number', 'discord', { flow: { pages: { '/api/users/@me': { id: `e-${number}`, username: 'b', email: mail('discord2') } } } })
  await signIn('zoom, an email nobody confirmed', 'zoom', { flow: { pages: { '/v2/users/me': { id: `y-${number}`, email: mail('zoom2'), verified: 0, login_type: '100' } } } })
  await signIn('keycloak says nothing of its own', 'keycloak', { flow: { pages: { '/realms/one/protocol/openid-connect/userinfo': { sub: `l-${number}`, email: mail('keycloak2') } } } })

  // The way back.
  const lost = async (step, back, flow = again) => {
    provider.flow(flow)
    await ask(null, 'GET', `/authorize?provider=github&redirect_to=${PAGE}?keep=1`)
    const state = query(auth.location).get('state')
    await ask(`back, ${step}`, ...back(state, `code${provider.count}`))
  }
  await lost('no code', (state) => ['GET', `/callback?state=${state}`])
  await lost('the user said no', (state) => ['GET', `/callback?state=${state}&error=access_denied&error_description=The+user+said+no&error_uri=x`])
  await lost('an error without words', (state) => ['GET', `/callback?state=${state}&error=server_error`])
  await lost('by a form', (state, code) => ['POST', '/callback', `state=${state}&code=${code}`, 'anon', { 'content-type': 'application/x-www-form-urlencoded' }])
  await lost('twice', (state, code) => ['GET', `/callback?state=${state}&code=${code}`])
  for (const [step, more] of Object.entries({ 'no state': 'code=x', 'an empty state': 'code=x&state=', 'a state which is none': 'code=x&state=x', 'a state of nobody': `code=x&state=${NOBODY}`, 'an error and no state': 'error=access_denied' })) await ask(`back, ${step}`, 'GET', `/callback?${more}`)
  {
    const first = await signIn('github, whose state', 'github', { flow: again })
    await ask('back, a state which was used', 'GET', `/callback?code=x&state=${first.state}`)
    provider.flow(again)
    await ask(null, 'GET', `/authorize?provider=github`)
    const state = query(auth.location).get('state')
    await side.sql(`update auth.flow_state set created_at = now() - interval '6 minutes' where id = '${state}'`)
    await ask('back, too late', 'GET', `/callback?code=x&state=${state}`)
  }

  // PKCE : a code on the page, which its verifier exchanges.
  const pkce = `&code_challenge=${s256(VERIFIER)}&code_challenge_method=s256`
  const coded = await signIn('github with PKCE', 'github', { more: pkce, flow: { ...again, token: { refresh_token: 'refresh-2' } } })
  const auth_code = query(coded.page).get('code')
  await ask('back with PKCE, a second time', 'GET', `/callback?code=x&state=${coded.state}`)
  await ask('exchange, another verifier', 'POST', '/token?grant_type=pkce', { auth_code, code_verifier: 'x' })
  await ask('exchange', 'POST', '/token?grant_type=pkce', { auth_code, code_verifier: VERIFIER })
  await ask('exchange, a second time', 'POST', '/token?grant_type=pkce', { auth_code, code_verifier: VERIFIER })
  await signIn('github with PKCE, plain', 'github', { more: `&code_challenge=${VERIFIER}&code_challenge_method=PLAIN`, flow: again })
  await signIn('x with PKCE on both sides', 'x', { more: pkce, flow: answers.x })

  // Whose account it is.
  await auth.signUp('ann'); await auth.signUp('bob')
  const ann = auth.people.ann.user.id
  const of = (email, more = {}) => ({ pages: { '/api/v3/user': { id: another(11), login: 'ann', ...more }, '/api/v3/user/emails': [{ email, primary: true, verified: true }] } })
  await signIn('github, the email of ann', 'github', { flow: of(mail('ann')) })
  await kept('ann, with github', ann)
  await signIn('github again, another email', 'github', { flow: of(mail('ann2'), { name: 'Ann' }) })
  const keycloak = (sub, email, more = {}) => ({ pages: { '/realms/one/protocol/openid-connect/userinfo': { sub: `${sub}-${number}`, email, email_verified: true, ...more } } })
  await signIn('keycloak, linked to ann', 'keycloak', { flow: keycloak('link', mail('ann3')), as: 'ann' })
  await signIn('keycloak, linked a second time', 'keycloak', { flow: keycloak('link', mail('ann3')), as: 'ann' })
  await signIn('keycloak, linked to bob too', 'keycloak', { flow: keycloak('link', mail('ann3')), as: 'bob' })
  await ask('link, told where', 'GET', '/user/identities/authorize?provider=keycloak&skip_http_redirect=true', undefined, 'bob')
  await ask('link, nobody', 'GET', '/user/identities/authorize?provider=keycloak')
  await ask('link, no provider', 'GET', '/user/identities/authorize', undefined, 'bob')
  await kept('ann, with three', ann)
  auth.people.guest = await ask(null, 'POST', '/signup', {})
  await signIn('a guest links an identity', 'github', { flow: { pages: { '/api/v3/user': { id: another(12), login: 'guest' }, '/api/v3/user/emails': [{ email: mail('guest'), primary: true, verified: true }] } }, as: 'guest' })
  // Somebody made an account with an address of another one, and never confirmed it : its owner gets nothing of it.
  await ask(null, 'POST', '/admin/users', { email: mail('owner'), password: PASSWORD, user_metadata: { theme: 'mine' }, app_metadata: { plan: 'free' } }, 'service')
  await signIn('the owner of an address comes', 'github', { flow: { pages: { '/api/v3/user': { id: another(13), login: 'owner' }, '/api/v3/user/emails': [{ email: mail('owner'), primary: true, verified: true }] } } })
  await ask('the password of who was there before', 'POST', '/token?grant_type=password', { email: mail('owner'), password: PASSWORD })
  await ask(null, 'PUT', `/admin/users/${auth.people.bob.user.id}`, { ban_duration: '1h' }, 'service')
  await signIn('somebody who is banned', 'github', { flow: { pages: { '/api/v3/user': { id: another(14), login: 'bob' }, '/api/v3/user/emails': [{ email: mail('bob'), primary: true, verified: true }] } } })

  // An invitation which is accepted with a provider.
  const invited = async (name) => { await ask(null, 'POST', '/invite', { email: mail(name), data: { team: 'red' } }, 'service'); return side.sql(`select token_hash from auth.one_time_tokens where user_id = (select id from auth.users where email = '${mail(name)}')`) }
  const token = await invited('carl')
  await signIn('carl accepts with another address', 'github', { more: `&invite_token=${token}`, flow: of(mail('other')) })
  await signIn('carl accepts', 'github', { more: `&invite_token=${token}`, flow: { pages: { '/api/v3/user': { id: another(15), login: 'carl' }, '/api/v3/user/emails': [{ email: mail('carl'), primary: true, verified: false }] } } })
  await ask('carl accepts a second time', 'GET', `/authorize?provider=github&invite_token=${token}`)

  // ID tokens an app was given.
  const good = { iss: realm, aud: ['keycloak-app', 'x'], sub: `i-${number}`, email: mail('dora'), email_verified: true, name: 'Dora', nonce: createHash('sha256').update('n-1').digest('hex') }
  const grant = (step, body, as) => ask(`id token, ${step}`, 'POST', '/token?grant_type=id_token', body, as)
  const keycloaks = (claims, key, more = {}) => ({ provider: 'keycloak', id_token: idToken({ ...good, ...claims }, key), nonce: 'n-1', ...more })
  auth.people.dora = await grant('of dora', keycloaks())
  await kept('dora', auth.people.dora.user?.id)
  await grant('by its issuer', { ...keycloaks(), provider: undefined, issuer: realm, client_id: 'keycloak-app' })
  await grant('by an issuer nobody knows', { ...keycloaks(), provider: undefined, issuer: 'https://id.example.com', client_id: 'keycloak-app' })
  await grant('nothing', {}); await grant('no provider', { id_token: 'x' }); await grant('a client and no issuer', { id_token: 'x', client_id: 'y' }); await grant('fields of another kind', { id_token: 1, provider: 'keycloak' })
  await grant('no nonce', { ...keycloaks(), nonce: undefined }); await grant('another nonce', keycloaks({}, 'rsa', { nonce: 'n-2' })); await grant('a nonce the token does not have', keycloaks({ nonce: undefined }))
  await grant('another audience', keycloaks({ aud: 'x' })); await grant('two other audiences', keycloaks({ aud: ['x', 'y'] })); await grant('another issuer', keycloaks({ iss: both })); await grant('nobody', keycloaks({ sub: undefined }))
  await grant('no email', keycloaks({ email: undefined, sub: `j-${number}` })); await grant('too late', keycloaks({ exp: 1700000000 })); await grant('not yet', keycloaks({ nbf: Math.floor(Date.now() / 1000) + 400 })); await grant('yet, the clock is ahead', keycloaks({ nbf: Math.floor(Date.now() / 1000) + 200 }))
  await grant('signed by a stranger', keycloaks({}, 'stranger')); await grant('signed another way', keycloaks({}, 'ec')); await grant('no token at all', { provider: 'keycloak', id_token: 'x.y.z' })
  await grant('with its access token', keycloaks({ at_hash: s256('access').slice(0, 0) + createHash('sha256').update('access').digest().subarray(0, 16).toString('base64url') }, 'rsa', { access_token: 'access' }))
  await grant('with another access token', keycloaks({ at_hash: createHash('sha256').update('access').digest().subarray(0, 16).toString('base64url') }, 'rsa', { access_token: 'other' }))
  for (const name of ['apple', 'azure', 'google', 'facebook', 'kakao', 'snapchat', 'vercel_marketplace', 'github', 'nobody', 'custom:nobody']) await grant(`of ${name}, by another issuer`, { ...keycloaks(), provider: name })
  for (const name of ['apple', 'azure']) await grant(`of ${name}, no token at all`, { provider: name, id_token: 'xyz' })
  await grant('of apple, the issuer of the request is another one', { provider: 'apple', id_token: idToken({ ...good, iss: 'https://appleid.apple.com' }), issuer: 'https://account.apple.com' })
  await grant('of azure, a tenant of nobody', { provider: 'azure', id_token: idToken({ ...good, iss: 'https://sts.windows.net/x/' }), issuer: 'https://login.microsoftonline.com/x/v2.0' })
  await auth.signUp('emil')
  await grant('linked to emil', keycloaks({ sub: `m-${number}`, email: mail('emil2') }, 'rsa', { link_identity: true }), 'emil')
  await grant('linked to emil again', keycloaks({ sub: `m-${number}`, email: mail('emil2') }, 'rsa', { link_identity: true }), 'emil')
  await grant('linked to nobody', keycloaks({}, 'rsa', { link_identity: true }))

  await own(side, auth, provider, { signIn, kept, grant, good, number, mail })
  await provider.close()
}

/** The providers a project makes itself. */
async function own(side, auth, provider, { signIn, kept, grant, good, number, mail }) {
  const ask = (...given) => auth.ask(...given), at = '/admin/custom-providers', name = (text) => `custom:${text}-${side.run}`
  const plain = { provider_type: 'oauth2', identifier: name('one'), name: 'One', client_id: 'own-client', client_secret: 'own-secret', authorization_url: 'https://example.com/authorize', token_url: 'https://example.com/token', userinfo_url: 'https://example.com/me' }
  await side.sql(`delete from auth.custom_oauth_providers where identifier like 'custom:%'`)
  const make = (step, body, as = 'service') => ask(`own, ${step}`, 'POST', at, body, as)
  await ask('own, none yet', 'GET', `${at}?type=oidc`, undefined, 'service')
  await make('nobody asks', plain, 'anon'); await make('a user asks', plain, 'ann')
  await make('nothing', {}); await make('no JSON', '{'); await make('another kind of field', { ...plain, scopes: 'a' }); await make('another type', { ...plain, provider_type: 'saml' })
  // Fields of another kind than they are : Auth is written in Go, which names the kind it wants.
  for (const [field, ...values] of [['scopes', [1], [null], { a: 1 }, null, [['a']]], ['name', 5, null, ['a'], true], ['client_id', 5], ['enabled', 'x', 1, null], ['pkce_enabled', 1, 'true'], ['email_optional', 0], ['acceptable_client_ids', [1], 'a', null], ['attribute_mapping', 'x', [], null, { name: { a: 1 } }], ['authorization_params', [], 'x', null, { a: null }], ['custom_claims_allowlist', [1], 'x'], ['issuer', 5], ['provider_type', 5, null]])
    for (const value of values) await make(`a ${field} of another kind, ${JSON.stringify(value)}`, { ...plain, identifier: name(`kind-${field}`), [field]: value })
  for (const field of ['identifier', 'name', 'client_id', 'client_secret', 'authorization_url', 'token_url', 'userinfo_url']) await make(`without ${field}`, { ...plain, [field]: '' })
  await make('an identifier without its start', { ...plain, identifier: 'mine' })
  await make('an identifier with other letters', { ...plain, identifier: 'custom:Mine_1' })
  await make('OpenID Connect without an issuer', { ...plain, provider_type: 'oidc' })
  await make('another way to say who asks', { ...plain, client_auth_method: 'tls' }); await make('a key says who asks', { ...plain, client_auth_method: 'private_key_jwt' }); await make('an audience for its key', { ...plain, client_assertion_audience: 'x' })
  await make('a parameter of the server', { ...plain, authorization_params: { state: 'x' } }); await make('a parameter which is no text', { ...plain, authorization_params: { max_age: 5 } })
  await make('a field nobody may say', { ...plain, attribute_mapping: { role: 'x' } }); await make('a claim without a name', { ...plain, custom_claims_allowlist: ['a', ' '] })
  for (const address of ['http://example.com/x', 'example.com', 'https://', 'https:x', 'https://localhost/x', 'https://a.localhost', 'https://127.0.0.1/x', 'https://127.0.0.2/x', 'https://10.1.2.3/x', 'https://192.168.0.1:8443/x', 'https://172.20.0.1', 'https://169.254.169.254/latest', 'https://[::1]/x', 'https://[fd00::1]/x', 'https://[fe80::1]/x', 'https://224.0.0.1/', 'https://239.1.2.3/', 'https://nobody.invalid/x', 'https://a b/', 'https://a:port/', 'https://example.com/%zz', '1x:y', ':x', 'ftp://example.com'])
    await make(`the address ${address}`, { ...plain, token_url: address })
  await make('its keys at a private address', { ...plain, jwks_uri: 'https://10.0.0.1/keys' })
  await make('one', { ...plain, scopes: ['a', 'b'], acceptable_client_ids: ['app'], attribute_mapping: { name: 'nickname', locale: 5 }, authorization_params: { prompt: 'consent' }, custom_claims_allowlist: ['team'], pkce_enabled: false, email_optional: true, jwks_uri: '', issuer: 'https://left.out', unknown: 1 })
  await make('one again', plain)
  await make('two, as little as there is', { ...plain, identifier: name('two'), name: 'Two' })
  await ask('own, both', 'GET', `${at}?type=oauth2`, undefined, 'service'); await ask('own, of no type', 'GET', `${at}?type=saml`, undefined, 'service')
  const one = `${at}/${name('one')}`
  await ask('own, read one', 'GET', one, undefined, 'service'); await ask('own, read one, written for a path', 'GET', one.replace('custom:', 'custom%3A'), undefined, 'service')
  await ask('own, read nobody', 'GET', `${at}/custom:nobody`, undefined, 'service'); await ask('own, read without its start', 'GET', `${at}/one`, undefined, 'service'); await ask('own, longer', 'GET', `${one}/x`, undefined, 'service')
  await ask('own, by another way', 'PATCH', one, {}, 'service'); await ask('own, all by another way', 'DELETE', at, undefined, 'service')
  const change = (step, body, path = one) => ask(`own, change ${step}`, 'PUT', path, body, 'service')
  await change('nothing', {}); await change('some', { name: 'First', scopes: [], enabled: false, email_optional: false, attribute_mapping: {}, provider_type: 'oidc', identifier: 'custom:else', issuer: 'https://x' })
  await change('its secret', { client_secret: 'new' }); await change('an address', { token_url: 'https://127.0.0.1' }); await change('a parameter', { authorization_params: { nonce: 'x' } }); await change('nobody', { name: 'x' }, `${at}/custom:nobody`); await change('without its start', {}, `${at}/one`); await change('no JSON', '{')
  await ask('to the page of one which is off', 'GET', `/authorize?provider=${name('one')}`)
  await grant('of one of its own which is off', { provider: name('one'), id_token: 'x' }); await grant('of one of its own which has none', { provider: name('two'), id_token: 'x' })
  await ask('own, one goes', 'DELETE', one, undefined, 'service'); await ask('own, one went', 'DELETE', one, undefined, 'service'); await ask('own, go without its start', 'DELETE', `${at}/one`, undefined, 'service')
  await ask(null, 'DELETE', `${at}/${name('two')}`, undefined, 'service')

  // Sign-in with one. Its addresses are this machine's, which the API takes none of : the row is written by hand, while the checks of the
  // table are away. They come back at the end : the story finds the next time what it found now.
  const table = 'auth.custom_oauth_providers', checks = JSON.parse(await side.sql(`select coalesce(json_agg(json_build_object('name', conname, 'says', pg_get_constraintdef(oid))), '[]') from pg_constraint where conrelid = '${table}'::regclass and conname like '%https'`))
  for (const { name: check } of checks) await side.sql(`alter table ${table} drop constraint ${check}`, 'supabase_admin')
  const write = (identifier, more = {}) => {
    const row = { provider_type: 'oauth2', identifier, name: 'Own', client_id: 'own-client', client_secret: 'own-secret', acceptable_client_ids: ['own-app'], scopes: ['profile', 'mail'], pkce_enabled: true, attribute_mapping: { full_name: 'nickname', picture: 'nothing', locale: 'zoneinfo' }, authorization_params: { prompt: 'consent', audience: 'api' }, custom_claims_allowlist: ['team', 'missing'], authorization_url: `${provider.address}/own/authorize?tenant=t1`, token_url: `${provider.address}/own/token`, userinfo_url: `${provider.address}/own/me`, ...more }
    const names = Object.keys(row)
    return side.sql(`insert into auth.custom_oauth_providers (${names}) select ${names} from jsonb_populate_record(null::auth.custom_oauth_providers, '${JSON.stringify(row)}'::jsonb)`)
  }
  const me = { sub: `o-${number}`, email: mail('own'), email_verified: true, nickname: 'Ada L.', zoneinfo: 'Europe/London', updated_at: '2024-05-06T07:08:09+02:00', team: { id: 1 }, id: 5 }
  const id = name('live')
  await write(id)
  await signIn('one of its own', id, { flow: { pages: { '/own/me': me } } })
  await signIn('one of its own, more asked', id, { more: '&scopes=a%20b,c&prompt=none&login_hint=x', flow: { pages: { '/own/me': me } } })
  await signIn('one of its own, no email', id, { flow: { pages: { '/own/me': { ...me, sub: `q-${number}`, email: undefined } } } })
  await signIn('one of its own, nobody', id, { flow: { pages: { '/own/me': { email: mail('own2'), id: 7 } } } })
  await side.sql(`update auth.custom_oauth_providers set pkce_enabled = false, email_optional = true, attribute_mapping = '{"name": 5}' where identifier = '${id}'`)
  await signIn('one of its own, without PKCE, a mapping which does not fit', id, { flow: { pages: { '/own/me': { ...me, sub: `r-${number}`, email: undefined } } } })
  await auth.signUp('fay')
  await signIn('one of its own, linked', id, { flow: { pages: { '/own/me': { ...me, sub: `s-${number}`, email: mail('fay2') } } }, as: 'fay' })
  await kept('fay', auth.people.fay.user.id)
  await side.sql(`update auth.custom_oauth_providers set client_auth_method = 'private_key_jwt' where identifier = '${id}'`)
  await ask('one of its own, which signs with a key', 'GET', `/authorize?provider=${id}`)
  await write(name('oidc'), { provider_type: 'oidc', issuer: provider.realm('one'), authorization_url: undefined, token_url: undefined, userinfo_url: undefined })
  await grant('of one of its own', { provider: name('oidc'), id_token: idToken({ ...good, aud: 'own-app', sub: `u-${number}`, email: mail('own3') }), nonce: 'n-1' })
  await grant('of one of its own, another audience', { provider: name('oidc'), id_token: idToken(good), nonce: 'n-1' })
  await ask('to the page of one whose issuer is a private one', 'GET', `/authorize?provider=${name('oidc')}`)
  await side.sql(`delete from ${table} where identifier like 'custom:%-${side.run}'`)
  for (const { name: check, says } of checks) await side.sql(`alter table ${table} add constraint ${check} ${says}`, 'supabase_admin')
  await auth.log('the log')
}
