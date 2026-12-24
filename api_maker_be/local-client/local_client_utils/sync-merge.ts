/**
 * Decides how the "src" folder of the local client & the server are merged, when they meet in a full sync.
 *
 * It is a three way merge, the way git or any file synchronizer does it. Next to the two versions of every file, the
 * local client keeps a third one : the hash every file had the last time both sides were known to be the same (the
 * "base", kept in ".local-client/sync-state.json"). Comparing each side with the base tells which side changed :
 *  - only the server changed it  : the server version is written to the disk.
 *  - only the local copy changed : the item is sent to the server.
 *  - both of them changed it     : the newer change wins. The local side is dated by the modification time of its
 *                                  files, the server side by "updatedAt" of the row, which mongoose keeps up to date.
 *                                  Whatever loses is copied into ".local-client/backups" first, so nothing is lost.
 *
 * The server stores one row per item and an item is a folder of files (yaml, code, versions, hooks), so the files are
 * compared one by one but an item is always sent to the server as a whole folder, the way the file watcher sends it.
 *
 * Without a base (the very first sync of the folder) nothing can tell a local edit from a stale file. The modification
 * time does not help either : a git clone or a checkout dates every file "now". So the first sync keeps the old
 * behavior, the server wins, and every local file which differed from it is backed up before being replaced.
 *
 * Everything here is pure & synchronous, the local client does the file system & the web socket work around it.
 */
import * as crypto from 'crypto';

/** One item of the server : a folder of files inside the folder of its category. */
export interface IUnitRef {
    /** Category folder, e.g. "Custom APIs". */
    category: string;
    /** Folder of the item from the root of the local client, e.g. "src/Custom APIs/Hello World". */
    unitPath: string;
}

export interface ISyncFileState {
    /** See "hashContent". */
    hash: string;
    /** Local files : modification time, local clock. */
    mtimeMs?: number;
    /** Server files : "updatedAt" of the row the file is written from, server clock. Missing for rows saved before mongoose was asked to keep it. */
    updatedAt?: number;
}

export interface ISyncCategories {
    /** Every category folder of "src". Whatever is inside them is written by people, so it is backed up before it is replaced. */
    all: Set<string>;
    /** Categories whose items are merged both ways. Files of the other categories are only ever written by the server. */
    mergeable: Set<string>;
    /** Categories whose items are deleted on the server when their folder is deleted locally. */
    deletable: Set<string>;
    /** Categories which are one folder for the whole category instead of one folder per item (the admin user). */
    singleFolder: Set<string>;
    /**
     * Categories whose items are folders of files of their own (the SSR websites : pages, components, images) : a file
     * one of them lost locally was taken away on purpose, nothing else of the item says so.
     */
    looseFiles?: Set<string>;
}

export interface ISyncPlanInput {
    local: Map<string, ISyncFileState>;
    server: Map<string, ISyncFileState>;
    /** Hash of every file when it was last the same on both sides. Null when this folder was never synced (see the top). */
    base: Map<string, string> | null;
    /** Items the server confirmed receiving after the last full sync, with the hash of what was sent. See "hashUnit". */
    pushed: Map<string, string>;
    /**
     * Items which were sent and which the server did not say it saved (it refused them, or the answer never came), by their
     * folders. The disk is the only place which has them : they are sent again, never taken away.
     */
    unsaved?: Map<string, string>;
    /** Server clock minus local clock, to compare the time of a local change with the time of a server change. */
    clockOffsetMs: number;
    categories: ISyncCategories;
    /** More items than this deleted locally since the last sync looks like an accident, so they are restored instead. */
    maxUnitDeletions: number;
}

export interface ISyncConflict {
    unit: IUnitRef;
    winner: 'local' | 'server';
    /** False when the time of a side is not known (see "getNewerSide") : the server wins then without being known to be newer. */
    isWinnerNewer: boolean;
}

