import { EGitSyncType } from '../../../enums/shared/git/EGitSyncType';
import { IGitFileHistory, IGitFileHistoryVersion } from '../../shared/git/IGitFileHistory';

/**
 * What a screen hands to "GitItemHistoryC" to open the history of one of its rows.
 *
 * Everything else (which folder the item sits in, which files it is stored as, how it is written back to the database)
 * is resolved on the backend from "gitSyncType", so opening the dialog from another screen is these few lines plus a
 * "case" in "GitHistoryUtils.getConfig" on the backend.
 */
export interface IGitItemHistoryConfig {
    gitSyncType: EGitSyncType;
    /** "_id" of the row. Screens which only know the "guid" of the row pass that instead. */
    itemId?: string;
    guid?: string;
    /**
     * One hook of a row of hooks (the hooks of an instance, a database, a table, an API) : every hook is a folder of
     * its own in git, the history is the one of that folder. Left out, it is the one of every hook of the row.
     */
    hookId?: string;

    /** Shown in the header. Falls back to the name the backend derived from the row. */
    name?: string;
    /**
     * File the dialog opens on, matched on the end of its path (e.g. ".config.ts", "pre-hooks/validate.ts").
     * Left out, it opens on the first file which is not the row yaml.
     */
    preferredFile?: string;
    /** The commit the dialog shows first (the annotation of a line of the IDE clicked). Left out, the version in the database. */
    preferredOid?: string;

    /** Loads a version of a file back into the editor of the caller. Left out, the action is hidden. */
    onRestore?: (content: string, filePath: string) => void;
    /** Called after a version was written back into the database, so the caller can reload its row. */
    onReverted?: (history: IGitFileHistory) => void | Promise<void>;

    /**
     * Reads the history itself, for what is no item of a model : the files of an SSR website, a folder of them. The
     * answer is the same `IGitFileHistory`. Left out, the history of the item is read (`itemId` or `guid`).
     */
    loadHistory?: (depth?: number) => Promise<IGitFileHistory>;
    /** Writes a version back itself, with `loadHistory`, and answers the history then. */
    revertToVersion?: (oid: string, depth?: number) => Promise<IGitFileHistory>;
}

/**
 * One row of the history dialog: a version of the item along with everything the list needs to render it.
 * The database version is a row as well, so the list, the diff & the actions do not have to special case it.
 */
export interface IGitItemHistoryItem {
    index: number;
    isDatabase: boolean; // true for the single row which carries the live database version.
    version?: IGitFileHistoryVersion; // absent for the database row.

    title: string; // first line of the commit message, or "Current version" for the database row.
    fullMessage?: string; // the whole commit message, shown in the tooltip of the title.
    subTitle: string; // author of the commit.
    shortOid?: string;
    date?: Date;
    isDeleted?: boolean; // the commit which deleted the item from git.
    isMerge?: boolean; // the commit has more than one parent.
    isContentOmitted?: boolean; // the history was too big to send the contents of this version.

    /** Content of every file of the item in this version, keyed by "IGitFileHistoryFile.path". */
    contents: { [filePath: string]: string };

    /** "+x -y" of this version against the one below it in the list, for the file which is being shown. */
    stats?: {
        additions: number;
        deletions: number;
    };
}
