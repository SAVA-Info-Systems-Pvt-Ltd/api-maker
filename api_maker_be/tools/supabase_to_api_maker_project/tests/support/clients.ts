import type { SupabaseClient } from '@supabase/supabase-js'
import { makeClient, type TeamBoardClient } from '../../src/client'
import { env } from './env'

/** The password of every user the suite makes. */
export const PASSWORD = 'Sample-Passw0rd!'

/** A visitor : the publishable (or anon) key, no user. */
export const anonClient = (): TeamBoardClient => makeClient(env.apiUrl, env.publicKey)

/** A server : the secret (or service_role) key, which bypasses the policies. */
export const adminClient = (): TeamBoardClient => makeClient(env.apiUrl, env.secretKey)

/** The same client without the types of the database, for the queries the suite writes to test the grammar. */
export const loose = (db: TeamBoardClient): SupabaseClient<any, 'public', any> => db as unknown as SupabaseClient<any, 'public', any>

export interface SignedIn {
    client: TeamBoardClient
    userId: string
    accessToken: string
    refreshToken: string
}

export async function signIn(email: string, password = PASSWORD): Promise<SignedIn> {
    const client = anonClient()
    const { data, error } = await client.auth.signInWithPassword({ email, password })
    if (error || !data.session) throw new Error(`Sign in of ${email} failed : ${error?.message}`)
    // Realtime gets the user's token too (private channels, postgres_changes under the user's policies).
    await client.realtime.setAuth(data.session.access_token)
    return {
        client,
        userId: data.user.id,
        accessToken: data.session.access_token,
        refreshToken: data.session.refresh_token,
    }
}

/** The claims of a JWT, read without checking it. */
export function claimsOf(token: string): Record<string, unknown> {
    const payload = token.split('.')[1] ?? ''
    return JSON.parse(Buffer.from(payload, 'base64url').toString('utf8'))
}
