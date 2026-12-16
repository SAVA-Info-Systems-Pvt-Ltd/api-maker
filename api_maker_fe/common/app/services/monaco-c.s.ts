import { HttpClient } from '@angular/common/http';
import { Injectable } from '@angular/core';
import * as _ from 'lodash';
import { Subject } from 'rxjs';
import { debounceTime } from 'rxjs/operators';
import { IAPIResponse } from '../../assets/schema-types/types';
import { EDocsEventType, IDocsEventData, IEditorTypesLoadRequest } from '../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { IAPIListTab } from '../interfaces/shared/pages/api-list/IAPIListTab';
import { FEStoreCS } from './fe-store-c.s';
import { NotificationCS } from './notification-c.s';
import { editor } from '../../../src/types/monaco/monaco';

import ICodeEditor = editor.ICodeEditor;
import { EMonacoConfig, EMonacoTypesFor, IMonacoIframeLoadTypesPayload, MonacoEditorProxy } from '../interfaces/shared/MonacoEditorProxy';
import { EMonacoModuleDetectionKind, EMonacoModuleKind, EMonacoModuleResolutionKind, EMonacoScriptTarget } from '../enums/EMonacoTypeScriptOptions';

// Monaco keybinding constants — matches Monaco 0.52 used inside the iframe.
// KeyMod: CtrlCmd = 1<<11, Alt = 1<<9, Shift = 1<<10
// KeyCode: letters start at 31 (A=31, B=32 … E=35 … I=39 … S=49); Backslash/OEM_5 = 93
const MonacoKeyMod = {
    CtrlCmd: 2048,
    Alt: 512,
    Shift: 1024,
};
const MonacoKeyCode = {
    KeyE: 35,
    KeyS: 49,
    KeyI: 39,
    KeyM: 43,
    Backslash: 93,
};

/** What `store-types` is for the code editors : the enums of the requests it had are in `types`. */
const STORE_TYPES_AS_TYPES = 'export * from \'types\';\n';

/** The id of the frame of the docs of the panel of an IDE is the one of the page with this before it. */
export const IDE_DOCS_FRAME = 'ide_';

/**
 * Useful links:
 * https://github.com/Microsoft/monaco-editor/issues/1415
 * #Provide auto complete of Utility classes in monaco editor.
 * https://blog.checklyhq.com/customizing-monaco/
 *
 */
// noinspection AngularMissingOrInvalidDeclarationInModule
export interface IMonacoIframeTypescriptChannel {
    setExtraLibs(libs: { content: string; filePath?: string }[]): void;
    setCompilerOptions(opts: object): void;
    setDiagnosticsOptions(opts: object): void;
    /** Preferred path: iframe fetches all type sources itself using the provided token. */
    loadTypes?(payload: Omit<IMonacoIframeLoadTypesPayload, 'token'>): void;
}

@Injectable({ providedIn: 'root' })
export class MonacoCS {
    public mainFile: string = 'Main.ts';
    typesURL = '/assets/schema-types/types.ts';
    cachedTypes: Map<string, any> = new Map();

    /**
     * Registered by MonacoEditorC to route TypeScript type calls into the active iframe : the editor of code which
     * was ready last. An editor of settings (`typesFor="settings"`) never is the channel : it asks for the types of
     * settings itself, and what a form sends for its code never reaches it.
     */
    private iframeTypescriptChannel: IMonacoIframeTypescriptChannel | null = null;

    registerIframeTypescriptChannel(channel: IMonacoIframeTypescriptChannel) {
        this.iframeTypescriptChannel = channel;
    }

    clearIframeTypescriptChannel() {
        this.iframeTypescriptChannel = null;
    }

    private _clearExtraLibs() {
        if (this.iframeTypescriptChannel) {
            this.iframeTypescriptChannel.setExtraLibs([]);
        }
    }

    constructor(
        public http: HttpClient,
        public feStoreCS: FEStoreCS,
        public notificationS: NotificationCS,
    ) {
    }

    /**
     * The TypeScript options of the code editors. MonacoEditorC also sends them the moment an editor is ready :
     * Monaco restarts its TypeScript worker whenever the options change, so an editor which gets them only when
     * its page asks for the types (a moment, or a second, later) starts TypeScript twice.
     */
    getSchemaCompilerOptions() {
        return {
            target: EMonacoScriptTarget.ES2020,
            allowNonTsExtensions: true,
            moduleResolution: EMonacoModuleResolutionKind.NodeJs,
            module: EMonacoModuleKind.CommonJS,
            noEmit: true,
            typeRoots: ['.'],
            lib: ['es2021'],
            // Every piece of code of an account runs as a module of its own. The IDE has many files open in one
            // editor : without this, two files which declare the same name at their top would each be marked for it.
            moduleDetection: EMonacoModuleDetectionKind.Force,
        };
    }

