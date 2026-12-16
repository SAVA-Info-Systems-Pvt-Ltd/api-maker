import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { IAPIResponse } from '../../../../assets/schema-types/types';
import { environment } from '../../../../environments/environment';
import { EModelApiPaths } from '../../../enums/shared/EAPIId';
import { IGitFileHistory } from '../../../interfaces/shared/git/IGitFileHistory';
import { IUser } from '../../../interfaces/shared/models/IUser';
import {
    ISsrCatalog,
    ISsrCompressAnswer,
    ISsrCompressOptions,
    ISsrFile,
    ISsrImageList,
    ISsrLibraryEntry,
    ISsrSaved,
    ISsrTemplates,
    ISsrWebsite,
    ISsrWebsiteDetails,
} from './ssr.i';

/** The language of the editor for a file of a website, by its extension. */
export function ssrLanguageOf(path: string): string {
    const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase();
    switch (extension) {
    case 'ts': case 'tsx': case 'mts': return 'typescript';
    case 'js': case 'jsx': case 'mjs': case 'cjs': return 'javascript';
    case 'json': case 'webmanifest': case 'map': return 'json';
    case 'css': return 'css';
    case 'scss': return 'scss';
    case 'html': case 'htm': case 'svg': return 'html';
    case 'md': return 'markdown';
    case 'xml': return 'xml';
    case 'yaml': case 'yml': return 'yaml';
    default: return 'plaintext';
    }
}

/** Whether a file of a website is code or JSON the editor resolves imports with (the files of `public/` go to the browser as they are). */
export function isSsrSource(path: string): boolean {
    return /\.(tsx?|jsx?|json)$/.test(path) && !path.startsWith('public/');
}

/** TSX as the server compiles it : JSX kept for the server, `@/` the root of the website. A file is the model `file:///<path>`. */
export const SSR_COMPILER_OPTIONS = {
    target: 99,
    module: 99,
    moduleResolution: 2,
    jsx: 1,
    allowJs: true,
    allowNonTsExtensions: true,
    esModuleInterop: true,
    resolveJsonModule: true,
    strict: false,
    noEmit: true,
    skipLibCheck: true,
    baseUrl: 'file:///',
    paths: { '@/*': ['*'] },
    lib: ['esnext', 'dom'],
};

/**
 * What the editor of a file of a website is given : the declarations of `am-ssr` (`types`) and the other files of the
 * website (`sources`), JSON too : an import of `@/data/posts.json` gets the type of its content. The file in the
 * editor (`current`) is its model, not one of these.
 */
export function ssrEditorLibs(types: string, sources: Record<string, string>, current?: string): { content: string; filePath: string }[] {
    const libs: { content: string; filePath: string }[] = [];
    if (types) {
        libs.push({
            content: types,
            filePath: 'file:///node_modules/@types/am-ssr/index.d.ts',
        });
    }
    libs.push({
        content: "declare module '*.json' { const value: any; export default value; }\ndeclare module '*.css';\n",
        filePath: 'file:///node_modules/@types/am-ssr-assets/index.d.ts',
    });
    for (const [path, content] of Object.entries(sources)) {
        if (path === current) continue;
        libs.push({
            content,
            filePath: 'file:///' + path,
        });
    }
    return libs;
}

/**
 * The routes of the SSR Websites page : `POST /api/sites/ssr/:apiPath/<name>`, for the account of the person.
 */
@Injectable({ providedIn: 'root' })
export class SsrS {
    /** The templates and the catalog of libraries are the same for the life of the page : asked once. */
    private templatesKept?: Promise<ISsrTemplates>;
    private catalogKept?: Promise<ISsrCatalog>;
    private typesKept?: Promise<string>;

    constructor(private http: HttpClient, private authCS: AuthCS<IUser>) {
    }

    private async post<T>(name: string, body: object = {}): Promise<T> {
        const apiPath = this.authCS.getUserPath();
        const url = environment.BE_HOST_PORT_SITES + `${EModelApiPaths.SSR}/${apiPath}/${name}`;
        const resp = await this.http.post<IAPIResponse<T>>(url, body).toPromise();
        return resp.data;
    }

    list(): Promise<ISsrWebsite[]> {
        return this.post('list');
    }

    get(website: string): Promise<ISsrWebsiteDetails> {
        return this.post('get', { website });
    }

    create(body: { name: string; title: string; description?: string; template: string }): Promise<ISsrWebsiteDetails> {
        return this.post('create', body);
    }

    update(website: string, changes: { title?: string; description?: string; active?: boolean; name?: string }): Promise<ISsrWebsite> {
        return this.post('update', { website, ...changes });
    }

    remove(website: string): Promise<void> {
        return this.post('remove', { website });
    }

    duplicate(website: string, name: string): Promise<ISsrWebsite> {
        return this.post('duplicate', { website, name });
    }

    file(website: string, path: string): Promise<ISsrFile> {
        return this.post('file', { website, path });
    }

