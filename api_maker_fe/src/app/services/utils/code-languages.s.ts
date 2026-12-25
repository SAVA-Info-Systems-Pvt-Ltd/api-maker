import { Injectable } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { cmAction, cmStrong, confirmMessage } from '../../../../common/app/utils/confirm-message';
import { MonacoEditorProxy } from '../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { MonacoCS } from '../../../../common/app/services/monaco-c.s';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { IUser } from '../../interfaces/shared/models/IUser';
import { environment } from '../../../environments/environment';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { IDefaultContentQuery_P } from '../../interfaces/shared/IDefaultContent';
import { ESandboxFamily, ISandboxCatalog } from '../../interfaces/shared/models/ISandbox';
import { InstanceS } from '../models/instance.s';
import { SandboxS } from '../models/sandbox.s';

/** A runtime code of a language can run on. */
export interface ICodeRuntime {
    /** What the code is saved with (`codeRuntime`) : `node`, `bun`, `deno`. */
    name: string;
    label: string;
}

/** A language code of an account can be written in. */
export interface ICodeLanguage {
    /** What the code is saved as (`codeLanguage`). */
    language: string;
    label: string;
    /** The language of the code editors. */
    editor: string;
    family: ESandboxFamily;
    /** What a new piece of code starts as. `null` for TypeScript : each kind of code has its own default. */
    template: string | null;
    /** The runtimes which run the language : Node.js, Bun and Deno for TypeScript. */
    runtimes: ICodeRuntime[];
    /** The runtime of the language when neither the code nor the settings of the account name one. */
    defaultRuntime: string;
}

/** The language of code which names none. */
export const DEFAULT_CODE_LANGUAGE = 'typescript';

/** The label of the language of code which is no TypeScript or JavaScript : empty for those, which is what code is. */
export function otherLanguageLabel(codeLanguage?: string): string {
    const language = (codeLanguage || '').toLowerCase();
    if (!language || language === DEFAULT_CODE_LANGUAGE || language === 'javascript') return '';
    return language;
}

/** What a person calls a runtime, by its `codeRuntime`. */
const RUNTIME_LABELS: { [runtime: string]: string } = {
    node: 'Node.js',
    bun: 'Bun',
    deno: 'Deno',
};

/** The family of each language, and the runtimes of each family with the one code runs on unless something says another first : what the backend answers too, known here so a list shows its languages at once. */
const FAMILY_OF_LANGUAGE: { [language: string]: ESandboxFamily } = {
    typescript: 'javascript',
    javascript: 'javascript',
};
const RUNTIMES_OF_FAMILY: { [family in ESandboxFamily]: string[] } = {
    javascript: ['node', 'bun', 'deno'],
};

/** The `codeLanguage` of a piece of code as it is compared and shown : TypeScript for code which names none. */
export function languageOf(codeLanguage?: string): string {
    return (codeLanguage || DEFAULT_CODE_LANGUAGE).toLowerCase();
}

/** What a person calls a language (`TypeScript`, `JavaScript`) : TypeScript for code which names none. */
export function languageLabel(codeLanguage?: string): string {
    const language = languageOf(codeLanguage);
    if (language === DEFAULT_CODE_LANGUAGE) return 'TypeScript';
    if (language === 'javascript') return 'JavaScript';
    return language;
}

/** What a person calls a runtime (`Node.js`, `Bun`). */
export function runtimeLabel(codeRuntime?: string): string {
    const runtime = (codeRuntime || '').toLowerCase();
    return RUNTIME_LABELS[runtime] || runtime;
}

/** The family of a language : its code runs on the runtimes of its family only. */
export function familyOfLanguage(codeLanguage?: string): ESandboxFamily {
    return FAMILY_OF_LANGUAGE[languageOf(codeLanguage)] || 'javascript';
}

/** The runtimes of the family of a language, the default one first. */
export function runtimesOfLanguage(codeLanguage?: string): string[] {
    return RUNTIMES_OF_FAMILY[familyOfLanguage(codeLanguage)] || [];
}

