#!/usr/bin/env node
/**
 * Makes the links of common/ into src/ : the code of common/ reads the assets, the enums and the interfaces of src/
 * through them.
 *
 *   node scripts/links.js
 *
 * `pnpm install` runs it, and so do the scripts which start, build and test the panel : a link which is there stays as
 * it is.
 *
 * The links are not in Git (.gitignore). Git for Windows, unless it is told to make links (`core.symlinks`), writes a
 * small text file in place of each, and nothing builds. Made here, they are junctions on Windows, which need no rights
 * of an administrator.
 */

const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');

/** The links, each with the folder it leads to. */
const LINKS = {
    'common/assets': 'src/assets',
    'common/app/enums/shared': 'src/app/enums/shared',
    'common/app/interfaces/shared': 'src/app/interfaces/shared',
};

/** Whether `link` leads to `folder` already. */
function leadsTo(link, folder) {
    try {
        return fs.realpathSync.native(link) === fs.realpathSync.native(folder);
    } catch {
        return false; // nothing is there, or a link to a place which is gone
    }
}

/** Makes the links of the repository at `root` which are missing or lead somewhere else. Gives a line for each. */
function makeLinks(root = ROOT) {
    const lines = [];
    for (const [name, folder] of Object.entries(LINKS)) {
        const link = path.join(root, name);
        const target = path.join(root, folder);
        if (leadsTo(link, target)) continue;
        const found = fs.lstatSync(link, { throwIfNoEntry: false });
        if (found && !found.isSymbolicLink()) {
            // A folder or a file somebody put there : it is theirs.
            lines.push(`${name} is no link to ${folder} : it is left as it is`);
            continue;
        }
        // A junction holds the whole path of its folder : it leads to the old place once the repository was moved.
        if (found) fs.unlinkSync(link);
        fs.mkdirSync(path.dirname(link), { recursive: true });
        // `junction` counts on Windows only. The path is relative to the link : Node.js makes it whole for a junction.
        fs.symlinkSync(path.relative(path.dirname(link), target), link, 'junction');
        lines.push(`${name} is a link to ${folder} now`);
    }
    return lines;
}

if (require.main === module) makeLinks().forEach(line => console.log(line));

module.exports = { LINKS, makeLinks };
