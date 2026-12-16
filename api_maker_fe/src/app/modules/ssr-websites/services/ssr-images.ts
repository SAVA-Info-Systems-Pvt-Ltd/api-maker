/**
 * What the dialog which makes the images of a website smaller needs, without Angular : the settings it starts with
 * and its presets, which images a folder holds, what each would become, sizes as people read them, the totals of a
 * run, and the queue which sends the images a few at a time. `tests/ssr/ssr-images.test.js` runs them.
 *
 * The rules are the server's (the server : `crates/am-core/src/ssr/images.rs`, `crates/am-images`) : the page
 * says what an image will become before it asks, the server says what it became.
 */
import type { ISsrCompressOptions, ISsrCompressResult, ISsrImage, TSsrImageFormat } from './ssr.i';

/** The extensions of the images made smaller here. SVG has no pixels ; AVIF, TIFF and ICO are not read. */
export const IMAGE_EXTENSIONS = ['jpg', 'jpeg', 'jfif', 'png', 'webp', 'gif', 'bmp'];

/** The formats whose pixels the server reads, and the ones it writes again as themselves. */
const READ = ['JPEG', 'PNG', 'WebP', 'GIF', 'BMP'];
const WRITTEN = ['JPEG', 'PNG', 'WebP'];

/** The settings the dialog starts with : each image kept in its format, at most 1920 × 1920, quality 80. */
export function defaultCompressOptions(): ISsrCompressOptions {
    return {
        resize: true,
        maxWidth: 1920,
        maxHeight: 1920,
        quality: 80,
        format: 'keep',
        webpMode: 'auto',
        effort: 4,
        progressive: true,
        chroma: '420',
        keepIcc: true,
        reduceColors: false,
        background: '#ffffff',
        onlySmaller: true,
        replaceOriginal: true,
        updateReferences: true,
    };
}

/** A set of settings chosen in one click. */
export interface ISsrCompressPreset {
    id: string;
    label: string;
    icon: string;
    /** What it does, in a line. */
    hint: string;
    values: Partial<ISsrCompressOptions>;
}

export const COMPRESS_PRESETS: ISsrCompressPreset[] = [
    {
        id: 'balanced',
        label: 'Balanced',
        icon: 'fas fa-balance-scale',
        hint: 'Quality 80, Full HD at most : much smaller, and nobody sees the difference.',
        values: { quality: 80, resize: true, maxWidth: 1920, maxHeight: 1920, reduceColors: false, chroma: '420' },
    },
    {
        id: 'smallest',
        label: 'Smallest',
        icon: 'fas fa-feather-alt',
        hint: 'Quality 60, HD at most, the colours of a PNG reduced : the fastest pages.',
        values: { quality: 60, resize: true, maxWidth: 1280, maxHeight: 1280, reduceColors: true, chroma: '420' },
    },
    {
        id: 'quality',
        label: 'High quality',
        icon: 'fas fa-gem',
        hint: 'Quality 90, 2560 px, every colour of a JPEG kept : for photographs which are the page.',
        values: { quality: 90, resize: true, maxWidth: 2560, maxHeight: 2560, reduceColors: false, chroma: '444' },
    },
];

/** The preset whose values the settings all have, `custom` for none. */
export function presetOf(options: ISsrCompressOptions): string {
    const found = COMPRESS_PRESETS.find((preset) => Object.entries(preset.values).every(([key, value]) => (options as any)[key] === value));
    return found?.id ?? 'custom';
}

/** The boxes an image is made to fit, by the screens they are for. */
export const SIZE_PRESETS = [
    { label: '4K', side: 3840 },
    { label: 'QHD', side: 2560 },
    { label: 'Full HD', side: 1920 },
    { label: 'HD', side: 1280 },
    { label: 'Small', side: 800 },
];

/** The formats of the dialog, with what each is for. */
export const FORMATS: { id: TSsrImageFormat; label: string; hint: string }[] = [
    { id: 'keep', label: 'Keep', hint: 'Each image stays what it is : no path changes.' },
    { id: 'webp', label: 'WebP', hint: 'A quarter to a third smaller than JPEG, transparency kept : every browser shows it.' },
    { id: 'jpeg', label: 'JPEG', hint: 'Photographs, everywhere. Transparency gets the background colour.' },
    { id: 'png', label: 'PNG', hint: 'Every pixel kept : logos, screenshots, drawings.' },
];

/** The extension of a path, small letters, without its dot. */
function extensionOf(path: string): string {
    const name = path.slice(path.lastIndexOf('/') + 1);
    const dot = name.lastIndexOf('.');
    return dot < 0 ? '' : name.slice(dot + 1).toLowerCase();
}

/** Whether a path names an image made smaller here, by its extension. */
export function isImagePath(path: string): boolean {
    return IMAGE_EXTENSIONS.includes(extensionOf(path));
}

