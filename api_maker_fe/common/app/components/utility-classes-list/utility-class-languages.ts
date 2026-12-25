/**
 * The languages and the runtimes the utility classes of an account are shown by : on the Utility Classes page, and in
 * the dialog of the utility classes the page of the tests of the APIs opens next to the code of an API.
 *
 * A utility class is written in one language (`codeLanguage`, TypeScript when it names none), and the code of the
 * family of that language uses it, on every runtime of the family : a class written in TypeScript or JavaScript is
 * used by code on Node.js and on Bun, a class written in Python by code on Python. So a language on a runtime shows the
 * classes of the family of the language.
 *
 * Plain TypeScript without Angular : `tests/utility-classes/utility-class-languages.test.js` runs it.
 */

/** A language as the backend lists them (`CodeLanguagesS.languages`). */
export interface IFilterLanguage {
    /** What code of the language is saved as (`codeLanguage`) : `typescript`, `python`, `csharp`… */
    language: string;
    /** What a person calls it : `TypeScript`, `C#`… */
    label: string;
    /** The family of the language : `javascript`, `python`, `dotnet`… */
    family: string;
    /** The runtimes which run the language : Node.js, Bun and Deno for TypeScript, one for the others. */
    runtimes: { name: string; label: string }[];
}

/** A choice of the filter : every class, or the classes the code of a language on one of its runtimes uses. */
export interface IUtilityClassChoice {
    /** What the dropdown holds : empty for every class, else `<language>:<runtime>` (`typescript:bun`). */
    value: string;
    /** `codeLanguage` of the code : empty for every class. */
    language: string;
    /** `codeRuntime` of the code : empty for every class. */
    runtime: string;
    /** The family whose classes are shown : empty for every class. */
    family: string;
    /** The language in words (`TypeScript`), or `All languages`. */
    label: string;
    /** The runtime in words when it is not the language itself (`Node.js`, `Bun`, `.NET`) : empty otherwise. */
    runtimeLabel: string;
    /** How many classes the choice shows. */
    count: number;
}

/** The choice of every class. */
export const EVERY_CLASS = '';

/** The language of code which names none. */
const TYPESCRIPT = 'typescript';

/** The family of the language a class, or a piece of code, is written in : `undefined` for a language which is not listed. */
export function familyOf(codeLanguage: string | undefined, languages: IFilterLanguage[]): string | undefined {
    const named = (codeLanguage || '').trim().toLowerCase() || TYPESCRIPT;
    // JavaScript is one family with TypeScript, which is how the backend lists it.
    const listed = named === 'javascript' ? TYPESCRIPT : named;
    return (languages || []).find(one => one.language === listed)?.family;
}

/**
 * A runtime in words next to its language : nothing when it is the language itself (`Python` on `Python`), and what it
 * says of the language left out (`.NET (C#)` is `.NET`).
 */
function runtimeWords(language: IFilterLanguage, runtime: { name: string; label: string }): string {
    const words = (runtime.label || runtime.name || '').replace(/\s*\([^)]*\)\s*$/, '').trim();
    return words.toLowerCase() === (language.label || '').trim().toLowerCase() ? '' : words;
}

/**
 * The choices of the filter : every class first, then each language on each of its runtimes, in the order the languages
 * are listed (TypeScript first). Each says how many of `classes` it shows.
 */
export function utilityClassChoices(languages: IFilterLanguage[], classes: { codeLanguage?: string }[]): IUtilityClassChoice[] {
    const counts = new Map<string, number>();
    for (const one of classes || []) {
        const family = familyOf(one?.codeLanguage, languages);
        if (family) counts.set(family, (counts.get(family) || 0) + 1);
    }
    const choices: IUtilityClassChoice[] = [{
        value: EVERY_CLASS,
        language: '',
        runtime: '',
        family: '',
        label: 'All languages',
        runtimeLabel: '',
        count: (classes || []).length,
    }];
    for (const language of languages || []) {
        // A language listed without its runtimes is offered once, on no runtime.
        const none = [{
            name: '',
            label: '',
        }];
        const runtimes = language.runtimes?.length ? language.runtimes : none;
        for (const runtime of runtimes) {
            choices.push({
                value: `${language.language}:${runtime.name}`,
                language: language.language,
                runtime: runtime.name,
                family: language.family,
                label: language.label,
                runtimeLabel: runtime.name ? runtimeWords(language, runtime) : '',
                count: counts.get(language.family) || 0,
            });
        }
    }
    return choices;
}

/** The family a choice shows the classes of : `undefined` for every class, and for a choice which is not there. */
export function familyOfChoice(choices: IUtilityClassChoice[], value: string): string | undefined {
    return (choices || []).find(one => one.value === value)?.family || undefined;
}

/** The classes a choice shows, in their order : all of them for every class. */
export function classesOf<T extends { codeLanguage?: string }>(classes: T[], value: string, choices: IUtilityClassChoice[], languages: IFilterLanguage[]): T[] {
    const family = familyOfChoice(choices, value);
    if (!family) return classes || [];
    return (classes || []).filter(one => familyOf(one?.codeLanguage, languages) === family);
}

/**
 * The choice which shows the classes the code of an editor uses : its language (`codeLanguage`, TypeScript when it
 * names none) on the runtime which runs it (`runtime` : the one the code names, else the default one of the account).
 * A runtime which is none of the language : its first one. Every class for a language which is not listed.
 */
export function choiceOfCode(choices: IUtilityClassChoice[], codeLanguage: string | undefined, runtime: string | undefined, languages: IFilterLanguage[]): string {
    const family = familyOf(codeLanguage, languages);
    if (!family) return EVERY_CLASS;
    const ofFamily = (choices || []).filter(one => one.family === family);
    const named = (runtime || '').trim().toLowerCase();
    return (ofFamily.find(one => one.runtime === named) || ofFamily[0])?.value ?? EVERY_CLASS;
}

/** The nodes of a tree a filter keeps : the leaves `keeps` says, and the folders which still hold some, as copies. */
export function pruneTree<N extends { children?: N[] }>(nodes: N[] | undefined, keeps: (leaf: N) => boolean): N[] {
    const kept: N[] = [];
    for (const node of nodes || []) {
        if (node.children?.length) {
            const children = pruneTree(node.children, keeps);
            if (children.length) {
                kept.push({
                    ...node,
                    children,
                });
            }
        } else if (keeps(node)) kept.push(node);
    }
    return kept;
}
