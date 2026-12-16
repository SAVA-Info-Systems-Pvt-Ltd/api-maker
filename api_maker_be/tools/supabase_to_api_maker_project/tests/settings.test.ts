// Group settings : what supabase/config.jsonc says is what the target serves. Each expected value is read from the file
// itself, so a setting which is not read shows here, on Supabase as on API Maker.
import { readFileSync } from 'node:fs'
import path from 'node:path'
import ts from 'typescript'
import { beforeAll, describe, expect, it } from 'vitest'
import { PASSWORD, adminClient, anonClient, claimsOf, signIn } from './support/clients'
import { ROOT, env } from './support/env'
import { USERS, resetFixtures } from './support/fixtures'
import { mailTo } from './support/mail'
import { http } from './support/shapes'

/** The parts of the file read here. */
interface Settings {
    api: { schemas: string[]; max_rows: number }
    auth: {
        site_url: string
        additional_redirect_urls: string[]
        jwt_expiry: number
        enable_signup: boolean
        enable_anonymous_sign_ins: boolean
        minimum_password_length: number
        email: { enabled: boolean; enable_confirmations: boolean }
        sms: { enabled: boolean; enable_confirmations: boolean }
        external: Record<string, { enabled: boolean }>
    }
}

// JSON with comments, as the Supabase CLI reads it : TypeScript reads its own tsconfig.json the same way.
const file = path.join(ROOT, 'supabase', 'config.jsonc')
const read = ts.parseConfigFileTextToJson(file, readFileSync(file, 'utf8'))
const settings: Settings = read.config

const get = async (url: string, headers: Record<string, string> = {}) =>
    http(await fetch(`${env.apiUrl}${url}`, { headers: { apikey: env.secretKey, ...headers } }))

beforeAll(async () => {
    expect(read.error, 'supabase/config.jsonc can be read').toBeUndefined()
    await resetFixtures()
})

describe('api', () => {
    it('schemas : these are exposed, no other', async () => {
        const ask = (schema: string) => get('/rest/v1/no_such_table', { 'accept-profile': schema })
        // An exposed schema is looked into : the table is not there.
        for (const schema of settings.api.schemas) expect((await ask(schema)).body, schema).toMatchObject({ code: 'PGRST205' })
        // A schema every project has, which the settings do not name.
        const refused = await ask('auth')
        expect(refused.status).toBe(406)
        expect(refused.body).toMatchObject({ code: 'PGRST106' })
        expect(JSON.stringify(refused.body)).toContain(settings.api.schemas.join(', '))
    })

    it('max_rows : an answer has this many rows at most', async () => {
        const db = adminClient()
        const rows = Array.from({ length: settings.api.max_rows + 5 }, (_, at) => ({ kind: 'settings', details: { at } }))
        expect((await db.from('activity').insert(rows)).error).toBeNull()
        const { data, count, error } = await db.from('activity').select('id', { count: 'exact' }).eq('kind', 'settings')
        expect(error).toBeNull()
        expect(data).toHaveLength(settings.api.max_rows)
        expect(count).toBe(rows.length)
    })
})

describe('auth', () => {
    it('the ways to sign in', async () => {
        const { auth } = settings
        const { body } = (await get('/auth/v1/settings')) as { body: { external: Record<string, boolean> } }
        expect(body).toMatchObject({
            disable_signup: !auth.enable_signup,
            mailer_autoconfirm: !auth.email.enable_confirmations,
            phone_autoconfirm: !auth.sms.enable_confirmations,
            external: { email: auth.email.enabled, phone: auth.sms.enabled, anonymous_users: auth.enable_anonymous_sign_ins },
        })
        const providers = Object.entries(body.external).filter(([name, on]) => on && !['email', 'phone', 'anonymous_users'].includes(name))
        const asked = Object.entries(auth.external).filter(([, provider]) => provider.enabled)
        expect(providers.map(([name]) => name).sort()).toEqual(asked.map(([name]) => name).sort())
    })

    it('jwt_expiry : how long a token lives', async () => {
        const { data, error } = await anonClient().auth.signInWithPassword({ email: USERS.alice.email, password: PASSWORD })
        expect(error).toBeNull()
        const claims = claimsOf(data.session?.access_token ?? '') as { iat: number; exp: number }
        expect(data.session?.expires_in).toBe(settings.auth.jwt_expiry)
        expect(claims.exp - claims.iat).toBe(settings.auth.jwt_expiry)
    })

    it('minimum_password_length : a shorter password is refused', async () => {
        const length = settings.auth.minimum_password_length
        const signUp = (password: string) => anonClient().auth.signUp({ email: 'short@example.com', password })
        const refused = await signUp('x'.repeat(length - 1))
        expect(refused.error).toMatchObject({ code: 'weak_password', status: 422 })
        expect(refused.error?.message).toContain(`at least ${length} characters`)
        expect((await signUp('x'.repeat(length))).error).toBeNull()
    })

    it('site_url and additional_redirect_urls : a link goes back to these addresses only', async () => {
        const { site_url, additional_redirect_urls } = settings.auth
        const { admin } = adminClient().auth
        const backOf = (link: string) => new URL(link.replaceAll('&amp;', '&')).searchParams.get('redirect_to')
        const inTheMailTo = async (address: string) => backOf(/href="([^"]+)"/.exec((await mailTo(address)).html)?.[1] ?? 'about:blank')
        const people = [USERS.alice, USERS.bob, USERS.carol]
        const asked: [string | undefined, string][] = [
            [additional_redirect_urls[0], additional_redirect_urls[0]],
            ['https://not-in-the-settings.example.com/welcome', site_url],
            [undefined, site_url],
        ]
        for (const [n, [redirectTo, expected]] of asked.entries()) {
            // The link a server mails itself.
            const made = await admin.generateLink({ type: 'magiclink', email: USERS.dave.email, options: { redirectTo } })
            expect(made.error).toBeNull()
            expect(backOf(made.data.properties?.action_link ?? 'about:blank'), 'generateLink').toBe(expected)
            // The mails Auth sends : an invite, a change of email.
            expect((await admin.inviteUserByEmail(`invited${n}@example.com`, { redirectTo })).error).toBeNull()
            expect(await inTheMailTo(`invited${n}@example.com`), 'inviteUserByEmail').toBe(expected)
            const { client } = await signIn(people[n].email)
            expect((await client.auth.updateUser({ email: `new${n}@example.com` }, { emailRedirectTo: redirectTo })).error).toBeNull()
            expect(await inTheMailTo(`new${n}@example.com`), 'updateUser').toBe(expected)
        }
    })
})