export interface ISyncPlan {
    /** Written to the disk from the server. */
    writeLocal: string[];
    /** Deleted from the disk because the server does not have them anymore. */
    deleteLocal: string[];
    /** Local files which are about to be replaced or deleted while they hold changes nobody else has. Copy them first. */
    backupLocal: string[];
    /** Server files which are about to be replaced on the server by a newer local change. Copy them first. */
    backupServer: string[];
    /** Items to send to the server, after "writeLocal" & "deleteLocal" are done, so they carry the changes of both sides. */
    pushUnits: IUnitRef[];
    /** Items whose folder was deleted locally, to delete on the server. */
    deleteUnits: IUnitRef[];
    /** Items whose folder was deleted locally but which are written back from the server instead of being deleted there. */
    restoredUnits: IUnitRef[];
    conflicts: ISyncConflict[];
    /** The base to keep once the plan is done. Items being sent keep their old base until the next full sync. */
    base: Map<string, string>;
}

type TFileKind = 'same' | 'pull' | 'local' | 'conflict';

interface IFileDecision {
    relPath: string;
    localHash?: string;
    serverHash?: string;
    baseHash?: string;
    kind: TFileKind;
}

const IGNORED_FILE_NAMES = new Set(['Thumbs.db', 'desktop.ini']);
// Swap & backup files of editors, and the temporary files of the "safe write" of JetBrains IDEs.
const IGNORED_FILE_SUFFIXES = ['~', '.swp', '.swo', '.swx', '___jb_tmp___', '___jb_old___'];

/**
 * Files which are never part of an item : ".DS_Store" & the like, the swap files of editors. The server never has them,
 * so they would otherwise look like a local change of their item on every sync & get sent over & over again.
 */
export function isIgnoredName(name: string): boolean {
    return name.startsWith('.') || IGNORED_FILE_NAMES.has(name) || IGNORED_FILE_SUFFIXES.some(suffix => name.endsWith(suffix));
}

export function isIgnoredPath(relPath: string): boolean {
    return relPath.split('/').some(isIgnoredName);
}

/**
 * The server stores most code fields trimmed, and the line endings of a file depend on the operating system which wrote
 * it. Neither of them is a change, so they are left out of the hash, otherwise the same item differs on every sync.
 */
export function hashContent(content: Buffer): string {
    const isBinary = content.subarray(0, 8000).includes(0);
    const normalized = isBinary ? content : Buffer.from(content.toString('utf8').replace(/\r\n?/g, '\n').trim(), 'utf8');
    return crypto.createHash('sha1').update(normalized).digest('hex');
}

/** Hash of a whole item, out of the hashes of its files. The order in which the files are listed does not matter. */
export function hashUnit(fileHashes: Map<string, string>): string {
    const hash = crypto.createHash('sha1');
    for (const relPath of [...fileHashes.keys()].sort()) hash.update(`${relPath}\0${fileHashes.get(relPath)}\n`);
    return hash.digest('hex');
}

/**
 * Item which the file belongs to. Null for the files which do not belong to any item & are only written by the server :
 * the generated ones (tsconfig.json, db-interfaces.d.ts, ...) and those of the categories which are not merged.
 */
export function getUnitOfPath(relPath: string, categories: ISyncCategories): IUnitRef | null {
    const segments = relPath.split('/');
    if (segments[0] !== 'src' || segments.length < 3) return null;

    const category = segments[1];
    if (!categories.mergeable.has(category)) return null;
    if (categories.singleFolder.has(category)) {
        return {
            category,
            unitPath: segments.slice(0, 2).join('/'),
        };
    }

    if (segments.length < 4) return null; // A file straight in the folder of the category is not an item.
    return {
        category,
        unitPath: segments.slice(0, 3).join('/'),
    };
}

/** True for the files people write, as opposed to the ones generated by the server. */
export function isInCategory(relPath: string, categories: ISyncCategories): boolean {
    const segments = relPath.split('/');
    return segments[0] === 'src' && segments.length > 2 && categories.all.has(segments[1]);
}

