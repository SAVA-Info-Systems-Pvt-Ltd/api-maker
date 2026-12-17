// What the types of `g` give an app : every call of the code of API Maker, the rows of its tables from the `Database`
// of `supabase gen types typescript`, the enums. Checked by test/g.test.js with the compiler of TypeScript
// (AM_TEST_TYPESCRIPT names its package) : a line marked @ts-expect-error must be refused.
import { createG, ObjectId, type G, type SupabaseTables } from '@sava-info-systems/api-maker-client/g'
import { EEncryptionAlgorithm, type IResponseError } from '@sava-info-systems/api-maker-client/types'
import type { Database } from './database.types.js'

declare module '@sava-info-systems/api-maker-client/types' {
    interface IAMDatabaseTables extends SupabaseTables<Database> {}
}

const g: G = createG({ url: 'https://api.example.com', key: 'sb_secret_x', engine: 'remote' })
const notes = { instance: 'supabase', database: 'postgres', collection: 'public.notes' } as const

export async function rows() {
    const all = await g.sys.db.gen.getAllGen({ ...notes, queryParams: { sort: '-id', limit: 10 } })
    const text: string = all[0]?.text ?? ''
    const tags: string[] = all[0]?.tags ?? []
    // @ts-expect-error : public.notes has no such column
    all[0]?.title
    const one = await g.sys.db.gen.getByIdGen({ ...notes, id: 1 })
    const done: boolean | undefined = one?.done
    const view = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'public.open_notes' })
    const maybe: string | null | undefined = view[0]?.text
    const totals = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'reporting.totals' })
    const count: number | undefined = totals[0]?.count
    // A table the types do not know : rows of any type.
    const other = await g.sys.db.gen.getAllGen({ instance: 'supabase', database: 'postgres', collection: 'public.elsewhere' })
    const anything: number = other[0].whatever
    // A type of the code's own wins.
    const mine = await g.sys.db.gen.getAllGen<{ id: number }>({ ...notes })
    const id: number | undefined = mine[0]?.id
    await g.sys.db.gen.getAllByStreamGen({ ...notes }, row => {
        const streamed: string = row.text
        return streamed
    })
    const full = await g.sys.db.gen.getAllGen({ ...notes }, true)
    const status: number | undefined = full.statusCode
    return [text, tags, done, maybe, count, anything, id, status]
}

export async function system() {
    const sealed: string = await g.sys.system.encrypt({ a: 1 }, EEncryptionAlgorithm.AES)
    const opened = await g.sys.system.decrypt<{ a: number }>(sealed)
    const a: number = opened.a
    const lock = await g.sys.system.getLock('orders')
    const released: boolean = await g.sys.system.releaseLock(lock)
    const sent: number = await g.sys.system.emitEventWS('note-done', { id: 1 })
    const kept = await g.sys.cache.getKey('k')
    const text: string | null = kept
    await g.sys.cache.setKey('k', 'v', 60)
    // @ts-expect-error : the helpers of the test cases are not the app's
    g.sys.test
    // @ts-expect-error : no such call
    await g.sys.system.nothing()
    g.logger.log('rows', 1)
    const engine = await g.engine()
    const attached: boolean = engine.attached
    return [a, released, sent, text, attached]
}

export async function errors() {
    try {
        await g.sys.db.gen.removeByIdGen({ ...notes, id: 3 })
    } catch (thrown) {
        const list = thrown as IResponseError[]
        return list[0]?.message
    }
    return new ObjectId('65a1b2c3d4e5f60718293a4b').toHexString()
}

// @ts-expect-error : the modes are four
createG({ engine: 'cloud' })
