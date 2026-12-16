/**
 * The files of a website as a tree, and what the operations of the tree need : paths, names, where a file may go,
 * what a new file starts as. Plain functions without Angular : `tests/ssr/ssr-tree.test.js` runs them.
 */

/** A folder or a file of the tree. */
export interface ISsrTreeNode {
    name: string;
    /** From the root of the website : `pages/blog/index.tsx`. */
    path: string;
    folder: boolean;
    /** 0 for the folders and files of the root. */
    depth: number;
    children: ISsrTreeNode[];
    /** The file, as the website lists it. */
    file?: { path: string; size?: number; error?: string | null };
    /** A folder no file is in yet : made in the panel, kept in this browser until a file goes into it. */
    empty?: boolean;
}

/** The folders a website is made of, in the order the tree shows them at its root. */
export const ROOT_ORDER = ['pages', 'components', 'lib', 'data', 'public'];

/** The folder of a path : `pages/blog` for `pages/blog/index.tsx`, `''` for a file of the root. */
export function parentOf(path: string): string {
    const at = path.lastIndexOf('/');
    return at < 0 ? '' : path.slice(0, at);
}

/** The last part of a path : `index.tsx` for `pages/blog/index.tsx`. */
export function nameOf(path: string): string {
    return path.slice(path.lastIndexOf('/') + 1);
}

/** A name in a folder : `pages/about.tsx`, or `about.tsx` in the root (`''`). */
export function joinPath(folder: string, name: string): string {
    return folder ? `${folder}/${name}` : name;
}

/** Whether a path is a folder or a path below it. */
export function isInside(path: string, folder: string): boolean {
    return path === folder || path.startsWith(folder + '/');
}

/** The folders a path is in, from the root : `['pages', 'pages/blog']` for `pages/blog/index.tsx`. */
export function ancestorsOf(path: string): string[] {
    const parts = path.split('/');
    return parts.slice(0, -1).map((_, index) => parts.slice(0, index + 1).join('/'));
}

/** The path a path has after its folder (or itself) moved : `null` when the move does not take it. */
export function movedPath(path: string, from: string, to: string): string | null {
    if (path === from) return to;
    if (path.startsWith(from + '/')) return to + path.slice(from.length);
    return null;
}

/**
 * What is wrong with a path of a file or a folder : none (`''`) for a path the server takes (`store::path_problem` of
 * the server) : parts of letters, digits and `. - _ ( ) [ ] @ +` (a space inside), without `.` and `..`, 300
 * characters at most, no `/` around it.
 */
export function pathProblem(path: string): string {
    if (!path) return 'A name, please.';
    if (path.length > 300) return 'A path is 300 characters at most.';
    if (path.startsWith('/') || path.endsWith('/') || path.includes('//') || path.includes('\\')) return 'A path from the root of the website, without / around it.';
    for (const part of path.split('/')) {
        if (part === '.' || part === '..') return '. and .. are no parts of a path here.';
        if (part.trim() !== part || !/^[\p{L}\p{N}.\-_()[\]@+ ]+$/u.test(part)) return `"${part}" : letters, digits and . - _ ( ) [ ] @ + (a space inside).`;
    }
    return '';
}

/** The path of a copy which no file has : `about-copy.tsx`, then `about-copy-2.tsx`... */
export function copyPathFor(path: string, taken: (path: string) => boolean): string {
    const folder = parentOf(path);
    const name = nameOf(path);
    // The extension of a file stays at its end ; a folder, or a file without one, gets the word at its end.
    const dot = name.lastIndexOf('.');
    const [stem, extension] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    for (let count = 1; ; count++) {
        const candidate = joinPath(folder, `${stem}-copy${count === 1 ? '' : '-' + count}${extension}`);
        if (!taken(candidate)) return candidate;
    }
}

/**
 * Where a file or a folder dropped on a folder goes (`''` is the root) : `null` when it can not go there — into
 * itself, below itself, or where it is already.
 */
export function dropTarget(from: string, folder: string): string | null {
    if (folder === from || folder.startsWith(from + '/')) return null;
    if (parentOf(from) === folder) return null;
    return joinPath(folder, nameOf(from));
}

/** The template of `ISsrPageTemplate` a new file of a path starts from, by where it is and what it is ; none for the others. */
export function templateIdFor(path: string): string | null {
    const name = nameOf(path);
    if (path.startsWith('pages/')) {
        if (name === '_layout.tsx') return 'layout';
        if (name === '_middleware.ts') return 'middleware';
        if (name === '_404.tsx') return 'not-found';
        if (name === '_error.tsx') return 'error-page';
        if (/\.(tsx|jsx)$/.test(name)) return 'page';
        if (/\.(ts|js)$/.test(name)) return 'endpoint';
        return null;
    }
    if (path.startsWith('components/') && /\.(tsx|jsx)$/.test(name)) return 'component';
    if (path.startsWith('lib/') && /\.(ts|js)$/.test(name)) return 'module';
    return null;
}

/** The name a template writes for `__NAME__` : `ProductCard` for `components/product-card.tsx`. */
export function componentNameOf(path: string): string {
    const stem = nameOf(path).replace(/\.[^.]+$/, '');
    const name = stem.split(/[^A-Za-z0-9_$]+/).filter(Boolean).map((part) => part.charAt(0).toUpperCase() + part.slice(1)).join('');
    return /^[A-Za-z_$]/.test(name) ? name : 'New' + name;
}

/**
 * How code of the website imports a file : `@/components/Card` for `components/Card.tsx`, `@/data/posts.json` for
 * JSON ; `null` for a file which is not imported (the files of `public/`, a page).
 */