export function planFullSync(input: ISyncPlanInput): ISyncPlan {
    const { local, server, base, categories } = input;
    const isFirstSync = !base;

    const plan: ISyncPlan = {
        writeLocal: [],
        deleteLocal: [],
        backupLocal: [],
        backupServer: [],
        pushUnits: [],
        deleteUnits: [],
        restoredUnits: [],
        conflicts: [],
        base: new Map(),
    };

    const filesOfUnits: Map<string, { unit: IUnitRef; relPaths: string[] }> = new Map();
    const serverOwned: string[] = [];
    for (const relPath of new Set([...local.keys(), ...server.keys(), ...(base ? base.keys() : [])])) {
        const unit = getUnitOfPath(relPath, categories);
        if (!unit) {
            serverOwned.push(relPath);
            continue;
        }
        let filesOfUnit = filesOfUnits.get(unit.unitPath);
        if (!filesOfUnit) {
            filesOfUnit = {
                unit,
                relPaths: [],
            };
            filesOfUnits.set(unit.unitPath, filesOfUnit);
        }
        filesOfUnit.relPaths.push(relPath);
    }

    for (const relPath of serverOwned) planServerOwnedFile(plan, input, relPath);

    const deletionCandidates: IUnitRef[] = [];
    for (const { unit, relPaths } of filesOfUnits.values()) {
        const isDeletionCandidate = planUnit(plan, input, unit, relPaths.map(relPath => getFileDecision(relPath, local, server, base, isFirstSync)));
        if (isDeletionCandidate) deletionCandidates.push(unit);
    }

    const localHasAnyUnit = [...local.keys()].some(relPath => !!getUnitOfPath(relPath, categories));
    const { allowed, refused } = guardUnitDeletions(deletionCandidates, getUnitsOfBase(base, categories), localHasAnyUnit, input.maxUnitDeletions, categories);
    for (const unit of allowed) {
        plan.deleteUnits.push(unit);
        for (const relPath of filesOfUnits.get(unit.unitPath).relPaths) {
            if (server.has(relPath)) plan.backupServer.push(relPath);
            if (base?.has(relPath)) plan.base.set(relPath, base.get(relPath)); // until the server confirms the deletion.
        }
    }
    for (const unit of refused) {
        plan.restoredUnits.push(unit);
        for (const relPath of filesOfUnits.get(unit.unitPath).relPaths) {
            const serverFile = server.get(relPath);
            if (!serverFile) continue;
            plan.writeLocal.push(relPath);
            plan.base.set(relPath, serverFile.hash);
        }
    }

    return plan;
}

/**
 * Checks items deleted locally before they are deleted on the server, the ones which fail it are written back instead.
 * Deleting a folder is also what an accident looks like (a wrong "rm -rf", a checkout of an old branch, a folder the
 * local client was pointed at by mistake), and a deletion on the server takes whatever the hooks of the item clean up
 * along with it. So only the deletions which look deliberate go through :
 *  - never when no item is left locally at all,
 *  - never more than "maxUnitDeletions" items at once,
 *  - never every item of a category which had more than one.
 * Categories which can not be deleted (the admin user) are always written back.
 */
export function guardUnitDeletions(
    candidates: IUnitRef[],
    unitsOfBaseByCategory: Map<string, Set<string>>,
    localHasAnyUnit: boolean,
    maxUnitDeletions: number,
    categories: ISyncCategories,
): { allowed: IUnitRef[]; refused: IUnitRef[] } {
    const deletable = candidates.filter(unit => categories.deletable.has(unit.category));
    const refused = candidates.filter(unit => !categories.deletable.has(unit.category));
    if (!deletable.length) {
        return {
            allowed: [],
            refused,
        };
    }

    if (!localHasAnyUnit || deletable.length > maxUnitDeletions) {
        return {
            allowed: [],
            refused: candidates,
        };
    }

    const deletedByCategory: Map<string, number> = new Map();
    for (const unit of deletable) deletedByCategory.set(unit.category, (deletedByCategory.get(unit.category) || 0) + 1);

    const allowed: IUnitRef[] = [];
    for (const unit of deletable) {
        const unitsOfCategory = unitsOfBaseByCategory.get(unit.category)?.size || 0;
        if (unitsOfCategory > 1 && deletedByCategory.get(unit.category) >= unitsOfCategory) refused.push(unit);
        else allowed.push(unit);
    }
    return {
        allowed,
        refused,
    };
}

