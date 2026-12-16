/** Whether the selected version is shown as it is, or as a diff against another version. */
export enum EGitHistoryView {
    DIFF = 'DIFF',
    CONTENT = 'CONTENT',
}

/** What the selected version is diffed against. */
export enum EGitHistoryCompareBase {
    PREVIOUS = 'PREVIOUS', // the version right below it in the list, which is how a commit is usually read.
    DATABASE = 'DATABASE', // the version which is live in the database right now.
    PINNED = 'PINNED', // any other version, picked from the list by the user.
}
