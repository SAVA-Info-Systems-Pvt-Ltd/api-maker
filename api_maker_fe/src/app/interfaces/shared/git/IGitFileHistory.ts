import { EMonacoLanguage } from '../../../enums/shared/EMonacoLanguage';
import { EGitSyncType } from '../../../enums/shared/git/EGitSyncType';

/** One of the files an item is stored as in git, e.g. its yaml, its code, one of its hooks. */
export interface IGitFileHistoryFile {
    /** Path inside the folder of the item, e.g. "Hello.config.ts" or "pre-hooks/validate.ts". Identifies the file. */
    path?: string;
    label?: string; // what the tab of the file shows.
    monacoLanguage?: EMonacoLanguage;
    isRow?: boolean; // true for the yaml which holds the row itself.
}

/**
 * One committed version of the files of a single item (a schema, a custom api, an auth provider, ...) in git.
 *
 * The contents are read from the blobs of the commit while the history is prepared, so a version is self contained:
 * the frontend never has to call the backend again while the user walks through the history.
 */
export interface IGitFileHistoryVersion {
    oid?: string; // sha of the commit.
    shortOid?: string; // first 7 characters of "oid", which is what git itself shows.
    message?: string;
    authorName?: string;
    authorEmail?: string;
    timestamp?: number; // seconds since the epoch, the way git stores it.
    timezoneOffset?: number;
    parents?: string[]; // shas of the parent commits, more than one means it is a merge commit.

    /** true when the folder of the item is not there in this commit, so this is the commit which deleted it. */
    isDeleted?: boolean;
    /** true when the history grew past what is sent in one response, so the contents of this version were left out. */
    isContentOmitted?: boolean;

    /** Content of every file of the item in this commit, keyed by "IGitFileHistoryFile.path". */
    contents?: { [filePath: string]: string };
}

/**
 * History of the files of a single item in git, along with the version which is live in the database.
 *
 * Everything which is specific to the kind of the item is resolved on the backend (which model it is, which folder it
 * sits in, which files it is written as), so the dialog which shows this is the same for all of them. Registering a
 * new kind is a single "case" in "GitHistoryUtils.getConfig".
 */
export interface IGitFileHistory {
    gitSyncType?: EGitSyncType;
    itemId?: string; // _id of the row the history belongs to.

    /** false when no git url is configured for the user, in which case only the database version is returned. */
    isGitConfigured?: boolean;
    branch?: string;

    name?: string; // name of the item, which is also the name of its folder in git.
    folderPath?: string; // "src/schemas/<name>"

    /** Every file which the item is (or ever was) stored as, the row yaml first. */
    files?: IGitFileHistoryFile[];
    /** Content of every file as it is in the database right now, keyed by "IGitFileHistoryFile.path". */
    currentContents?: { [filePath: string]: string };

    depth?: number; // how many commits of the branch were cloned to build this history.
    commitsScanned?: number; // how many commits of the branch were actually walked.
    /** false when the clone stopped at "depth", so older versions may still be there on the remote. */
    isHistoryComplete?: boolean;

    /** true when the database version is not the same as the one of the last commit which touched the item. */
    hasUncommittedChanges?: boolean;

    versions?: IGitFileHistoryVersion[]; // newest first.
}
