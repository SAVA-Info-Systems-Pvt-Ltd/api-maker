import { Component, EventEmitter, Input, OnChanges, OnInit, Output } from '@angular/core';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { CodeLanguagesS, DEFAULT_CODE_LANGUAGE, ICodeLanguage, ICodeRuntime, languageLabel } from '../../../services/utils/code-languages.s';

/** What the dropdown of the runtime holds for "the runtime of Sandbox Settings" : PrimeNG takes an empty text for nothing chosen. */
const DEFAULT_RUNTIME = '*';

/** A runtime the dropdown offers : one of the language, or the default one of the account. */
interface IRuntimeChoice {
    /** What the dropdown holds : the name of the runtime, `*` for the default one. */
    value: string;
    /** `codeRuntime` : empty for the default one. */
    name: string;
    label: string;
    /** The runtime whose logo is shown. */
    logo: string;
}

/**
 * Which language a piece of code is written in and which runtime runs it : the languages and the runtimes the
 * backend has, each with its logo. A language with one runtime shows only itself; TypeScript also offers Node.js,
 * Bun and Deno, and "Default" for the runtime the settings of the sandboxes name.
 *
 * Code which does not choose for itself (`lockedBy`) shows what was chosen for it, and says by what : a hook is
 * written in the language of its API, and the Basic Info of an item is TypeScript (`languageOnly` : API Maker runs
 * settings itself, on no runtime).
 */
@Component({
    selector: 'app-code-language-picker',
    templateUrl: './code-language-picker.c.html',
    styleUrls: ['./code-language-picker.c.scss'],
})
export class CodeLanguagePickerC implements OnInit, OnChanges {
    /** `codeLanguage` of the code : TypeScript when empty. */
    @Input() language: string;
    /** `codeRuntime` of the code : the runtime of the settings of the account when empty. */
    @Input() runtime: string;
    @Input() disabled = false;
    /** What the code is, for the hints : `code`, `settings`. */
    @Input() what = 'code';
    /** Only the runtime can be chosen : code which is always TypeScript (a test case). */
    @Input() runtimeOnly = false;
    /**
     * Only the language is shown : code which runs where the code which uses it runs (a utility class), and settings,
     * which run on no runtime (the Basic Info of an item).
     */
    @Input() languageOnly = false;
    /**
     * Why neither the language nor the runtime can be chosen here, as a sentence : other code decides both (the
     * code of an API and all its hooks are one language on one runtime). Empty for code which chooses.
     */
    @Input() lockedBy = '';
    @Output() languageChange = new EventEmitter<string>();
    @Output() runtimeChange = new EventEmitter<string>();

    languages: ICodeLanguage[] = [];
    failed = false;
    /**
     * What the two dropdowns show : what the code is written in and what runs it (`*` : the runtime of Sandbox
     * Settings). A dropdown shows what was picked in it at once; these put it back on what the code has (`shown`).
     */
    shownLanguage = DEFAULT_CODE_LANGUAGE;
    shownRuntime = DEFAULT_RUNTIME;
    /** What the dropdown of the runtime was made of last, and what it offers : made again only when that changed. */
    private choicesOf: { runtimes: ICodeRuntime[]; byDefault: string; choices: IRuntimeChoice[] } = {
        runtimes: null,
        byDefault: '',
        choices: [],
    };

    constructor(private codeLanguagesS: CodeLanguagesS, private authCS: AuthCS<IUser>) {
    }

    ngOnChanges() {
        this.shown();
    }

    /** The dropdowns show what the code is written in, and what runs it. */
    private shown() {
        this.shownLanguage = this.current;
        this.shownRuntime = this.currentRuntime || DEFAULT_RUNTIME;
    }

    async ngOnInit() {
        try {
            this.languages = await this.codeLanguagesS.languages();
            // The runtimes of the language are known now : the one of the code is one of them.
            this.shown();
        } catch (e) {
            // Without the backend's list, TypeScript is the one language there is.
            this.failed = true;
            this.languages = [{
                language: DEFAULT_CODE_LANGUAGE,
                label: 'TypeScript',
                editor: 'typescript',
                family: 'javascript',
                template: null,
                runtimes: [],
                defaultRuntime: 'node',
            }];
        }
    }

    get current(): string {
        return (this.language || DEFAULT_CODE_LANGUAGE).toLowerCase();
    }

    get info(): ICodeLanguage | undefined {
        return this.languages.find(o => o.language === this.current);
    }

    /** What a person calls the language of the code : shown until the languages of the backend are read. */
    get currentLabel(): string {
        return this.info?.label || languageLabel(this.current);
    }

    get family(): string {
        return this.info?.family || 'javascript';
    }

    /** The runtimes of the language : a choice only when there are several. */
    get runtimes(): ICodeRuntime[] {
        return this.info?.runtimes || [];
    }

    get currentRuntime(): string {
        const named = (this.runtime || '').toLowerCase();
        return this.runtimes.some(o => o.name === named) ? named : '';
    }

    /** What "Default" stands for : the runtime of the language in the settings of the sandboxes of the account. */
    get defaultRuntime(): ICodeRuntime | undefined {
        const info = this.info;
        if (!info) return undefined;
        const environments: any = (<any>this.authCS.gUser)?.settings?.sandbox?.environments || {};
        const named = (environments[info.family]?.runtime || info.defaultRuntime || '').toLowerCase();
        return info.runtimes.find(o => o.name === named) || info.runtimes[0];
    }

    get defaultRuntimeLabel(): string {
        return this.defaultRuntime?.label || '';
    }

    /** What the dropdown of the runtime offers : the runtime of Sandbox Settings first, then every runtime of the language. */
    get runtimeChoices(): IRuntimeChoice[] {
        const runtimes = this.runtimes;
        const byDefault = this.defaultRuntime;
        const kept = this.choicesOf;
        if (kept.runtimes === runtimes && kept.byDefault === (byDefault?.name || '')) return kept.choices;
        const choices: IRuntimeChoice[] = [
            {
                value: DEFAULT_RUNTIME,
                name: '',
                label: `Default (${byDefault?.label || ''})`,
                logo: byDefault?.name || '',
            },
            ...runtimes.map(o => ({
                value: o.name,
                name: o.name,
                label: o.label,
                logo: o.name,
            })),
        ];
        this.choicesOf = {
            runtimes,
            byDefault: byDefault?.name || '',
            choices,
        };
        return choices;
    }

    get locked(): boolean {
        return !!this.lockedBy;
    }

    get languageTitle(): string {
        if (this.locked) return this.lockedBy;
        return this.failed ? 'The languages could not be read : TypeScript only' : `The language of the ${this.what}`;
    }

    get runtimeTitle(): string {
        if (this.locked) return this.lockedBy;
        return `The runtime which runs the ${this.what}. Default : the one of Sandbox Settings (${this.defaultRuntimeLabel}).`;
    }

    /**
     * Asks for another language. What is shown stays what the code is written in until who holds the code takes
     * the other one : a choice which is refused (an API whose hooks are written in another language) leaves the
     * picker as it was.
     */
    choose(language: string) {
        if (language === this.current) return;
        this.languageChange.emit(language);
        setTimeout(() => this.shown());
    }

    /** Asks for another runtime (`*` : the one of Sandbox Settings), the same way. */
    chooseRuntime(chosen: string) {
        const runtime = chosen === DEFAULT_RUNTIME ? '' : (chosen || '');
        if (runtime === this.currentRuntime) return;
        this.runtimeChange.emit(runtime);
        setTimeout(() => this.shown());
    }
}