/** The format a path names, by its extension : `JPEG`, `PNG`, `WebP`, `GIF`, `BMP`, `''` for another file. */
export function formatOfPath(path: string): string {
    switch (extensionOf(path)) {
        case 'jpg': case 'jpeg': case 'jpe': case 'jfif': return 'JPEG';
        case 'png': case 'apng': return 'PNG';
        case 'webp': return 'WebP';
        case 'gif': return 'GIF';
        case 'bmp': return 'BMP';
        default: return '';
    }
}

/** The media type of an image, by its format or its path. */
export function mimeOf(formatOrPath: string): string {
    const format = READ.includes(formatOrPath) ? formatOrPath : formatOfPath(formatOrPath);
    switch (format) {
        case 'JPEG': return 'image/jpeg';
        case 'PNG': return 'image/png';
        case 'WebP': return 'image/webp';
        case 'GIF': return 'image/gif';
        case 'BMP': return 'image/bmp';
        default: return 'application/octet-stream';
    }
}

/** The format an image is written as with these settings. */
export function targetFormat(image: Pick<ISsrImage, 'format'>, options: Pick<ISsrCompressOptions, 'format'>): string {
    switch (options.format) {
        case 'webp': return 'WebP';
        case 'jpeg': return 'JPEG';
        case 'png': return 'PNG';
        default: return image.format;
    }
}

/** The extension a format is written with : `jpg`, `png`, `webp`. */
export function extensionOfFormat(format: string): string {
    return format === 'JPEG' ? 'jpg' : format.toLowerCase();
}

/** The path of an image written as another format : its extension changed, kept when it already says the format. */
export function pathAs(path: string, format: string): string {
    if (formatOfPath(path) === format) return path;
    const extension = extensionOfFormat(format);
    const at = path.lastIndexOf('/') + 1;
    const dot = path.slice(at).lastIndexOf('.');
    const stem = dot > 0 ? path.slice(0, at + dot) : path;
    return `${stem}.${extension}`;
}

/**
 * The path of a new image : the extension of its format in place of the one of an image the name has
 * (`hero-small.png` → `hero-small.webp`), added to a name without one (`hero.v2` → `hero.v2.webp`). The server's
 * `new_path_as`.
 */
export function newImagePath(path: string, format: string): string {
    return isImagePath(path) ? pathAs(path, format) : `${path}.${extensionOfFormat(format)}`;
}

/**
 * The name a new image of `path` starts with, in its folder and without its extension : its pixels when it is made
 * smaller (`hero-800x533`), `hero-compressed` when it keeps them ; `-2`, `-3`... when the path is taken.
 */
export function newImageName(path: string, format: string, size: { width: number; height: number; resized: boolean } | null, taken: (path: string) => boolean): string {
    const at = path.lastIndexOf('/') + 1;
    const folder = path.slice(0, at);
    const name = path.slice(at);
    const dot = name.lastIndexOf('.');
    const stem = dot > 0 ? name.slice(0, dot) : name;
    const base = size?.resized ? `${stem}-${size.width}x${size.height}` : `${stem}-compressed`;
    for (let count = 1; ; count++) {
        const candidate = count === 1 ? base : `${base}-${count}`;
        const full = newImagePath(folder + candidate, format);
        if (full !== path && !taken(full)) return candidate;
    }
}

/** The box of a share of an image (`50` : half of each side), at least 16 pixels a side as the server takes it. */
export function scaledBox(width: number, height: number, percent: number): { width: number; height: number } {
    const side = (length: number) => Math.min(length, Math.max(16, Math.round((length * percent) / 100)));
    return { width: side(width), height: side(height) };
}

/** The files which are below a folder : the folder itself when it is a file, those of its folders when `recursive`. */
export function imagesBelow<T extends { path: string }>(files: T[], folder: string, recursive: boolean): T[] {
    const root = folder.replace(/^\/+|\/+$/g, '');
    return files.filter((file) => {
        if (!isImagePath(file.path)) return false;
        if (!root) return recursive || !file.path.includes('/');
        if (file.path === root) return true;
        if (!file.path.startsWith(root + '/')) return false;
        return recursive || !file.path.slice(root.length + 1).includes('/');
    });
}

/** Why an image will not be made smaller with these settings, `null` when it will be tried. */
export function whyNot(image: ISsrImage, options: Pick<ISsrCompressOptions, 'format'>): string | null {
    if (image.error) return image.error;
    if (image.animated) return 'Animated : made smaller, it would lose its animation.';
    if (!READ.includes(image.format)) return `${image.format || 'This file'} is not made smaller here.`;
    if (options.format === 'keep' && !WRITTEN.includes(image.format)) {
        return `${image.format} stays ${image.format} : choose WebP, PNG or JPEG as the format to make it smaller.`;
    }
    return null;
}

