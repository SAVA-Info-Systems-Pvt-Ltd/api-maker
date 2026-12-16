export enum EGitStatus {
    ADDED_STAGED = 'added, staged',
    MODIFIED_STAGED = 'modified, staged',
    DELETED_STAGED = 'deleted, staged',

    NEW_UNTRACKED = 'new, untracked',
    ADDED_STAGED_WITH_UNSTAGED_CHANGES = 'added, staged, with unstaged changes',

    UNMODIFIED = 'unmodified',
    MODIFIED_UNSTAGED = 'modified, unstaged',

    MODIFIED_STAGED_WITH_UNSTAGED_CHANGES = 'modified, staged, with unstaged changes',
    DELETED_UNSTAGED = 'deleted, unstaged',
}
