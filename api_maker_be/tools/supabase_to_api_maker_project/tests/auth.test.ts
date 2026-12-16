// Group auth : /auth/v1 through supabase-js : sign up with a code, password, refresh, sign out, magic link, recovery,
// anonymous, phone test codes, MFA with TOTP, the admin API, the custom access token hook, OAuth, settings, keys.
import { beforeAll, describe, expect, it } from 'vitest'
import { PASSWORD, adminClient, anonClient, claimsOf, signIn } from './support/clients'
import { env } from './support/env'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { clearMail, codeOf, mailTo, smsCodeTo } from './support/mail'
import { http, result } from './support/shapes'
import { totp } from './support/totp'

let fx: Fixtures

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
})

/** What the suite keeps of a session : its shape, and the claims of its access token. */
function sessionShape(session: { access_token: string; token_type: string; expires_in: number; refresh_token: string } | null) {
    if (!session) return null
    return {
        token_type: session.token_type,
        expires_in: session.expires_in,
        has_refresh_token: session.refresh_token.length > 0,
        claims: claimsOf(session.access_token),
    }
}

describe('sign up', () => {
    const email = 'frank@example.com'

    it('needs a confirmation', async () => {
        await clearMail()
        const { data, error } = await anonClient().auth.signUp({
            email,
            password: PASSWORD,
            options: { data: { username: 'frank', full_name: 'Frank Fox' } },
        })
        expect(error).toBeNull()
        golden('sign up', { user: data.user, session: data.session })
    })

    it('is confirmed with the code of the email', async () => {
        const mail = await mailTo(email)
        golden('confirmation email', { subject: mail.subject, to: mail.to })
        const db = anonClient()
        const { data, error } = await db.auth.verifyOtp({ email, token: codeOf(mail), type: 'email' })
        expect(error).toBeNull()
        golden('confirmed', { user: data.user, session: sessionShape(data.session) })
    })

    it('made a profile (trigger on auth.users)', async () => {
        const { data } = await adminClient().from('profiles').select('username, full_name, role').eq('username', 'frank').single()
        golden('profile of frank', data)
    })
})

describe('password sessions', () => {
    it('signs in, with the claim of the hook', async () => {
        const { data, error } = await anonClient().auth.signInWithPassword({ email: USERS.alice.email, password: PASSWORD })
        expect(error).toBeNull()
        golden('sign in alice', { user: data.user, session: sessionShape(data.session) })
    })

    it('an admin gets user_role admin from the hook', async () => {
        const erin = await signIn(USERS.erin.email)
        golden('claims of erin', claimsOf(erin.accessToken))
    })

    it('refuses a wrong password', async () => {
        golden('wrong password', result(await anonClient().auth.signInWithPassword({ email: USERS.alice.email, password: 'wrong-password' })))
    })

    it('reads and changes the user, refreshes, signs out', async () => {
        const bob = await signIn(USERS.bob.email)
        golden('get user', result(await bob.client.auth.getUser()))
        golden('update user data', result(await bob.client.auth.updateUser({ data: { theme: 'dark' } })))

        const refreshed = await bob.client.auth.refreshSession()
        expect(refreshed.error).toBeNull()
        golden('refresh', { session: sessionShape(refreshed.data.session) })

        const oldToken = refreshed.data.session?.access_token ?? bob.accessToken
        golden('sign out', result(await bob.client.auth.signOut()))
        golden('token after sign out', result(await anonClient().auth.getUser(oldToken)))
    })

    it('getClaims', async () => {
        const carol = await signIn(USERS.carol.email)
        const { data, error } = await carol.client.auth.getClaims()
        golden('get claims', { claims: data?.claims ?? null, error: error ? error.message : null })
    })
})