    getSchemaDiagnosticsOptions() {
        return {
            noSemanticValidation: false,
            noSyntaxValidation: false,
        };
    }

    /**
     * `typesFor` : what the editor which is the channel holds now. An editor which shows code and settings in turn says
     * `'settings'` for settings : it is then given what settings find, in place of
     * the declarations of Node.js and of the packages. The editors of the forms of settings ask by themselves
     * (`typesFor="settings"` of MonacoEditorC), and no form calls this for them.
     */
    async loadSchemaEditorSettings(HOST_PORT: string, userId: string, typesRequestBody: IEditorTypesLoadRequest, typesFor: EMonacoTypesFor = 'code') {
        const compilerOptions = this.getSchemaCompilerOptions();
        const diagnosticsOptions = this.getSchemaDiagnosticsOptions();

        if (this.iframeTypescriptChannel) {
            this.iframeTypescriptChannel.setCompilerOptions(compilerOptions);
            this.iframeTypescriptChannel.setDiagnosticsOptions(diagnosticsOptions);
        }

        if (HOST_PORT) return await this.loadTypesInMonaco(HOST_PORT, userId, typesRequestBody, typesFor);
        else return [];
    }

    loadTypesInMonacoInProgress: Map<string, boolean> = new Map();

    public async loadTypesInMonaco(hostAndPort: string, adminId: string, typesRequestBody: IEditorTypesLoadRequest, typesFor: EMonacoTypesFor = 'code') {
        // Preferred path: let the iframe fetch types itself (token injected by the component).
        // Do NOT pre-clear libs here — the iframe gives TypeScript the types it already knows
        // at once, asks the server only for what can have changed, and replaces only the files
        // which differ (loadTypes in src/assets/public/monaco-editor/index.js). Clearing first
        // would make TypeScript read every file again and show the code without types meanwhile.
        if (this.iframeTypescriptChannel?.loadTypes) {
            this.iframeTypescriptChannel.loadTypes({
                hostAndPort,
                adminId,
                typesRequestBody,
                typesUrl: this.typesURL,
                ...(typesFor === 'settings' ? { typesFor } : {}),
            });
            return;
        }
        // The older way below knows the types of code only : settings are given none of them.
        if (typesFor === 'settings') return;

        this._clearExtraLibs(); // need to set empty and below timeout required.
        const inProgressKey = `${typesRequestBody?.storeApiVersionId || ''}_${typesRequestBody?.enableSeparateSandboxForThis || ''}_${typesRequestBody?.allowAllPackagesOfAdmin || false}`;

        const typesRequestBodyTemp = JSON.parse(JSON.stringify(typesRequestBody));
        setTimeout(async () => {
            if (this.loadTypesInMonacoInProgress.get(inProgressKey)) return;
            // No editor of code is there to give the types to (a form whose only editor holds settings, and asks
            // for its own types) : the megabytes of the packages are asked for nobody.
            if (!this.iframeTypescriptChannel) return;
            this.loadTypesInMonacoInProgress.set(inProgressKey, true);

            this._clearExtraLibs(); // need to set empty and below timeout required.

            let counter = 0;
            const allLibs: {
                content: string;
                filePath?: string;
            }[] = [];

            const promiseArr: Promise<string>[] = [
                this.getP(this.typesURL),
            ];
            // const globalTypes = [];
            // for (const globalType of globalTypes) promiseArr.push(this.getP(`/assets/schema-types/global-types/${globalType}.d.ts`));
            const allTypes = await Promise.all(promiseArr);

            // monaco.languages.typescript.typescriptDefaults.addExtraLib
            allLibs.push({
                content: allTypes[counter++],
                filePath: 'file:///node_modules/@types/types/index.d.ts',
            });
            // Code saved before imports the enums of the requests from `store-types` : they are in `types` now.
            allLibs.push({
                content: STORE_TYPES_AS_TYPES,
                filePath: 'file:///node_modules/@types/store-types/index.d.ts',
            });

            // load global & builtin modules
            // for (const globalType of globalTypes) {
            //     allLibs.push({
            //         content: allTypes[counter++],
            //         filePath: `file:///node_modules/@types/${globalType}`,
            //     });
            // }

            // load common backend types
            let typesObj = {};
            try {
                typesObj = (await this.feStoreCS.getCommonTypesFromAMBE(hostAndPort, adminId, typesRequestBodyTemp)).data;
            } catch (e) {
                this.notificationS.showError(e?.error?.errors?.[0]?.message || 'Unable to load types.');
            }
            for (const [key, value] of Object.entries(typesObj)) {
                allLibs.push({
                    content: <any>value,
                    filePath: key,
                });
            }

            // load utility class types
            let typesObjUtilityClass = {};
            try {
                typesObjUtilityClass = (await this.feStoreCS.getUtilityClassTypes(hostAndPort, adminId, typesRequestBodyTemp).toPromise()).data;
            } catch (e) {
                this.notificationS.showError(e?.error?.errors?.[0]?.message || 'Unable to load types of utility classes.');
            }
            for (const [key, value] of Object.entries(typesObjUtilityClass)) {
                allLibs.push({
                    content: <any>value,
                    filePath: key,
                });
            }

            await this.loadDBInterfaces(hostAndPort, adminId, allLibs);
            if (this.iframeTypescriptChannel) {
                this.iframeTypescriptChannel.setExtraLibs(allLibs);
            }
            this.loadTypesInMonacoInProgress.set(inProgressKey, false);
        }, 5000); // This timeout required because utility class save takes time and takes time in generating .d.ts file also.
    }