    /** The texts of the code and of the JSON of a website, by their paths : the editor resolves imports with them. */
    async sources(website: string): Promise<Record<string, string>> {
        const answer = await this.post<{ files: Record<string, string> }>('sources', { website });
        return answer.files ?? {};
    }

    /** Saves a text, or the bytes of a file as Base64 (an image, a font). */
    saveFile(website: string, path: string, content: { text?: string; base64?: string }): Promise<ISsrSaved> {
        const body: any = { website, path };
        if (content.base64 !== undefined) body.base64 = content.base64;
        else body.content = content.text ?? '';
        return this.post('save-file', body);
    }

    /** Removes a file, or a folder and every file below it. */
    removeFile(website: string, path: string): Promise<{ removed: number }> {
        return this.post('remove-file', { website, path });
    }

    /** Moves a file, or a folder and every file below it. */
    moveFile(website: string, from: string, to: string): Promise<{ moved: number }> {
        return this.post('move-file', { website, from, to });
    }

    /** Copies a file, or a folder and every file below it : the copies are compiled at their own paths. */
    copyFile(website: string, from: string, to: string): Promise<{ copied: number }> {
        return this.post('copy-file', { website, from, to });
    }

    templates(): Promise<ISsrTemplates> {
        this.templatesKept ??= this.post<ISsrTemplates>('templates').catch((error) => {
            this.templatesKept = undefined;
            throw error;
        });
        return this.templatesKept;
    }

    /** The address of the preview of a page : with a pass for the person, which the website keeps in a cookie. */
    async previewUrl(website: string, path: string): Promise<{ url: string; public: string }> {
        const made = await this.post<{ url: string; public: string }>('preview', { website, path });
        return { url: environment.BE_HOST_PORT + made.url, public: environment.BE_HOST_PORT + made.public };
    }

    /**
     * The base path of a website : `/ssr/<apiPath>/<name>`. A website answers after the path of its account, as the
     * APIs of the account do ; its name is unique in the account.
     */
    basePath(name: string): string {
        return `/ssr/${encodeURIComponent(this.authCS.getUserPath() ?? '')}/${name}`;
    }

    /** The address of a page as visitors open it (without the pass of the preview). */
    publicUrl(name: string, path = '/'): string {
        return `${environment.BE_HOST_PORT}${this.basePath(name)}${path.startsWith('/') ? path : '/' + path}`;
    }

    catalog(): Promise<ISsrCatalog> {
        this.catalogKept ??= this.post<ISsrCatalog>('libraries').catch((error) => {
            this.catalogKept = undefined;
            throw error;
        });
        return this.catalogKept;
    }

    /** Adds a library to `libraries.json` (in place of the entry of the same library), its files copied for `selfHost`. */
    addLibrary(website: string, entry: ISsrLibraryEntry): Promise<{ libraries: { libraries: ISsrLibraryEntry[] }; copied: string[] }> {
        return this.post('add-library', { website, ...entry });
    }

    /** The declarations of the module `am-ssr` and of JSX, for the editor. */
    types(): Promise<string> {
        this.typesKept ??= this.post<{ amSsr: string }>('types').then((types) => types.amSsr).catch((error) => {
            this.typesKept = undefined;
            throw error;
        });
        return this.typesKept;
    }

    stats(): Promise<any> {
        return this.post('stats');
    }

    /**
     * Every version git has of a file, a folder (`path`), or the whole website (`''`), newest first, with what the
     * website has now : what the history dialog of the panel reads. `depth` is how many commits are read.
     */
    fileHistory(website: string, path: string, depth?: number): Promise<IGitFileHistory> {
        return this.post('file-history', { website, path, depth });
    }

    /** Puts a file, a folder or the whole website back as a commit has it, and answers the history then. */
    revertFile(website: string, path: string, oid: string, depth?: number): Promise<IGitFileHistory> {
        return this.post('revert-file', { website, path, oid, depth });
    }

    /** The images below a folder (or one file, or the whole website for `''`), with their formats and pixels. */
    images(website: string, folder = '', recursive = true): Promise<ISsrImageList> {
        return this.post('images', { website, folder, recursive });
    }

    /**
     * Makes images smaller : for good, or as a trial (`dryRun`, nothing is written) ; `preview` answers the bytes
     * of the result of one image. A few images a request : the page shows each result as it comes. `saveAs` writes
     * the result of one image as a new file (its extension the one of its format), the original as it is.
     */
    compressImages(website: string, paths: string[], options: ISsrCompressOptions, run: { dryRun?: boolean; preview?: boolean; saveAs?: string } = {}): Promise<ISsrCompressAnswer> {
        const saveAs = run.saveAs ? { saveAs: run.saveAs } : {};
        return this.post('compress-images', { website, paths, options, dryRun: !!run.dryRun, preview: !!run.preview, ...saveAs });
    }
}
