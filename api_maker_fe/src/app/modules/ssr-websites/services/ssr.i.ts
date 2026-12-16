/**
 * What the routes of the SSR Websites page answer (the server : crates/am-core/src/ssr/routes.rs).
 */

/** A website, as the list shows it. */
export interface ISsrWebsite {
    _id: string;
    /** Its part of the address : `/ssr/<apiPath>/<name>`. Small letters, digits, `-` and `_`, unique in the account. */
    name: string;
    title: string;
    description?: string;
    template?: string;
    /** Whether it answers. */
    active: boolean;
    /** Grows with every change of the website or of a file. */
    version: number;
    /** `/ssr/<apiPath>/<name>/` */
    url: string;
    createdAt?: string;
    updatedAt?: string;
    files?: number;
    pages?: number;
    errors?: number;
}

/** A file of a website, as the tree shows it. */
export interface ISsrFileEntry {
    path: string;
    size: number;
    hash?: string;
    /** What the compiler refused, for code which does not compile. */
    error?: string | null;
    encoding?: 'utf8' | 'base64';
    updatedAt?: string;
}

/** A route of a website : a page or an endpoint, the path it answers. */
export interface ISsrRoute {
    path: string;
    file: string;
    kind: 'page' | 'endpoint';
    access?: string | null;
    cached?: boolean;
}

export interface ISsrProblem {
    file: string;
    message: string;
}

/** A website with its files, routes, settings and problems. */
export interface ISsrWebsiteDetails extends Omit<ISsrWebsite, 'files'> {
    files: ISsrFileEntry[];
    routes: ISsrRoute[];
    problems: ISsrProblem[];
    libraries: { libraries: ISsrLibraryEntry[] };
    config: {
        domains: string[];
        providers: string[];
        loginPath?: string | null;
        apiUser?: string | null;
        allowSys: boolean;
        read: string[];
        write: string[];
        csp: string;
    };
}

/** A file, with its content. */
export interface ISsrFile {
    path: string;
    content: string;
    encoding: 'utf8' | 'base64';
    size: number;
    error?: string | null;
    language: string;
    updatedAt?: string;
}

/** What a save answered : what the compiler said of the file, and what is wrong with the website now. */
export interface ISsrSaved {
    path: string;
    error: string | null;
    problems: ISsrProblem[];
    version: number;
}

/** A website a new website starts from. */
export interface ISsrWebsiteTemplate {
    id: string;
    title: string;
    description: string;
    category: string;
    features: string[];
    libraries: string[];
    needs: string;
    files: number;
    /** The pages worth opening first. */
    try: string[];
}

/** A file a new file starts as. */
export interface ISsrPageTemplate {
    id: string;
    title: string;
    description: string;
    kind: 'Page' | 'Layout' | 'Endpoint' | 'Component' | 'Code';
    file: string;
    /** Where it goes : `pages/new-page.tsx`, `components/__NAME__.tsx`. */
    suggested: string;
    content: string;
}

export interface ISsrTemplates {
    websites: ISsrWebsiteTemplate[];
    pages: ISsrPageTemplate[];
}

/** A UI library of the catalog. */
export interface ISsrKnownLibrary {
    id: string;
    package: string;
    title: string;
    category: string;
    homepage: string;
    description: string;
    version: string;
    files: { path: string; integrity: string }[];
    csp?: Record<string, string[]>;
    example: string;
}

export interface ISsrCatalog {
    cdn: string;
    libraries: ISsrKnownLibrary[];
}

/** An entry of `libraries.json`. */
export interface ISsrLibraryEntry {
    id?: string;
    package?: string;
    version?: string;
    files?: (string | { path: string; integrity?: string; type?: string })[];
    url?: string;
    type?: string;
    integrity?: string;
    pages?: string[];
    enabled?: boolean;
    selfHost?: boolean;
}

/** An image of a website, as the header of its file says (`images`) : no pixel of it is read. */
export interface ISsrImage {
    path: string;
    /** In bytes. */
    size: number;
    /** `JPEG`, `PNG`, `WebP`, `GIF`, `BMP`. */
    format: string;
    width?: number;
    height?: number;
    hasAlpha?: boolean;
    /** More than one frame : left as it is. */
    animated?: boolean;
    /** Stored without loss : PNG, GIF, BMP, a lossless WebP. */
    lossless?: boolean;
    /** Why its header can not be read. */
    error?: string;
    updatedAt?: string;
}

/** The images below a folder : `total` counts them all, `images` lists the first 2 000. */
export interface ISsrImageList {
    images: ISsrImage[];
    total: number;
}

/** How the images are made smaller : the settings of the dialog, sent as `options` of `compress-images`. */
export interface ISsrCompressOptions {
    /** Made to fit `maxWidth` × `maxHeight`, never larger, the proportions kept. */
    resize: boolean;
    maxWidth: number;
    maxHeight: number;
    /** 1 to 100 : JPEG and lossy WebP. */
    quality: number;
    /** `keep` writes each image as what it is ; the others change the extension of the file. */
    format: TSsrImageFormat;
    webpMode: 'auto' | 'lossy' | 'lossless';
    /** 0 (fast) to 6 (smallest) : how hard libwebp works. */
    effort: number;
    progressive: boolean;
    /** How much of the colour a JPEG keeps : 4:2:0, 4:2:2, 4:4:4. */
    chroma: '420' | '422' | '444';
    /** The colour profile of a JPEG is written into the result. */
    keepIcc: boolean;
    /** A PNG of more than 256 colours gets a palette of 256 : much smaller, with some loss. */
    reduceColors: boolean;
    /** What transparent pixels become in a JPEG : `#rrggbb`. */
    background: string;
    /** A result which is not smaller is not written. */
    onlySmaller: boolean;
    /** An image written as another format replaces its original. */
    replaceOriginal: boolean;
    /** The texts which name an image written as another format name the new file. */
    updateReferences: boolean;
}

export type TSsrImageFormat = 'keep' | 'webp' | 'jpeg' | 'png';

/** What became of an image : smaller (`compressed`), not smaller (`kept`), not made smaller (`skipped`), or broken. */
export type TSsrCompressStatus = 'compressed' | 'kept' | 'skipped' | 'failed';

/** One image of `compress-images`. Sizes in bytes ; `after` is `before` when nothing was made. */
export interface ISsrCompressResult {
    path: string;
    /** Its path once written : another extension when it was written as another format. */
    newPath: string;
    status: TSsrCompressStatus;
    reason?: string | null;
    before: number;
    after: number;
    saved: number;
    format?: string | null;
    newFormat?: string;
    width?: number;
    height?: number;
    newWidth?: number;
    newHeight?: number;
    lossless?: boolean;
    resized?: boolean;
    /** Turned upright as its EXIF said. */
    turned?: boolean;
    /** EXIF (and its GPS position), XMP, IPTC : gone. */
    metadataRemoved?: boolean;
    /** Written into the website ; false for a trial. */
    written: boolean;
    /** Taken from the trial which made it a moment ago. */
    cached?: boolean;
    /** The result, Base64, when the preview of one image was asked. */
    preview?: string;
    mime?: string;
}

export interface ISsrCompressAnswer {
    results: ISsrCompressResult[];
    /** The texts which named an image written as another format, changed to name the new file. */
    references: { path: string; count: number }[];
    /** Originals taken away. */
    removed: number;
}
