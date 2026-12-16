export enum EAPIBundleState {
    DRAFT = 'DRAFT', // New bundle
    PENDING_APPROVAL = 'PENDING_APPROVAL', // waiting for approval of root user, can't delete it, user can't see it.
    PUBLISHED = 'PUBLISHED', // visible to all users, can't delete it.
    BLOCKED = 'BLOCKED', // Not visible to users. can't delete.
}
