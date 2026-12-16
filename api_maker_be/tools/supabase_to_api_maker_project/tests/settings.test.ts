// Group settings : what supabase/config.jsonc and the files beside it say is what the target serves. Each expected value is
// read from those files, so a setting which is not read shows here, on Supabase as on API Maker. The shapes of the answers
// a client reads (a bucket, a file, the answers to another service's tokens) are recorded too.
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { beforeAll, describe, expect, it } from 'vitest'
import { makeClient } from '../src/client'
import { PASSWORD, adminClient, anonClient, claimsOf, signIn } from './support/clients'
import { ROOT, env } from './support/env'
import { USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { directoryToken } from './support/issuer'
import { mailTo } from './support/mail'
import { bytesOf, filesBelow, inSupabase, seedFiles, settings, settingsError, sha256, valueOf } from './support/settings'
import { http, rest, result } from './support/shapes'

const get = async (url: string, headers: Record<string, string> = {}) =>
    http(await fetch(`${env.apiUrl}${url}`, { headers: { apikey: env.secretKey, ...headers } }))

/** What the settings wrote into the database (public.project_setup, for the service role). */
interface Setup {
    vault: { name: string; sha256: string }[]
    seeds: { path: string; hash: string }[]
    roles: { name: string; login: boolean; inherit: boolean; reads_team_stats: boolean }[]
}

/** Keys in camelCase, as storage-js gives the answer of `info()`, the metadata of the file within it. */
function camelKeys(value: unknown): unknown {
    if (Array.isArray(value)) return value.map(camelKeys)
    if (value === null || typeof value !== 'object') return value
    return Object.fromEntries(
        Object.entries(value).map(([key, inner]) => [key.replace(/_([a-z])/g, (_, letter: string) => letter.toUpperCase()), camelKeys(inner)]),
    )
}

async function setup(): Promise<Setup> {
    const { data, error } = await adminClient().rpc('project_setup')
    expect(error).toBeNull()
    return data as unknown as Setup
}

beforeAll(async () => {
    expect(settingsError, 'supabase/config.jsonc can be read').toBeUndefined()
    const fx = await resetFixtures()
    useNames(fx.known)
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

describe('db', () => {
    it('vault : each secret is in Vault, with the value of its variable', async () => {
        // A secret whose variable is not set is not written, as the CLI does.
        const expected = Object.entries(settings.db.vault ?? {})
            .map(([name, written]) => ({ name, value: valueOf(written) }))
            .filter((secret): secret is { name: string; value: string } => Boolean(secret.value))
            .map(({ name, value }) => ({ name, sha256: sha256(value) }))
        const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name)
        expect(expected.length).toBeGreaterThan(0)
        expect([...(await setup()).vault].sort(byName)).toEqual(expected.sort(byName))
    })

    it('seed : sql_paths runs each file once, those of a pattern in the order of their names', async () => {
        const expected = seedFiles(settings.db.seed?.sql_paths ?? []).map((name) => ({
            path: name,
            hash: sha256(readFileSync(path.join(ROOT, name))),
        }))
        expect(expected.map((file) => file.path)).toContain('supabase/seeds/20_recommended.sql')
        const byPath = (a: { path: string }, b: { path: string }) => a.path.localeCompare(b.path)
        expect([...(await setup()).seeds].sort(byPath)).toEqual(expected.sort(byPath))
        // What they wrote : the plans, which the reset of the suite leaves. 20_recommended.sql changed a row of 10_plans.sql.
        golden('plans of the seed', rest(await anonClient().from('plans').select('*').order('price_cents')))
    })

    it('roles.sql : its roles are made before the migrations, which give them their rights', async () => {
        const named = [...readFileSync(inSupabase('roles.sql'), 'utf8').matchAll(/create\s+role\s+"?([a-z_][a-z0-9_]*)"?/gi)]
        const roles = (await setup()).roles
        expect(roles.map((role) => role.name).sort()).toEqual(named.map((found) => found[1]).sort())
        golden('roles of roles sql', roles)
    })
})

describe('storage', () => {
    for (const [id, bucket] of Object.entries(settings.storage.buckets ?? {})) {
        it(`buckets.${id} : made as the settings say, with the files of its folder and their metadata`, async () => {
            const { storage } = adminClient()
            const made = await storage.getBucket(id)
            // A bucket without its own limit has the one of Storage, as the CLI makes it.
            const limit = bucket.file_size_limit ?? settings.storage.file_size_limit
            expect(made.data).toMatchObject({
                id,
                public: bucket.public ?? false,
                file_size_limit: limit ? bytesOf(limit) : null,
                allowed_mime_types: bucket.allowed_mime_types ?? null,
            })
            golden(`bucket ${id}`, result(made))

            const folder = inSupabase(bucket.objects_path ?? '')
            const files = filesBelow(folder)
            const listed: string[] = []
            const walk = async (prefix: string) => {
                const { data, error } = await storage.from(id).list(prefix, { limit: 1000 })
                expect(error).toBeNull()
                for (const entry of data ?? []) {
                    // A folder has no id.
                    if (entry.id) listed.push(`${prefix}${entry.name}`)
                    else await walk(`${prefix}${entry.name}/`)
                }
            }
            await walk('')
            expect(listed.sort()).toEqual(files)

            const metadata: Record<string, Record<string, unknown>> = bucket.objects_metadata_path
                ? JSON.parse(readFileSync(inSupabase(bucket.objects_metadata_path), 'utf8'))
                : {}
            for (const name of files) {
                const downloaded = await storage.from(id).download(name)
                expect(downloaded.error).toBeNull()
                expect(Buffer.from(await (downloaded.data as Blob).arrayBuffer())).toEqual(readFileSync(path.join(folder, name)))
                const info = await storage.from(id).info(name)
                expect(info.error).toBeNull()
                expect(info.data?.metadata ?? {}).toEqual(camelKeys(metadata[name] ?? {}))
                golden(`info ${id} ${name}`, result(info))
            }
            if (bucket.public) {
                const address = anonClient().storage.from(id).getPublicUrl(files[0]).data.publicUrl
                golden(`public ${id} ${files[0]}`, await http(await fetch(address), ['content-type', 'cache-control']))
            }
        })
    }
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

describe('auth.third_party', () => {
    // People of the company directory (scripts/issuer.mjs) : no user of Auth, a token of their own sign-in.
    const asPerson = (sub: string) => makeClient(env.apiUrl, env.publicKey, directoryToken(sub))

    it('custom.directory : its people read and write as themselves, under the policies', async () => {
        const ada = asPerson('directory|ada')
        const grace = asPerson('directory|grace')
        golden('ada sends feedback', rest(await ada.from('feedback').insert({ body: 'The board is great.' }).select('author, body')))
        golden('grace sends feedback', rest(await grace.from('feedback').insert({ body: 'Dark mode, please.' }).select('author, body')))
        golden('ada reads her own', rest(await ada.from('feedback').select('author, body')))
        golden('ada writes as grace', rest(await ada.from('feedback').insert({ author: 'directory|grace', body: 'Not me.' })))
        const alice = await signIn(USERS.alice.email)
        golden('alice reads none of theirs', rest(await alice.client.from('feedback').select('author, body')))
        golden('the server reads all', rest(await adminClient().from('feedback').select('author, body').order('id')))
    })

    it('/auth/v1 takes the tokens of the project alone', async () => {
        const answer = await http(
            await fetch(`${env.apiUrl}/auth/v1/user`, {
                headers: { apikey: env.publicKey, authorization: `Bearer ${directoryToken('directory|ada')}` },
            }),
        )
        golden('auth user with a token of the directory', answer)
    })

    it('a token signed by a key the directory does not publish is refused', async () => {
        const forged = makeClient(env.apiUrl, env.publicKey, directoryToken('directory|ada', { forged: true }))
        golden('a forged token', rest(await forged.from('feedback').select('author, body')))
    })
})
