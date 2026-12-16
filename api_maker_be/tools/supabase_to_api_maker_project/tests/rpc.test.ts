// Group rpc : SQL functions through /rest/v1/rpc : arguments, defaults, GET, set-returning results with filters,
// security definer and invoker rights, errors, Vault.
import { beforeAll, describe, expect, it } from 'vitest'
import { createTeam, listTeams, teamStats } from '../src/services/teams'
import { searchTasks } from '../src/services/tasks'
import { adminClient, anonClient, loose, signIn } from './support/clients'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { rest } from './support/shapes'

let fx: Fixtures

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
})

describe('arguments and results', () => {
    it('a scalar, with and without its default argument, by POST and by GET', async () => {
        const db = loose(adminClient())
        golden('add two numbers', rest(await db.rpc('add_numbers', { a: 2, b: 3 })))
        golden('add with the default', rest(await db.rpc('add_numbers', { a: 2 })))
        golden('add by get', rest(await db.rpc('add_numbers', { a: 40, b: 2 }, { get: true })))
    })

    it('a JSON result', async () => {
        const alice = await signIn(USERS.alice.email)
        golden('task stats of rocket', rest(await teamStats(alice.client, fx.teams.rocket)))
    })

    it('a set of rows, filtered and counted like a table', async () => {
        const db = loose(adminClient())
        golden(
            'search with a count',
            rest(await db.rpc('search_tasks', { query: 'write' }, { count: 'exact' }).select('title').order('title')),
        )
        golden('search single', rest(await db.rpc('search_tasks', { query: 'mirror' }).select('title').single()))
    })
})

describe('rights', () => {
    it('an invoker function sees what the caller sees', async () => {
        const alice = await signIn(USERS.alice.email)
        const carol = await signIn(USERS.carol.email)
        golden('search as alice', rest(await searchTasks(alice.client, 'mirror OR launch')))
        golden('search as carol', rest(await searchTasks(carol.client, 'mirror OR launch')))
    })

    it('a security definer function writes what the caller could not', async () => {
        const dave = await signIn(USERS.dave.email)
        const made = await createTeam(dave.client, 'Nebula Labs')
        expect(made.error).toBeNull()
        golden('create team as dave', rest(made))
        golden('teams of dave', rest(await listTeams(dave.client)))
    })

    it('refused to a visitor', async () => {
        golden('create team as anon', rest(await createTeam(anonClient(), 'Nobody')))
    })

    it('a function closed to visitors and users, open to the service role', async () => {
        golden('vault secret length as service role', rest(await loose(adminClient()).rpc('sample_secret_length')))
        const bob = await signIn(USERS.bob.email)
        golden('vault secret length as bob', rest(await loose(bob.client).rpc('sample_secret_length')))
    })
})

describe('errors', () => {
    it('an exception with a code and a hint', async () => {
        golden('fail on purpose', rest(await loose(adminClient()).rpc('fail_on_purpose')))
    })
    it('an unknown function', async () => {
        golden('unknown function', rest(await loose(adminClient()).rpc('no_such_function', { x: 1 })))
    })
    it('a wrong argument name', async () => {
        golden('wrong argument', rest(await loose(adminClient()).rpc('add_numbers', { x: 1 })))
    })
})