/** The size an image takes to fit the box, its proportions kept : never larger, never 0. A side of 0 is no limit. */
export function fit(width: number, height: number, maxWidth?: number, maxHeight?: number): { width: number; height: number } {
    let scale = 1;
    if (maxWidth && maxWidth > 0) scale = Math.min(scale, maxWidth / Math.max(width, 1));
    if (maxHeight && maxHeight > 0) scale = Math.min(scale, maxHeight / Math.max(height, 1));
    if (scale >= 1) return { width, height };
    return {
        width: Math.min(width, Math.max(1, Math.round(width * scale))),
        height: Math.min(height, Math.max(1, Math.round(height * scale))),
    };
}

/** The pixels an image will have, `null` when its header was not read. */
export function expectedSize(image: ISsrImage, options: Pick<ISsrCompressOptions, 'resize' | 'maxWidth' | 'maxHeight'>): { width: number; height: number; resized: boolean } | null {
    if (!image.width || !image.height) return null;
    const size = options.resize ? fit(image.width, image.height, options.maxWidth, options.maxHeight) : { width: image.width, height: image.height };
    return { ...size, resized: size.width !== image.width || size.height !== image.height };
}

/** A size as people read it : `512 B`, `48.2 KB`, `3.41 MB`. */
export function formatBytes(bytes: number): string {
    const value = Math.max(0, Math.round(bytes || 0));
    if (value < 1024) return `${value} B`;
    if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
    if (value < 1024 * 1024 * 1024) return `${(value / 1024 / 1024).toFixed(2)} MB`;
    return `${(value / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

/** How much smaller, in percent with one decimal : 0 when nothing was saved (or the result is larger). */
export function savedPercent(before: number, after: number): number {
    if (!before || before <= 0 || after >= before) return 0;
    return Math.round(((before - after) / before) * 1000) / 10;
}

/** The totals of a run. */
export interface ISsrCompressTotals {
    count: number;
    before: number;
    after: number;
    saved: number;
    percent: number;
    compressed: number;
    kept: number;
    skipped: number;
    failed: number;
    written: number;
}

/** The totals of results : an image which was not made smaller counts at its size, before and after. */
export function totalsOf(results: ISsrCompressResult[]): ISsrCompressTotals {
    const totals: ISsrCompressTotals = { count: 0, before: 0, after: 0, saved: 0, percent: 0, compressed: 0, kept: 0, skipped: 0, failed: 0, written: 0 };
    for (const result of results) {
        totals.count++;
        totals.before += result.before || 0;
        totals.after += result.status === 'compressed' ? result.after : result.before || 0;
        totals[result.status]++;
        if (result.written) totals.written++;
    }
    totals.saved = Math.max(0, totals.before - totals.after);
    totals.percent = savedPercent(totals.before, totals.after);
    return totals;
}

/** The items in groups of `size` (the last one shorter). */
export function chunk<T>(items: T[], size: number): T[][] {
    const step = Math.max(1, Math.floor(size));
    const out: T[][] = [];
    for (let at = 0; at < items.length; at += step) out.push(items.slice(at, at + step));
    return out;
}

/**
 * Works on the items `concurrency` at a time, in their order, until they are done or `stopped` says to stop : an item
 * already started is finished. The work of an item handles its own errors.
 */
export async function runQueue<T>(items: T[], concurrency: number, work: (item: T) => Promise<void>, stopped: () => boolean = () => false): Promise<void> {
    let next = 0;
    const lanes = Array.from({ length: Math.max(1, Math.min(Math.floor(concurrency) || 1, items.length)) }, async () => {
        while (next < items.length && !stopped()) {
            const item = items[next++];
            await work(item);
        }
    });
    await Promise.all(lanes);
}

/** The settings as one text, the same for the same settings : what a preview is kept by. */
export function optionsKey(options: ISsrCompressOptions): string {
    return JSON.stringify(Object.keys(options).sort().map((key) => [key, (options as any)[key]]));
}

/** The address of bytes in Base64, for an `<img>`. */
export function dataUrl(base64: string, mime: string): string {
    return `data:${mime};base64,${base64}`;
}

/** What the settings write an image as, in a few words : `WebP · quality 80 · at most 1920 × 1920`. */
export function describeOptions(options: ISsrCompressOptions): string {
    const parts = [options.format === 'keep' ? 'same format' : FORMATS.find((one) => one.id === options.format)?.label ?? options.format];
    parts.push(`quality ${options.quality}`);
    parts.push(options.resize ? `at most ${options.maxWidth || '∞'} × ${options.maxHeight || '∞'}` : 'any size');
    return parts.join(' · ');
}
