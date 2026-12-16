// Group graphql : /graphql/v1 (pg_graphql), as an app asks it : queries as each caller (the policies decide), variables,
// a mutation, and the errors of pg_graphql and of the gateway.
import { beforeAll, describe, expect, it } from 'vitest'
import { ADD_COMMENT, MY_TASKS, PUBLISHED_POSTS, TASK_BY_TITLE, graphql } from '../src/services/graphql'
import { signIn } from './support/clients'
import { env } from './support/env'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { http } from './support/shapes'

let fx: Fixtures

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
})

describe('queries', () => {
    it('a visitor reads the published posts only', async () => {
        golden('posts as a visitor', await http(await graphql(env.apiUrl, env.publicKey, PUBLISHED_POSTS)))
    })

    it('a member reads the tasks of their teams, the server reads them all', async () => {
        const alice = await signIn(USERS.alice.email)
        const carol = await signIn(USERS.carol.email)
        golden('tasks as alice', await http(await graphql(env.apiUrl, env.publicKey, MY_TASKS, undefined, alice.accessToken)))
        golden('tasks as carol', await http(await graphql(env.apiUrl, env.publicKey, MY_TASKS, undefined, carol.accessToken)))
        golden('tasks as the server', await http(await graphql(env.apiUrl, env.secretKey, MY_TASKS)))
    })

    it('variables and the name of the operation', async () => {
        const alice = await signIn(USERS.alice.email)
        const asked = await graphql(env.apiUrl, env.publicKey, TASK_BY_TITLE, { title: 'Build the launch pad' }, alice.accessToken)
        golden('a task by its title', await http(asked))
    })
})

describe('mutations', () => {
    it('a member comments on a task of their team ; a visitor may not', async () => {
        const alice = await signIn(USERS.alice.email)
        const variables = { task: String(fx.tasks.pad), body: 'Concrete booked for Monday.' }
        golden('comment as alice', await http(await graphql(env.apiUrl, env.publicKey, ADD_COMMENT, variables, alice.accessToken)))
        golden('comment as a visitor', await http(await graphql(env.apiUrl, env.publicKey, ADD_COMMENT, variables)))
    })
})

describe('errors', () => {
    it('a field pg_graphql does not know : its errors, in a 200', async () => {
        const answer = await graphql(env.apiUrl, env.publicKey, '{ nothingHere }')
        expect(answer.status).toBe(200)
        golden('unknown field', await http(answer))
    })

    // No case without a key : the gateway of Supabase's CLI checks no key (a request without one is served as a
    // visitor, 200), while Supabase's hosted gateway, and API Maker, answer 401 « No API key found in request ».

    it('a GET : the gateway names no schema for it', async () => {
        const answer = await fetch(`${env.apiUrl}/graphql/v1?query=${encodeURIComponent('{ __typename }')}`, {
            headers: { apikey: env.publicKey, Authorization: `Bearer ${env.publicKey}` },
        })
        golden('a get', await http(answer))
    })
})
