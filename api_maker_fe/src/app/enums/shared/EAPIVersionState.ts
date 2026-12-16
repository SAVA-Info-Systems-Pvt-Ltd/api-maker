export enum EAPIVersionState {
    DRAFT = 'DRAFT', // New bundle
    PENDING_APPROVAL = 'PENDING_APPROVAL', // Root user of store will approve it.
    PUBLISHED = 'PUBLISHED', // visible to all users, can't delete it.
    DEPRECATED = 'DEPRECATED', // It will show it as deprecated in UI and user can install it also.
    BLOCKED = 'BLOCKED', // Not visible to users. can't delete.
}
