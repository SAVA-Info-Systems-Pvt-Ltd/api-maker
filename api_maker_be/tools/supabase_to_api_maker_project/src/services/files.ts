import type { TeamBoardClient } from '../client'

/** Avatars : public bucket, one folder per user. */
export function uploadAvatar(db: TeamBoardClient, userId: string, png: Uint8Array, upsert = false) {
    return db.storage.from('avatars').upload(`${userId}/avatar.png`, png, { contentType: 'image/png', upsert })
}

export function avatarUrl(db: TeamBoardClient, userId: string, size?: number) {
    return db.storage
        .from('avatars')
        .getPublicUrl(
            `${userId}/avatar.png`,
            size ? { transform: { width: size, height: size, resize: 'cover', format: 'origin' } } : undefined,
        ).data.publicUrl
}

/** Attachments : private bucket, one folder per team. */
export function attach(db: TeamBoardClient, teamId: string, name: string, text: string) {
    return db.storage.from('attachments').upload(`${teamId}/${name}`, new TextEncoder().encode(text), {
        contentType: 'text/plain',
    })
}

export function listAttachments(db: TeamBoardClient, folder: string) {
    return db.storage.from('attachments').list(folder, { sortBy: { column: 'name', order: 'asc' } })
}

export function shareLink(db: TeamBoardClient, path: string, seconds = 60) {
    return db.storage.from('attachments').createSignedUrl(path, seconds)
}