describe('codes and links', () => {
    it('magic link code', async () => {
        await clearMail()
        const db = anonClient()
        golden('ask a magic link', result(await db.auth.signInWithOtp({ email: USERS.alice.email, options: { shouldCreateUser: false } })))
        const mail = await mailTo(USERS.alice.email)
        golden('magic link email', { subject: mail.subject, to: mail.to })
        const { data, error } = await db.auth.verifyOtp({ email: USERS.alice.email, token: codeOf(mail), type: 'email' })
        expect(error).toBeNull()
        golden('signed in by code', { user: data.user, session: sessionShape(data.session) })
    })

    it('password recovery', async () => {
        await clearMail()
        const db = anonClient()
        golden('ask recovery', result(await db.auth.resetPasswordForEmail(USERS.bob.email, { redirectTo: 'http://localhost:3000/welcome' })))
        const mail = await mailTo(USERS.bob.email)
        golden('recovery email', { subject: mail.subject, to: mail.to })
        const verified = await db.auth.verifyOtp({ email: USERS.bob.email, token: codeOf(mail), type: 'recovery' })
        expect(verified.error).toBeNull()
        golden('new password', result(await db.auth.updateUser({ password: 'Another-Passw0rd!' })))
        const again = await anonClient().auth.signInWithPassword({ email: USERS.bob.email, password: 'Another-Passw0rd!' })
        golden('sign in with the new password', { error: again.error?.message ?? null, signedIn: Boolean(again.data.session) })
        await adminClient().auth.admin.updateUserById(fx.users.bob, { password: PASSWORD })
    })

    it('anonymous sign-in', async () => {
        const { data, error } = await anonClient().auth.signInAnonymously({ options: { data: { theme: 'light' } } })
        expect(error).toBeNull()
        golden('anonymous', { user: data.user, session: sessionShape(data.session) })
    })

    it('phone sign-in with a test code', async () => {
        const db = anonClient()
        golden('ask phone code', result(await db.auth.signInWithOtp({ phone: '+15550001111' })))
        const { data, error } = await db.auth.verifyOtp({ phone: '+15550001111', token: '123456', type: 'sms' })
        expect(error).toBeNull()
        golden('signed in by phone', { user: data.user, session: sessionShape(data.session) })
    })
})

describe('MFA with TOTP', () => {
    it('enrolls, verifies, reaches aal2, unenrolls', async () => {
        const alice = await signIn(USERS.alice.email)
        const mfa = alice.client.auth.mfa
        const enrolled = await mfa.enroll({ factorType: 'totp', friendlyName: 'Phone app' })
        expect(enrolled.error).toBeNull()
        golden('enroll', result(enrolled))
        const factorId = enrolled.data?.id ?? ''
        const secret = enrolled.data?.type === 'totp' ? enrolled.data.totp.secret : ''

        golden('level before', result(await mfa.getAuthenticatorAssuranceLevel()))
        const verified = await mfa.challengeAndVerify({ factorId, code: totp(secret) })
        expect(verified.error).toBeNull()
        golden('verify', { claims: verified.data ? claimsOf(verified.data.access_token) : null, error: verified.error?.message ?? null })
        golden('level after', result(await mfa.getAuthenticatorAssuranceLevel()))
        golden('factors', result(await mfa.listFactors()))
        golden('wrong code', result(await mfa.challengeAndVerify({ factorId, code: '000000' })))
        golden('unenroll', result(await mfa.unenroll({ factorId })))
    })
})

describe('admin API (secret key)', () => {
    it('lists, makes, reads, changes and deletes users', async () => {
        const admin = adminClient().auth.admin
        const listed = await admin.listUsers({ page: 1, perPage: 50 })
        golden('list users', { emails: (listed.data?.users ?? []).map((u) => u.email ?? null).sort(), error: listed.error?.message ?? null })

        const made = await admin.createUser({ email: 'grace@example.com', password: PASSWORD, email_confirm: true, app_metadata: { plan: 'free' } })
        golden('create user', result(made))
        const id = made.data.user?.id ?? ''
        golden('get user by id', result(await admin.getUserById(id)))
        golden('update user', result(await admin.updateUserById(id, { app_metadata: { plan: 'pro' }, user_metadata: { team: 'none' } })))
        golden('delete user', result(await admin.deleteUser(id)))
        golden('get deleted user', result(await admin.getUserById(id)))
    })

    it('makes links, invites', async () => {
        const admin = adminClient().auth.admin
        golden('generate magic link', result(await admin.generateLink({ type: 'magiclink', email: USERS.dave.email })))
        await clearMail()
        golden('invite', result(await admin.inviteUserByEmail('heidi@example.com')))
        const mail = await mailTo('heidi@example.com')
        golden('invite email', { subject: mail.subject, to: mail.to })
    })

    it('refused to the publishable key', async () => {
        golden('admin with publishable key', result(await anonClient().auth.admin.listUsers()))
    })
})