/** What a piece of code names its language and its runtime with, whatever holds it (an API, a hook). */
export interface ICodeWritten {
    codeLanguage?: string;
    codeRuntime?: string;
}

/**
 * The kinds of APIs of the API testing page whose items hold code of their own, written in a language and run on a
 * runtime, which their lists send (`codeLanguage`, `codeRuntime`, absent for TypeScript on the runtime of the
 * settings).
 */
const CATEGORIES_WITH_CODE: string[] = [
    EAPICategory.CUSTOM_APIS,
    EAPICategory.EVENTS,
    EAPICategory.SCHEDULERS,
    EAPICategory.MIGRATION_SCRIPT,
    EAPICategory.PROCESS_INITIALIZER,
    EAPICategory.TOKEN_GENERATORS,
    EAPICategory.INSTANCE_HOOKS,
    EAPICategory.DATABASE_HOOKS,
    EAPICategory.COLLECTION_HOOKS,
];

/**
 * Whether the APIs of a kind (`EAPICategory`) hold code of their own, so their language and their runtime are shown.
 * The kind decides, not the item : the APIs of a table and the system APIs have no code of their own, yet once one is
 * chosen it gets a `code` (the empty code of its only version).
 */
export function holdsCode(category: string | undefined): boolean {
    return !!category && CATEGORIES_WITH_CODE.includes(category);
}

/**
 * The language and the runtime a piece of code has to be written in, because of other code it runs with : the code
 * of an API and all its hooks are one language on one runtime (they run in one sandbox, one after the other, for
 * one request).
 */
export interface ICodeLanguageInForce {
    language: string;
    /** Empty : the runtime of the language in the settings of the sandboxes. */
    runtime: string;
    /** What decides : `the code of the API`, `pre hook 'audit'`. */
    by: string;
}

/** A hook with what it is called in a sentence (`pre hook 'audit'`). */
export interface INamedHook extends ICodeWritten {
    _id?: string;
    name?: string;
    /** `pre hook` or `post hook`. */
    kind: string;
}

/** The hooks of the versions of an API, each with what it is called. */
export function hooksOfVersions(versions: any[]): INamedHook[] {
    const hooks: INamedHook[] = [];
    for (const version of versions || []) {
        for (const [list, kind] of [['preHooks', 'pre hook'], ['postHooks', 'post hook']]) {
            for (const hook of version?.[list] || []) hooks.push({ ...hook, kind });
        }
    }
    return hooks;
}

/**
 * The language a hook of an API has to be written in : the one of the code of the API when the API has code of its
 * own (a custom API), else the one of the first other hook of the API. `undefined` when nothing decides : the first
 * hook of an API which has no code of its own chooses.
 */
export function languageInForce(own: ICodeWritten | undefined, hooks: INamedHook[], exceptHookId?: string): ICodeLanguageInForce | undefined {
    if (own) return { language: languageOf(own.codeLanguage), runtime: (own.codeRuntime || '').toLowerCase(), by: 'the code of the API' };
    const other = (hooks || []).find(hook => !exceptHookId || hook._id !== exceptHookId);
    if (!other) return undefined;
    return {
        language: languageOf(other.codeLanguage),
        runtime: (other.codeRuntime || '').toLowerCase(),
        by: `${other.kind}${other.name ? ` '${other.name}'` : ''}`,
    };
}

/** The hooks which are not written in a language on a runtime : what stands in the way of an API which changes to them. */
export function hooksNotIn(hooks: INamedHook[], language: string, runtime: string): INamedHook[] {
    const wanted = languageOf(language);
    const on = (runtime || '').toLowerCase();
    return (hooks || []).filter(hook => languageOf(hook.codeLanguage) !== wanted || (hook.codeRuntime || '').toLowerCase() !== on);
}