export function getUnitsOfBase(base: Map<string, string> | null, categories: ISyncCategories): Map<string, Set<string>> {
    const unitsByCategory: Map<string, Set<string>> = new Map();
    for (const relPath of base ? base.keys() : []) {
        const unit = getUnitOfPath(relPath, categories);
        if (!unit) continue;
        if (!unitsByCategory.has(unit.category)) unitsByCategory.set(unit.category, new Set());
        unitsByCategory.get(unit.category).add(unit.unitPath);
    }
    return unitsByCategory;
}

/**
 * Files the server sends on its own, when an item is saved in the browser, overwrite the local ones as they always did.
 * Returned are the local files which hold a change the server never saw, so they can be backed up before that.
 * "receivedUnits" are the items whose local version is the one the server confirmed receiving : the server already has
 * that change, what it sends now is newer.
 */
export function getLocalChangesOverwrittenByServer(
    incoming: Map<string, string>,
    local: Map<string, string>,
    base: Map<string, string> | null,
    categories: ISyncCategories,
    receivedUnits: Set<string> = new Set(),
): string[] {
    const overwritten: string[] = [];
    for (const [relPath, incomingHash] of incoming) {
        const localHash = local.get(relPath);
        if (localHash === undefined || localHash === incomingHash || !isInCategory(relPath, categories)) continue;
        if (base && localHash === base.get(relPath)) continue; // unchanged since the last sync, nothing of it is lost.
        if (receivedUnits.has(getUnitOfPath(relPath, categories)?.unitPath)) continue;
        overwritten.push(relPath);
    }
    return overwritten;
}

function getFileDecision(relPath: string, local: Map<string, ISyncFileState>, server: Map<string, ISyncFileState>, base: Map<string, string> | null, isFirstSync: boolean): IFileDecision {
    const decision: IFileDecision = {
        relPath,
        localHash: local.get(relPath)?.hash,
        serverHash: server.get(relPath)?.hash,
        baseHash: base?.get(relPath),
        kind: 'same',
    };

    if (decision.localHash === decision.serverHash) decision.kind = 'same';
    else if (isFirstSync) decision.kind = 'conflict';
    else {
        const isLocalChanged = decision.localHash !== decision.baseHash;
        const isServerChanged = decision.serverHash !== decision.baseHash;
        if (!isLocalChanged) decision.kind = 'pull';
        else if (!isServerChanged) decision.kind = 'local';
        else decision.kind = 'conflict';
    }
    return decision;
}

/** Generated files & the files of the categories which are not merged : the server is the only one writing them. */
function planServerOwnedFile(plan: ISyncPlan, input: ISyncPlanInput, relPath: string) {
    const localHash = input.local.get(relPath)?.hash;
    const serverHash = input.server.get(relPath)?.hash;
    const baseHash = input.base?.get(relPath);

    if (localHash !== serverHash) {
        if (serverHash !== undefined) plan.writeLocal.push(relPath);
        else plan.deleteLocal.push(relPath);
        if (localHash !== undefined && localHash !== baseHash && isInCategory(relPath, input.categories)) plan.backupLocal.push(relPath);
    }
    if (serverHash !== undefined) plan.base.set(relPath, serverHash);
}