describe('providers and settings', () => {
    it('OAuth sends the browser to the provider', async () => {
        const { data, error } = await anonClient().auth.signInWithOAuth({
            provider: 'github',
            options: { skipBrowserRedirect: true, redirectTo: 'http://localhost:3000/welcome' },
        })
        expect(error).toBeNull()
        const start = new URL(data.url ?? '')
        const answer = await fetch(start, { redirect: 'manual' })
        const location = new URL(answer.headers.get('location') ?? 'about:blank')
        golden('oauth', {
            start: { path: start.pathname, provider: start.searchParams.get('provider'), redirect_to: start.searchParams.get('redirect_to') },
            status: answer.status,
            provider: { host: location.host, path: location.pathname, client_id: location.searchParams.get('client_id'), has_state: location.searchParams.has('state') },
        })
    })

    it('settings', async () => {
        golden('settings', await http(await fetch(`${env.apiUrl}/auth/v1/settings`, { headers: { apikey: env.publicKey } })))
    })

    it('JWKS', async () => {
        const answer = await fetch(`${env.apiUrl}/auth/v1/.well-known/jwks.json`, { headers: { apikey: env.publicKey } })
        const body = (await answer.json()) as { keys?: { kty?: string; alg?: string; use?: string }[] }
        golden('jwks', { status: answer.status, keys: (body.keys ?? []).map((k) => ({ kty: k.kty ?? null, alg: k.alg ?? null, use: k.use ?? null })) })
    })
})

describe('a provider of SMS of the app (the hook send_sms)', () => {
    const phone = '+15551234567'

    it('any number signs in with the code the hook was given', async () => {
        const db = anonClient()
        golden('ask a code of the hook', result(await db.auth.signInWithOtp({ phone })))
        golden('a wrong code of the hook', result(await db.auth.verifyOtp({ phone, token: '000000', type: 'sms' })))
        const { data, error } = await db.auth.verifyOtp({ phone, token: await smsCodeTo(phone), type: 'sms' })
        expect(error).toBeNull()
        golden('signed in by the code of the hook', { user: data.user, session: sessionShape(data.session) })
        // Numbers need no confirmation here ([auth.sms] enable_confirmations) : another one is taken at once.
        golden('another phone', result(await db.auth.updateUser({ phone: '+15557654321' })))
    })
})

describe('a change of email', () => {
    it('is confirmed on both addresses', async () => {
        const admin = adminClient().auth.admin
        const made = await admin.createUser({ email: 'ivan@example.com', password: PASSWORD, email_confirm: true })
        expect(made.error).toBeNull()
        const { client } = await signIn('ivan@example.com')
        await clearMail()
        golden('ask another email', result(await client.auth.updateUser({ email: 'ivan.new@example.com' })))
        const current = await mailTo('ivan@example.com')
        const next = await mailTo('ivan.new@example.com')
        golden('emails of the change', [current, next].map(({ subject, to }) => ({ subject, to })))
        golden('the current address agrees', result(await client.auth.verifyOtp({ email: 'ivan@example.com', token: codeOf(current), type: 'email_change' })))
        golden('the same code again', result(await client.auth.verifyOtp({ email: 'ivan@example.com', token: codeOf(current), type: 'email_change' })))
        const { data, error } = await client.auth.verifyOtp({ email: 'ivan.new@example.com', token: codeOf(next), type: 'email_change' })
        expect(error).toBeNull()
        golden('the new address agrees', { user: data.user, session: sessionShape(data.session) })
        golden('change to an email which is taken', result(await client.auth.updateUser({ email: USERS.alice.email })))
        await admin.deleteUser(made.data.user?.id ?? '')
    })

    it('sign up with an email which is taken', async () => {
        golden('sign up again', result(await anonClient().auth.signUp({ email: USERS.alice.email, password: PASSWORD })))
    })
})