export function importPathOf(path: string): string | null {
    if (path.startsWith('public/') || path.startsWith('pages/')) return null;
    if (/\.(tsx?|jsx?|mts|mjs)$/.test(path)) return '@/' + path.replace(/\.(tsx?|jsx?|mts|mjs)$/, '');
    if (/\.json$/.test(path)) return '@/' + path;
    return null;
}

/**
 * The tree of the files of a website, with the empty folders made in the panel. Folders first, then the special
 * files of a folder (`_layout.tsx`), then the others ; at the root, the folders a website is made of first.
 */
export function buildTree(files: { path: string }[], emptyFolders: Iterable<string> = []): ISsrTreeNode[] {
    const root: ISsrTreeNode = { name: '', path: '', folder: true, depth: -1, children: [] };
    const place = (path: string, file?: { path: string }) => {
        const parts = path.split('/');
        let at = root;
        parts.forEach((part, index) => {
            const last = index === parts.length - 1;
            const folder = !last || !file;
            let node = at.children.find((child) => child.name === part && child.folder === folder);
            if (!node) {
                node = { name: part, path: parts.slice(0, index + 1).join('/'), folder, depth: index, children: [], file: folder ? undefined : file };
                at.children.push(node);
            }
            at = node;
        });
    };
    for (const file of files) place(file.path, file);
    for (const folder of emptyFolders) {
        if (!folder) continue;
        place(folder);
    }
    const markEmpty = (node: ISsrTreeNode): boolean => {
        // A folder is empty when no file is below it.
        if (!node.folder) return false;
        const empty = node.children.map(markEmpty).every((childEmpty) => childEmpty);
        node.empty = empty;
        return empty;
    };
    root.children.forEach(markEmpty);
    const rank = (node: ISsrTreeNode) => (node.folder ? 0 : node.name.startsWith('_') ? 1 : 2);
    const sort = (nodes: ISsrTreeNode[]) => {
        nodes.sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
        nodes.forEach((node) => sort(node.children));
    };
    sort(root.children);
    const at = (node: ISsrTreeNode) => (node.folder ? (ROOT_ORDER.indexOf(node.name) + 1 || ROOT_ORDER.length + 1) : ROOT_ORDER.length + 2);
    root.children.sort((a, b) => at(a) - at(b) || a.name.localeCompare(b.name));
    return root.children;
}

/** The nodes of a tree a search keeps : the files whose paths hold every word, with the folders they are in. */
export function filterTree(nodes: ISsrTreeNode[], search: string): ISsrTreeNode[] {
    const words = search.trim().toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return nodes;
    const keep = (node: ISsrTreeNode): ISsrTreeNode | null => {
        if (!node.folder) return words.every((word) => node.path.toLowerCase().includes(word)) ? node : null;
        const children = node.children.map(keep).filter((child): child is ISsrTreeNode => !!child);
        return children.length ? { ...node, children } : null;
    };
    return nodes.map(keep).filter((node): node is ISsrTreeNode => !!node);
}

/** The rows a tree shows, in order : every node whose folders are open. */
export function visibleRows(nodes: ISsrTreeNode[], isOpen: (folder: ISsrTreeNode) => boolean): ISsrTreeNode[] {
    const out: ISsrTreeNode[] = [];
    const walk = (list: ISsrTreeNode[]) => {
        for (const node of list) {
            out.push(node);
            if (node.folder && isOpen(node)) walk(node.children);
        }
    };
    walk(nodes);
    return out;
}

/** A size of the preview : the width and height of the page, in CSS pixels. */
export interface ISsrDevice {
    id: string;
    label: string;
    icon: string;
    width: number;
    height: number;
}

/** The sizes the preview offers ; `fill` takes the room of the panel, `custom` the size typed. */
export const DEVICES: ISsrDevice[] = [
    { id: 'fill', label: 'Fill the panel', icon: 'fas fa-expand', width: 0, height: 0 },
    { id: 'desktop', label: 'Desktop', icon: 'fas fa-desktop', width: 1440, height: 900 },
    { id: 'laptop', label: 'Laptop', icon: 'fas fa-laptop', width: 1280, height: 800 },
    { id: 'tablet', label: 'Tablet', icon: 'fas fa-tablet-alt', width: 768, height: 1024 },
    { id: 'phone', label: 'Phone', icon: 'fas fa-mobile-alt', width: 390, height: 844 },
    { id: 'small', label: 'Small phone', icon: 'fas fa-mobile', width: 360, height: 640 },
    { id: 'custom', label: 'Custom size', icon: 'fas fa-ruler-combined', width: 0, height: 0 },
];

/** The smallest and the largest side of a page of the preview, in CSS pixels. */
export const DEVICE_LIMITS = { min: 200, max: 4000 };

/** A side typed for the preview, kept between the limits ; `fallback` for what is no number. */
export function clampSide(value: unknown, fallback: number): number {
    const number = Math.round(Number(value));
    if (!Number.isFinite(number) || number <= 0) return fallback;
    return Math.min(DEVICE_LIMITS.max, Math.max(DEVICE_LIMITS.min, number));
}

/** How much a page of a size is made smaller to fit in a box (1 when it fits). */
export function fitScale(page: { width: number; height: number }, box: { width: number; height: number }): number {
    if (page.width <= 0 || page.height <= 0 || box.width <= 0 || box.height <= 0) return 1;
    return Math.min(1, box.width / page.width, box.height / page.height);
}