/** Returns true when the whole folder of the item was deleted locally & nothing else happened to it since the last sync. */
function planUnit(plan: ISyncPlan, input: ISyncPlanInput, unit: IUnitRef, files: IFileDecision[]): boolean {
    const isFirstSync = !input.base;
    const pull = (file: IFileDecision, withBackup: boolean) => {
        if (file.serverHash !== undefined) plan.writeLocal.push(file.relPath);
        else plan.deleteLocal.push(file.relPath);
        if (withBackup && file.localHash !== undefined && file.localHash !== file.baseHash) plan.backupLocal.push(file.relPath);
    };
    const keepServerAsBase = () => {
        for (const file of files) if (file.serverHash !== undefined) plan.base.set(file.relPath, file.serverHash);
    };

    const differing = files.filter(file => file.kind !== 'same');
    if (!differing.length) {
        keepServerAsBase();
        return false;
    }

    const hasLocal = files.some(file => file.localHash !== undefined);
    const isServerChanged = files.some(file => file.serverHash !== file.baseHash);

    // The server lost it, or never had it : sent again, whatever the last sync knew of it.
    if (hasLocal && input.unsaved?.has(unit.unitPath) && files.every(file => file.serverHash === undefined)) {
        plan.pushUnits.push(unit);
        return false;
    }

    // What is on the disk is exactly what the server confirmed receiving, so the server version is its outcome : the
    // server may have tidied it (trimmed the code, written the yaml its own way) or somebody changed it after that.
    // Either way it is taken as it is, & it is no loss of a local change, so nothing is backed up.
    const localUnitHash = hasLocal ? hashUnit(new Map(files.filter(file => file.localHash !== undefined).map(file => [file.relPath, file.localHash]))) : undefined;
    if (!isFirstSync && localUnitHash && input.pushed.get(unit.unitPath) === localUnitHash && isServerChanged) {
        for (const file of differing) pull(file, false);
        keepServerAsBase();
        return false;
    }

    const conflicts = differing.filter(file => file.kind === 'conflict');
    if (conflicts.length) {
        const newerSide = isFirstSync ? null : getNewerSide(files, input);
        const winner = newerSide || 'server';
        for (const file of conflicts) file.kind = winner === 'local' ? 'local' : 'pull';
        if (!isFirstSync) {
            plan.conflicts.push({
                unit,
                winner,
                isWinnerNewer: !!newerSide,
            });
        }
    }

    const localChanges = differing.filter(file => file.kind === 'local');

    // The whole folder is gone locally.
    if (!hasLocal) {
        if (localChanges.length && !isServerChanged) return true; // deleted locally, untouched on the server : see "guardUnitDeletions".
        for (const file of differing) pull(file, true); // The server changed it after it was deleted locally, keep the newer one.
        keepServerAsBase();
        return false;
    }

    // Files of an item which lost some of its files & did not change otherwise were lost, not removed on purpose : a
    // removed hook or version also changes the yaml of the item. Sent as it is, the item would lose that code on the
    // server as well, so the missing files are written back. A website is the files it has : one taken away is gone.
    const isLooseFiles = !!input.categories.looseFiles?.has(unit.category);
    if (localChanges.length && !isLooseFiles && localChanges.every(file => file.localHash === undefined)) {
        for (const file of localChanges) file.kind = 'pull';
    }

    if (!differing.some(file => file.kind === 'local')) {
        for (const file of differing) pull(file, true);
        keepServerAsBase();
        return false;
    }

    // Sent to the server as a whole folder. The files only the server changed are written first, so the folder which is
    // sent carries the changes of both sides.
    plan.pushUnits.push(unit);
    for (const file of differing) {
        if (file.kind === 'pull') pull(file, true);
        else if (file.serverHash !== undefined && file.serverHash !== file.baseHash) plan.backupServer.push(file.relPath); // a newer local change replaces it.
    }
    for (const file of files) {
        // The server does not have the local version of the files which are sent, so they keep their old base until the
        // next full sync tells how it went. Every other file is the same on both sides now.
        const baseHash = file.kind === 'local' ? file.baseHash : file.serverHash;
        if (baseHash !== undefined) plan.base.set(file.relPath, baseHash);
    }
    return false;
}

/**
 * Both sides changed the item since the last sync. The local change is dated by the newest of the files which changed
 * locally, the server change by "updatedAt" of the row. Null when either of them is not known : the server wins then,
 * its version is kept & the local one is backed up.
 */
function getNewerSide(files: IFileDecision[], input: ISyncPlanInput): 'local' | 'server' | null {
    let localTime: number;
    for (const file of files) {
        if (file.localHash === undefined || file.localHash === file.baseHash) continue;
        const mtimeMs = input.local.get(file.relPath)?.mtimeMs;
        if (mtimeMs !== undefined && (localTime === undefined || mtimeMs > localTime)) localTime = mtimeMs;
    }

    let serverTime: number;
    for (const file of files) {
        const updatedAt = input.server.get(file.relPath)?.updatedAt;
        if (updatedAt !== undefined && (serverTime === undefined || updatedAt > serverTime)) serverTime = updatedAt;
    }

    if (localTime === undefined || serverTime === undefined) return null;
    return localTime + input.clockOffsetMs > serverTime ? 'local' : 'server';
}