/**
 * Settings are written in TypeScript, whatever the code of an item is written in, and API Maker runs them itself
 * when they are saved : they describe an item (what they export is kept as JSON), so they run in no sandbox and on
 * no runtime, and use no packages. The settings of the APIs of a table or of a system API, a schema and a secret
 * have no language to choose, and the Basic Info tab of an item (the settings of a custom API,
 * what a token generator is), which stands next to code of any language, shows TypeScript and offers no choice.
 */
export const BASIC_INFO_LANGUAGE = DEFAULT_CODE_LANGUAGE;
/** Why the picker of a Basic Info tab chooses nothing, as it says it. */
export const BASIC_INFO_LOCKED_BY = 'The Basic Info is always written in TypeScript, whatever language the code is written in. The server runs it itself when you save, without a sandbox : it has no runtime to choose and uses no packages.';

/** One code editor of a form, and the kind of code it holds. */
export interface ICodeLanguagePart {
    /** The editor of the code, once it is there. */
    editor: () => MonacoEditorProxy | undefined;
    /** The kind of code : its default code is asked of the backend, in the language chosen. */
    category: EAPICategory;
    /** The default code of the kind in a language, for a kind whose default is not asked by its category. */
    defaultCode?: (language: string) => Promise<string>;
}

/** What the code editors of a form are bound to, for [`CodeLanguagesS.bind`]. */
export interface ICodeLanguageBindingOptions extends Partial<ICodeLanguagePart> {
    /** The other code editors of the item, written in the same language (a token generator has several). */
    parts?: ICodeLanguagePart[];
    /** Called when the language or the runtime changed : a form which detects changes itself looks again. */
    changed?: () => void;
}

/**
 * The language and the runtime of the code of an item of a form (`codeLanguage`, `codeRuntime`) : read from the item
 * which is opened, shown by the picker, written into what is saved. The editors follow the language, and code nobody
 * wrote yet becomes the default code of its kind in the language chosen.
 */
export class CodeLanguageBinding {
    language = DEFAULT_CODE_LANGUAGE;
    /** Empty : the runtime of the language in the settings of the account. */
    runtime = '';
    private readonly parts: ICodeLanguagePart[];

    constructor(private codeLanguagesS: CodeLanguagesS, private options: ICodeLanguageBindingOptions) {
        const first: ICodeLanguagePart[] = options.editor && options.category ? [<ICodeLanguagePart>options] : [];
        this.parts = [...first, ...(options.parts || [])];
    }

    /** The language and the runtime of an item which is opened : TypeScript on the default runtime for a new one. */
    async load(item?: any) {
        this.language = (item?.codeLanguage || DEFAULT_CODE_LANGUAGE).toLowerCase();
        this.runtime = (item?.codeRuntime || '').toLowerCase();
        await this.applyEditor();
        this.options.changed?.();
    }

    /** Writes the language and the runtime into what is saved. */
    save(into: any) {
        into.codeLanguage = this.language;
        // No runtime is said with `null` : a save keeps what it does not send.
        into.codeRuntime = this.runtime || null;
    }

    /** Another language : the editors speak it, and their code starts from its default when nothing was written. */
    async languageChanged(language: string) {
        const editors = this.parts.map(part => part.editor());
        const touched = await Promise.all(this.parts.map((part, at) => this.codeLanguagesS.isWritten(editors[at]?.getValue() || '', to => this.defaultOf(part, to))));
        const replaces = !touched.some(Boolean) || await this.codeLanguagesS.confirmDefaultCode(language);
        this.runtime = await this.codeLanguagesS.runtimeAfter(this.language, language, this.runtime);
        this.language = language;
        await this.applyEditor();
        if (replaces) {
            const defaults = await Promise.all(this.parts.map(part => this.defaultOf(part, language).catch(() => '')));
            editors.forEach((editor, at) => editor?.setValue(defaults[at]));
        }
        this.options.changed?.();
    }

    runtimeChanged(runtime: string) {
        this.runtime = runtime || '';
        this.options.changed?.();
    }

    /** The code editors in the language of the code. */
    async applyEditor() {
        const info = await this.codeLanguagesS.of(this.language).catch(() => undefined);
        if (!info) return;
        for (const part of this.parts) {
            const editor = part.editor();
            if (editor) this.codeLanguagesS.setEditorLanguage(editor, info.editor);
        }
    }

