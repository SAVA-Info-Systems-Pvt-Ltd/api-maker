/**
 * The names of the folders and files of the repository of an account, as the backend writes them
 * (the server : crates/am-core/src/git/kinds.rs, `folder_name` and `go_stem`).
 *
 * The repository is a project of every language the account writes code in, and a folder is a package in Go : no
 * folder has a space in its name. The folder of an item, and the files in it, are the name of the item with what is no
 * letter, digit, ".", "-" or "_" written "_" : the scheduler "Daily report" is "src/schedulers/Daily_report". A
 * repository written before has the names as they are ("src/Schedulers/Daily report").
 */

/** The name of the folder of something named `name`, and of the files in it. */
export function gitFolderName(name: string): string {
    const text = (name || '').trim().replace(/ -- /g, '--').replace(/ - /g, '-');
    let out = '';
    for (const letter of text) {
        if (/[\p{Alphabetic}\p{N}._-]/u.test(letter)) out += letter;
        else if (!out.endsWith('_')) out += '_';
    }
    // A folder of dots only is the folder itself or the one above it.
    if (text && /^\.+$/.test(out)) return '_';
    return out;
}

/**
 * The folder of a kind of item in "src" (backend : `SyncType::folder`) : the name of the kind in small letters, "_"
 * where it has a space ("Custom APIs" is "src/custom_apis").
 */
export function gitKindFolder(kind: string): string {
    if (kind === 'WebSocket events') return 'web_socket_events';
    if (kind === 'SSR Websites') return 'ssr';
    return (kind || '').toLowerCase().replace(/ /g, '_');
}

/** `path` without the folder of its kind in front of it : the folder of today, or the one of a repository written before. */
export function withoutGitKindFolder(path: string, kind: string): string {
    for (const folder of [gitKindFolder(kind), kind]) {
        if (folder && path.startsWith(folder + '/')) return path.substring(folder.length + 1);
    }
    return path;
}

/** Whether `folder` is the folder (or, without its extension, the file) of something named `name` : as it is named today, or as a repository written before names it. */
export function isGitFolderOf(folder: string, name: string): boolean {
    return folder === name || folder === gitFolderName(name);
}

/**
 * The value of a key of the first level of a YAML file, as a text ("" when it is not there) : what the YAML of a hook
 * says of it (`_id`, `name`, `hookType`). A value between quotes is read without them.
 */
export function yamlScalar(text: string, key: string): string {
    const line = (text || '').split(/\r?\n/).find(one => one.startsWith(`${key}:`));
    if (line === undefined) return '';
    const value = line.slice(key.length + 1).trim();
    if (value.length >= 2 && value.startsWith("'") && value.endsWith("'")) return value.slice(1, -1).replace(/''/g, "'");
    if (value.length >= 2 && value.startsWith('"') && value.endsWith('"')) {
        try {
            return JSON.parse(value);
        } catch (e) {
            return value.slice(1, -1);
        }
    }
    return value;
}
