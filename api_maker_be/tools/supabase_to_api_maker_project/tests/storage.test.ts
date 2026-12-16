// Group storage : /storage/v1 through supabase-js : buckets, uploads, limits, public and signed URLs, signed uploads,
// list, move, copy, remove, image transformations, and the policies of storage.objects.
import { randomBytes } from 'node:crypto'
import { beforeAll, describe, expect, it } from 'vitest'
import { attach, avatarUrl, listAttachments, shareLink, uploadAvatar } from '../src/services/files'
import { type SignedIn, adminClient, signIn } from './support/clients'
import { type Fixtures, USERS, resetFixtures } from './support/fixtures'
import { golden, useNames } from './support/golden'
import { png, pngSize } from './support/png'
import { http, result } from './support/shapes'

let fx: Fixtures
let alice: SignedIn
let bob: SignedIn
let carol: SignedIn

beforeAll(async () => {
    fx = await resetFixtures()
    useNames(fx.known)
    alice = await signIn(USERS.alice.email)
    bob = await signIn(USERS.bob.email)
    carol = await signIn(USERS.carol.email)
})

/** A downloaded file : its type and text, or its error. */
async function downloaded(res: { data: Blob | null; error: unknown }) {
    if (!res.data) return result(res)
    return { data: { type: res.data.type, text: await res.data.text() }, error: null }
}

describe('buckets (secret key)', () => {
    it('lists and reads buckets', async () => {
        const storage = adminClient().storage
        const listed = await storage.listBuckets()
        golden('list buckets', result({ ...listed, data: [...(listed.data ?? [])].sort((a, b) => a.id.localeCompare(b.id)) }))
        golden('get bucket', result(await storage.getBucket('avatars')))
    })

    it('makes, changes, empties and removes a bucket', async () => {
        const storage = adminClient().storage
        golden('create bucket', result(await storage.createBucket('scratch', { public: false, fileSizeLimit: '1MB', allowedMimeTypes: ['text/plain'] })))
        golden('update bucket', result(await storage.updateBucket('scratch', { public: true, fileSizeLimit: '2MB', allowedMimeTypes: ['text/plain'] })))
        await storage.from('scratch').upload('note.txt', new TextEncoder().encode('scratch'), { contentType: 'text/plain' })
        golden('empty bucket', result(await storage.emptyBucket('scratch')))
        golden('delete bucket', result(await storage.deleteBucket('scratch')))
        golden('get deleted bucket', result(await storage.getBucket('scratch')))
    })
})

describe('avatars (public bucket)', () => {
    it('a user uploads into their own folder only', async () => {
        golden('alice uploads her avatar', result(await uploadAvatar(alice.client, fx.users.alice, png(32, 32))))
        golden('bob uploads into alice folder', result(await bob.client.storage.from('avatars').upload(`${fx.users.alice}/bob.png`, png(8, 8), { contentType: 'image/png' })))
        golden('alice uploads again without upsert', result(await uploadAvatar(alice.client, fx.users.alice, png(32, 32))))
        golden('alice replaces it with upsert', result(await uploadAvatar(alice.client, fx.users.alice, png(64, 64), true)))
    })

    it('limits of the bucket', async () => {
        golden(
            'too big',
            result(await alice.client.storage.from('avatars').upload(`${fx.users.alice}/big.png`, new Uint8Array(randomBytes(1_200_000)), { contentType: 'image/png' })),
        )
        golden(
            'wrong type',
            result(await alice.client.storage.from('avatars').upload(`${fx.users.alice}/note.txt`, new TextEncoder().encode('hi'), { contentType: 'text/plain' })),
        )
    })

    it('public URL, and a resized copy', async () => {
        const plain = await fetch(avatarUrl(alice.client, fx.users.alice))
        const bytes = new Uint8Array(await plain.arrayBuffer())
        golden('public url', { url: avatarUrl(alice.client, fx.users.alice), status: plain.status, type: plain.headers.get('content-type'), size: pngSize(bytes) })
        const resized = await fetch(avatarUrl(alice.client, fx.users.alice, 16))
        const small = new Uint8Array(await resized.arrayBuffer())
        golden('resized', { status: resized.status, type: resized.headers.get('content-type'), size: pngSize(small) })
    })
})

describe('attachments (private bucket, one folder per team)', () => {
    it('members upload and read, others do not', async () => {
        const rocket = fx.teams.rocket
        golden('bob uploads to rocket', result(await attach(bob.client, rocket, 'plan.txt', 'Launch at noon.')))
        golden('carol uploads to rocket', result(await attach(carol.client, rocket, 'intruder.txt', 'Hello')))
        golden('alice downloads', await downloaded(await alice.client.storage.from('attachments').download(`${rocket}/plan.txt`)))
        golden('carol downloads', await downloaded(await carol.client.storage.from('attachments').download(`${rocket}/plan.txt`)))
        golden('bob lists rocket', result(await listAttachments(bob.client, rocket)))
        golden('carol lists rocket', result(await listAttachments(carol.client, rocket)))
    })

    it('signed URLs', async () => {
        const rocket = fx.teams.rocket
        const link = await shareLink(bob.client, `${rocket}/plan.txt`)
        golden('signed url', result(link))
        const fetched = await fetch(link.data?.signedUrl ?? '')
        golden('signed url fetched', await http(fetched, ['content-type']))
        golden('signed urls', result(await bob.client.storage.from('attachments').createSignedUrls([`${rocket}/plan.txt`, `${rocket}/missing.txt`], 60)))
        golden('carol signs', result(await shareLink(carol.client, `${rocket}/plan.txt`)))
    })

    it('signed upload URL', async () => {
        const rocket = fx.teams.rocket
        const files = bob.client.storage.from('attachments')
        const signed = await files.createSignedUploadUrl(`${rocket}/upload.txt`)
        golden('signed upload url', result(signed))
        golden('upload to signed url', result(await files.uploadToSignedUrl(`${rocket}/upload.txt`, signed.data?.token ?? '', new TextEncoder().encode('Uploaded by link.'), { contentType: 'text/plain' })))
        golden('read uploaded file', await downloaded(await alice.client.storage.from('attachments').download(`${rocket}/upload.txt`)))
    })

    it('move, copy, info, exists', async () => {
        const rocket = fx.teams.rocket
        const files = bob.client.storage.from('attachments')
        golden('move', result(await files.move(`${rocket}/plan.txt`, `${rocket}/docs/plan.txt`)))
        golden('copy', result(await files.copy(`${rocket}/docs/plan.txt`, `${rocket}/docs/plan-copy.txt`)))
        golden('list folder', result(await listAttachments(bob.client, `${rocket}/docs`)))
        golden('info', result(await files.info(`${rocket}/docs/plan.txt`)))
        golden('exists', result(await files.exists(`${rocket}/docs/plan.txt`)))
        golden('does not exist', result(await files.exists(`${rocket}/plan.txt`)))
    })

    it('only team owners remove', async () => {
        const rocket = fx.teams.rocket
        golden('bob removes', result(await bob.client.storage.from('attachments').remove([`${rocket}/docs/plan-copy.txt`])))
        const removed = await alice.client.storage.from('attachments').remove([`${rocket}/docs/plan-copy.txt`])
        expect(removed.error).toBeNull()
        golden('alice removes', result(removed))
        golden('download removed', await downloaded(await alice.client.storage.from('attachments').download(`${rocket}/docs/plan-copy.txt`)))
    })
})