    /** The default code of the first editor in a language. */
    defaultCode(language: string): Promise<string> {
        return this.parts.length ? this.defaultOf(this.parts[0], language) : Promise.resolve('');
    }

    private defaultOf(part: ICodeLanguagePart, language: string): Promise<string> {
        if (part.defaultCode) return part.defaultCode(language);
        return this.codeLanguagesS.defaultCode(part.category, language);
    }
}

/** The languages code can be written in, as the runtimes the backend has, and what changing the language of a piece of code does. */
@Injectable({ providedIn: 'root' })
export class CodeLanguagesS {
    private catalog: Promise<ISandboxCatalog>;

    constructor(private sandboxS: SandboxS, private confirmationService: ConfirmationService, private instanceS: InstanceS, private monacoS: MonacoCS, private authCS: AuthCS<IUser>) {
    }

    /**
     * The runtime code of a language runs on when it names none : the one the settings of the sandboxes of the
     * account name for the family of the language, else the first runtime of the family.
     */
    defaultRuntime(codeLanguage?: string): string {
        const family = familyOfLanguage(codeLanguage);
        const environments: any = (<any>this.authCS.gUser)?.settings?.sandbox?.environments || {};
        const named = (environments[family]?.runtime || '').toLowerCase();
        const runtimes = runtimesOfLanguage(codeLanguage);
        return runtimes.includes(named) ? named : (runtimes[0] || '');
    }

    /** The runtime which runs a piece of code : the one it names, else the default one of its language. */
    runtimeOf(codeLanguage?: string, codeRuntime?: string): string {
        const named = (codeRuntime || '').toLowerCase();
        return runtimesOfLanguage(codeLanguage).includes(named) ? named : this.defaultRuntime(codeLanguage);
    }

    /** A language and its runtime in words : `TypeScript on Bun`. */
    spoken(codeLanguage?: string, codeRuntime?: string): string {
        const label = languageLabel(codeLanguage);
        return runtimesOfLanguage(codeLanguage).length > 1 ? `${label} on ${runtimeLabel(this.runtimeOf(codeLanguage, codeRuntime))}` : label;
    }