    getP(urlTemp: string): Promise<string> {
        if (this.cachedTypes.get(urlTemp)) return this.cachedTypes.get(urlTemp);
        else {
            const typesObj = this.http.get<string>(urlTemp, { responseType: 'text' as 'json' }).toPromise();
            this.cachedTypes.set(urlTemp, typesObj);
            return typesObj;
        }
    }

    private async loadDBInterfaces(hostAndPort: string, adminId: string, allLibs: any[]) {
        try {
            const dbInterfaces = await this.feStoreCS.getDBInterfaces(hostAndPort, adminId, {}).toPromise();
            for (const [key, value] of Object.entries(dbInterfaces)) {
                allLibs.push({
                    content: <any>value,
                    filePath: key,
                });
            }
        } catch (e) {
            console.log(e);
        }
    }

    addRunCodeKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoExecuteCode', // An unique identifier of the contributed action.
            label: 'Test code', // A label of the action that will be presented to the user.

            // An optional array of keybindings for the action.
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyCode.KeyE,
            ],
            precondition: null, // A precondition for this action.
            keybindingContext: null, // A rule to evaluate on top of the precondition in order to dispatch the keybindings.
            // contextMenuGroupId: 'navigation',
            contextMenuGroupId: 'default',
            contextMenuOrder: 1,

            // Method that will be executed when the action is triggered.
            // @param editor The editor instance is passed in as a convenience
            run: (ed: ICodeEditor) => {
                callback(ed);
                return null;
            },
        });
    }

    addSaveCodeKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoSaveCode', // An unique identifier of the contributed action.
            label: 'Save code', // A label of the action that will be presented to the user.

            // An optional array of keybindings for the action.
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyCode.KeyS,
            ],
            precondition: null, // A precondition for this action.
            keybindingContext: null, // A rule to evaluate on top of the precondition in order to dispatch the keybindings.
            contextMenuGroupId: 'default',
            contextMenuOrder: 2,

            // Method that will be executed when the action is triggered.
            // @param editor The editor instance is passed in as a convenience
            run: (ed: ICodeEditor) => {
                callback(ed);
                return null;
            },
        });
    }

    addInsertCodeKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoInsertCode', // An unique identifier of the contributed action.
            label: 'Insert code', // A label of the action that will be presented to the user.

            // An optional array of keybindings for the action.
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyCode.KeyI,
            ],
            precondition: null, // A precondition for this action.
            keybindingContext: null, // A rule to evaluate on top of the precondition in order to dispatch the keybindings.
            contextMenuGroupId: 'default',
            contextMenuOrder: 3,

            // Method that will be executed when the action is triggered.
            // @param editor The editor instance is passed in as a convenience
            run: (ed: ICodeEditor) => {
                callback(ed);
                return null;
            },
        });
    }

    addToggleCodeKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoToggleCode', // An unique identifier of the contributed action.
            label: 'Toggle code', // A label of the action that will be presented to the user.

            // An optional array of keybindings for the action.
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyCode.Backslash,
            ],
            precondition: null,
            keybindingContext: null,
            contextMenuGroupId: 'default',
            contextMenuOrder: 3,

            run: (ed: ICodeEditor) => {
                callback(ed);
                return null;
            },
        });
    }

    addFullscreenCodeKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoFullscreenCode', // An unique identifier of the contributed action.
            label: 'Fullscreen code', // A label of the action that will be presented to the user.

            // An optional array of keybindings for the action.
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyMod.Alt | MonacoKeyCode.Backslash,
            ],
            precondition: null, // A precondition for this action.
            keybindingContext: null, // A rule to evaluate on top of the precondition in order to dispatch the keybindings.
            contextMenuGroupId: 'default',
            contextMenuOrder: 3,

            // Method that will be executed when the action is triggered.
            // @param editor The editor instance is passed in as a convenience
            run: (ed: ICodeEditor) => {
                callback(ed);
                return null;
            },
        });
    }

    addToggleZoomKeyBinding(editor: MonacoEditorProxy, callback: Function) {
        editor.addAction({
            id: 'idMonacoToggleZoom',
            label: 'Toggle maximize editor',
            keybindings: [
                MonacoKeyMod.CtrlCmd | MonacoKeyMod.Alt | MonacoKeyMod.Shift | MonacoKeyCode.Backslash,
            ],
            precondition: null,
            keybindingContext: null,
            contextMenuGroupId: 'default',
            contextMenuOrder: 4,
            run: (ed: ICodeEditor) => {
                console.log('addToggleZoomKeyBinding');
                callback(ed);
                return null;
            },
        });
    }

    insertAtCursor(editor: MonacoEditorProxy, textToInsert: string) {
        const selection = editor.getSelection();
        const id = {
            major: EMonacoConfig.EDIT_IDENTIFIER_MAJOR,
            minor: EMonacoConfig.EDIT_IDENTIFIER_MINOR,
        };
        const op = {
            identifier: id,
            range: selection,
            text: textToInsert,
            forceMoveMarkers: true,
        };
        editor.executeEdits('my-source', [op]);
    }

    // https://stackoverflow.com/questions/45123386/scroll-to-line-in-monaco-editor
    scrollToCenter(editor: MonacoEditorProxy) {
        editor.revealLineInCenter(editor.getModel().getLineCount());
    }

    getSelectedText(editor: MonacoEditorProxy) {
        const model = editor.getModel();
        if (model) return model.getValueInRange(editor.getSelection());
    }

    formatDocument(editor: MonacoEditorProxy) {
        editor.trigger(undefined, 'editor.action.formatDocument', undefined);
    }

    setLanguage(editor: MonacoEditorProxy, language) {
        editor.setLanguage(language);
    }

    addSelectionListener(editor: MonacoEditorProxy, frameId: string, DOCS_HOST_PORT: string) {
        const eventHandlerSubject = new Subject();
        eventHandlerSubject.pipe(debounceTime(300)).subscribe(() => {
            const selectedText = this.getSelectedText(editor);
            if (selectedText?.length) {
                const eventData: IDocsEventData = {
                    type: EDocsEventType.TEXT_SELECTED,
                    selectedText,
                    docsHostPort: DOCS_HOST_PORT,
                };
                // The docs of the page, and the ones of the panel of its IDE while it is open.
                for (const id of [frameId, `${IDE_DOCS_FRAME}${frameId}`]) (<any>document.getElementById(id))?.contentWindow?.postMessage(eventData, '*');
            }
        });

        editor.onDidChangeCursorPosition((e) => {
            eventHandlerSubject.next(undefined);
        });

        editor.onDidChangeCursorSelection((e) => {
            eventHandlerSubject.next(undefined);
        });
    }

    highlightErrorInMonacoEditor(editor: MonacoEditorProxy, tab: IAPIListTab, fileName: string, monacoDecorations: any[]) {
        let hasError = false;
        const resp: IAPIResponse<any> = tab?.axiosResponse?.data;
        if (!resp?.errors?.length || !fileName) return;

        if (!fileName.endsWith('.ts')) fileName = fileName + '.ts';
        for (const error of resp.errors) {
            if (_.isEmpty(error.stack)) continue;
            const stack: string[] = Array.isArray(error.stack) ? error.stack : error.stack.split('\n');
            for (const stackLine of stack) {
                const lineNoArr: string[] = stackLine.match(new RegExp(`\\(?.*\/*${fileName}:(.*):(.*)\\)?`));
                if (lineNoArr?.length && lineNoArr[1] && lineNoArr[2]) {
                    const line = parseInt(lineNoArr[1]);
                    const column = parseInt(lineNoArr[2]) + 1;
                    const monacoDecorationsTemp = [{
                        range: {
                            startLineNumber: line,
                            startColumn: column,
                            endLineNumber: line,
                            endColumn: 9999,
                        },
                        options: { inlineClassName: 'highlightLineHavingError' },
                    }];
                    hasError = true;
                    if (editor) { // deltaDecorations function returns handles to those decorations, and if you want to get rid of the old ones, you need to provide those old handles to the new function call.
                        const decorationHandle = editor.deltaDecorations(monacoDecorations, monacoDecorationsTemp);
                        monacoDecorations.push(...decorationHandle);
                    }
                }
            }
        }
        return hasError;
    }

    clearEditorDecorations(editor: MonacoEditorProxy, monacoDecorations) {
        if (editor) {
            editor.deltaDecorations(monacoDecorations, []); // this is old method.
            editor.removeDecorations(monacoDecorations); // use this method to remove them.
            monacoDecorations.length = 0;
        }
    }
}