    /** Says why a hook can not be written in another language, or run on another runtime, than what its API is written in. */
    refuseHookLanguage(inForce: ICodeLanguageInForce) {
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `This hook is written in ${cmStrong(this.spoken(inForce.language, inForce.runtime))}.`,
                details: [
                    'An API and all its hooks are written in one language and run on one runtime : they run in one sandbox, for one request.',
                    `Here ${inForce.by} is ${cmStrong(this.spoken(inForce.language, inForce.runtime))}.`,
                ],
            }),
            header: 'One language for an API',
            icon: 'pi pi-exclamation-triangle',
            acceptLabel: 'OK',
            rejectVisible: false,
        });
    }

    /**
     * Says why the language of an API can not change while it has hooks in another one : an API and all its hooks
     * are written in one language and run on one runtime.
     */
    refuseOtherLanguage(to: string, runtime: string, hooks: INamedHook[]) {
        const named = hooks.slice(0, 6).map(hook => `${hook.kind}${hook.name ? ` ${cmStrong(hook.name)}` : ''} : ${this.spoken(hook.codeLanguage, hook.codeRuntime)}`);
        if (hooks.length > named.length) named.push(`and ${hooks.length - named.length} more`);
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `The hooks of this API are not written in ${cmStrong(this.spoken(to, runtime))}.`,
                details: ['An API and all its hooks are written in one language and run on one runtime : they run in one sandbox, for one request.', ...named, 'Rewrite or remove these hooks first, then change the language of the API.'],
            }),
            header: 'One language for an API',
            icon: 'pi pi-exclamation-triangle',
            acceptLabel: 'OK',
            rejectVisible: false,
        });
    }

    /** The languages, TypeScript first. Asked of the backend once. */
    async languages(): Promise<ICodeLanguage[]> {
        if (!this.catalog) {
            this.catalog = this.sandboxS.catalog().then(answer => answer.data);
            // A failure is not kept : the next editor asks again.
            this.catalog.catch(() => {
                this.catalog = undefined;
            });
        }
        const catalog = await this.catalog;
        return catalog.families.map(family => ({
            language: family.language,
            label: family.family === 'javascript' ? 'TypeScript' : family.label,
            editor: family.editor,
            family: family.family,
            template: family.template,
            runtimes: family.runtimes.map(runtime => ({
                name: runtime.name,
                label: runtime.label,
            })),
            defaultRuntime: family.defaultRuntime,
        }));
    }

    async of(language: string): Promise<ICodeLanguage | undefined> {
        const wanted = (language || DEFAULT_CODE_LANGUAGE).toLowerCase();
        return (await this.languages()).find(o => o.language === wanted);
    }

    /** The runtime of code whose language changed : a runtime runs one family of languages, so it is kept inside a family only. */
    async runtimeAfter(from: string, to: string, runtime: string): Promise<string> {
        const [before, after] = await Promise.all([this.of(from).catch(() => undefined), this.of(to).catch(() => undefined)]);
        return before?.family === after?.family ? (runtime || '') : '';
    }

    /** What the language and the runtime of the code of an editor of a form are kept in. */
    bind(options: ICodeLanguageBindingOptions): CodeLanguageBinding {
        return new CodeLanguageBinding(this, options);
    }

    setEditorLanguage(editor: MonacoEditorProxy, language: string) {
        this.monacoS.setLanguage(editor, language);
    }

    /**
     * The default code of a kind of code which runs in a language, as the backend writes it. Empty when it has none.
     * `more` is what else the backend is told (the name and the folder of a utility class).
     */
    async defaultCode(category: EAPICategory, language: string, more?: IDefaultContentQuery_P): Promise<string> {
        const params: IDefaultContentQuery_P = { ...(more || {}) };
        if (language && language !== DEFAULT_CODE_LANGUAGE) params.language = language;
        const answer: any = await this.instanceS.getDefaultContent<any>(environment.BE_HOST_PORT, category, params).toPromise();
        return typeof answer?.data === 'string' ? answer.data : '';
    }

    /** Whether code was written by a person : it is neither empty nor the default code of its kind in any language. */
    async isWritten(code: string, defaultOf: (language: string) => Promise<string>): Promise<boolean> {
        const written = (code || '').trim();
        if (!written) return false;
        const languages = await this.languages();
        const defaults = await Promise.all(languages.map(o => defaultOf(o.language).catch(() => '')));
        return ![...defaults, ...languages.map(o => o.template || '')].some(text => (text || '').trim() === written);
    }

    /** Asks whether the code a person wrote is replaced by the default code of another language. */
    async confirmDefaultCode(to: string): Promise<boolean> {
        const target = await this.of(to).catch(() => undefined);
        return new Promise(resolve => this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `${cmAction('Start')} from the default code of ${cmStrong(target?.label || to)}?`,
                details: ['The code written in the editor is replaced by an example which runs as it is.', 'Keep the code to rewrite it yourself.'],
            }),
            header: 'Another language',
            icon: 'pi pi-exclamation-triangle',
            acceptLabel: 'Use the default code',
            rejectLabel: 'Keep my code',
            accept: () => resolve(true),
            reject: () => resolve(false),
        }));
    }

    /**
     * The code of a piece of code in another language : the default of the kind in that language when the code is
     * one of the defaults (or empty), else what the person says. `defaultOf` gives the default code of the kind in a
     * language. Gives the code to show, `null` to keep the code as it is.
     */
    async codeFor(to: string, code: string, defaultOf: (language: string) => Promise<string>): Promise<string | null> {
        if (await this.isWritten(code, defaultOf) && !await this.confirmDefaultCode(to)) return null;
        return defaultOf(to).catch(() => '');
    }
}
