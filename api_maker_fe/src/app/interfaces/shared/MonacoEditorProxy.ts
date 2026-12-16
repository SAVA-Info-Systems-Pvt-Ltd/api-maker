type DisposableRef = { dispose(): void };
type Callback = (...args: any[]) => void;

/**
 * Proxy that presents the IStandaloneCodeEditor interface to existing consumers
 * while routing all operations through the iframe via postMessage.
 *
 * Fire-and-forget operations (setValue, setPosition, focus, etc.) are sent immediately.
 * Read operations (getValue) are served from an internal cache kept in sync via events.
 * Keyboard actions (addAction) are registered in the iframe; when triggered the iframe
 * fires ACTION_TRIGGERED and the component calls _onActionTriggered() to invoke the callback.
 */
export class MonacoEditorProxy {
    private _cachedValue: string = '';
    private _cachedPosition: any = null;
    private _cachedSelection: any = null;
    private _decorationCounter: number = 0;
    private _actionRegistry: Map<string, Callback> = new Map();
    private _blurCallbacks: Callback[] = [];
    private _changeCallbacks: Callback[] = [];
    private _cursorPositionCallbacks: Callback[] = [];
    private _cursorSelectionCallbacks: Callback[] = [];

    constructor(private sendFn: (msg: IMonacoIframeMessage) => void) {}

    private toEditorText(value: any): string {
        if (value == null) return '';
        if (typeof value === 'string') return value;

        if (typeof FormData !== 'undefined' && value instanceof FormData) {
            const formDataObj: { [key: string]: any } = {};
            value.forEach((entryValue: any, key: string) => {
                const normalizedEntry = typeof File !== 'undefined' && entryValue instanceof File
                    ? entryValue.name
                    : entryValue;

                if (Object.prototype.hasOwnProperty.call(formDataObj, key)) {
                    if (Array.isArray(formDataObj[key])) formDataObj[key].push(normalizedEntry);
                    else formDataObj[key] = [formDataObj[key], normalizedEntry];
                } else {
                    formDataObj[key] = normalizedEntry;
                }
            });
            try {
                return JSON.stringify(formDataObj, null, 4);
            } catch (_e) {
                return '';
            }
        }

        if (typeof value === 'object') {
            try {
                return JSON.stringify(value, null, 4);
            } catch (_e) {
                return String(value);
            }
        }

        return String(value);
    }

    // ── Called by the component when postMessage events arrive ────────────────

    _onBlur(value: string) {
        this._cachedValue = value;
        this._blurCallbacks.forEach(cb => { try { cb(); } catch (_) {} });
    }

    _onContentChanged() {
        this._changeCallbacks.forEach(cb => {
            try {
                // eslint-disable-next-line n/no-callback-literal
                cb({});
            } catch (_) {}
        });
    }

    _onValueResponse(value: string) {
        this._cachedValue = value;
    }

    _onCursorPositionChanged(position: any) {
        this._cachedPosition = position;
        this._cursorPositionCallbacks.forEach(cb => {
            try {
                // eslint-disable-next-line n/no-callback-literal
                cb({ position });
            } catch (_) {}
        });
    }

    _onCursorSelectionChanged(selection: any) {
        this._cachedSelection = selection;
        this._cursorSelectionCallbacks.forEach(cb => {
            try {
                // eslint-disable-next-line n/no-callback-literal
                cb({ selection });
            } catch (_) {}
        });
    }

    /** An action ran in the page of the editor. */
    _onActionTriggered(actionId: string) {
        const cb = this._actionRegistry.get(actionId);
        // eslint-disable-next-line n/no-callback-literal
        if (cb) cb(this);
    }

    // ── Value ─────────────────────────────────────────────────────────────────

    setValue(value: string) {
        const normalizedValue = this.toEditorText(value);
        this._cachedValue = normalizedValue;
        this.sendFn({
            type: EMonacoIframeCmd.SET_VALUE,
            payload: { value: normalizedValue },
        });
    }

    getValue(): string {
        return this._cachedValue;
    }

    /**
     * Append text at the end of the document, keeping at most `maxLines` of it.
     *
     * The one call a streaming viewer should use. `setValue` replaces the whole model, so following a
     * log with it costs a full re-tokenise of everything already on screen on every poll, and silently
     * resets the reader's scroll position, selection and find state; this sends only the new text.
     *
     * `maxLines` turns the document into a ring buffer so a viewer left following overnight cannot grow
     * until the tab dies. `stickyTail` scrolls to the bottom **only if the reader was already there** —
     * see the iframe side for why that is measured before the edit rather than after.
     */
    appendValue(text: string, options?: { maxLines?: number, stickyTail?: boolean }) {
        const appended = this.toEditorText(text);
        if (!appended) return;

        // Mirror the same edit into the cache, ring buffer included, so `getValue()` and the download
        // button agree with what is actually on screen.
        this._cachedValue = this._cachedValue ? `${this._cachedValue}\n${appended}` : appended;
        const maxLines = Number(options?.maxLines) || 0;
        if (maxLines > 0) {
            const lines = this._cachedValue.split('\n');
            if (lines.length > maxLines) this._cachedValue = lines.slice(lines.length - maxLines).join('\n');
        }

        this.sendFn({
            type: EMonacoIframeCmd.APPEND_VALUE,
            payload: {
                text: appended,
                maxLines,
                stickyTail: options?.stickyTail !== false,
            },
        });
    }

    // ── Configuration ────────────────────────────────────────────────────���────

    updateOptions(options: any) {
        this.sendFn({
            type: EMonacoIframeCmd.SET_OPTIONS,
            payload: options,
        });
    }

    // ── Cursor / scroll ───────────────────────────────────────────────────────

    setPosition(position: any) {
        this._cachedPosition = position;
        this.sendFn({
            type: EMonacoIframeCmd.SET_POSITION,
            payload: { position },
        });
    }

    getPosition() { return this._cachedPosition; }

    setSelection(selection: any) {
        this._cachedSelection = selection;
        this.sendFn({
            type: EMonacoIframeCmd.SET_SELECTION,
            payload: { selection },
        });
    }

    setScrollTop(top: number) {
        this.sendFn({
            type: EMonacoIframeCmd.SET_SCROLL_TOP,
            payload: { top },
        });
    }

    setScrollLeft(left: number) {
        this.sendFn({
            type: EMonacoIframeCmd.SET_SCROLL_LEFT,
            payload: { left },
        });
    }

    getSelection(): any { return this._cachedSelection; }

    revealLineInCenter(line: number) {
        this.sendFn({
            type: EMonacoIframeCmd.REVEAL_POSITION,
            payload: {
                position: {
                    lineNumber: line,
                    column: EMonacoConfig.DEFAULT_COLUMN_NUMBER,
                },
            },
        });
    }

    revealPositionInCenter(position: any) {
        this.sendFn({
            type: EMonacoIframeCmd.REVEAL_POSITION,
            payload: { position },
        });
    }

    revealRange(range: any, _revealType?: any) {
        const startLineNumber = range?.startLineNumber || EMonacoConfig.DEFAULT_LINE_NUMBER;
        const startColumn = range?.startColumn || EMonacoConfig.DEFAULT_COLUMN_NUMBER;
        this.revealPositionInCenter({
            lineNumber: startLineNumber,
            column: startColumn,
        });
    }

    // ── Focus ─────────────────────────────────────────────────────────────────

    focus() {
        this.sendFn({ type: EMonacoIframeCmd.FOCUS });
    }

    /** Duck-typed by MonacoCS.setLanguage to route language changes through postMessage. */
    setLanguage(language: string) {
        this.sendFn({
            type: EMonacoIframeCmd.SET_LANGUAGE,
            payload: { language },
        });
    }

    // ── Trigger ───────────────────────────────────────────────────────────────

    trigger(source: any, handlerId: string, payload?: any) {
        this.sendFn({
            type: EMonacoIframeCmd.TRIGGER,
            payload: {
                source,
                handlerId,
                payload,
            },
        });
    }

    // ── Actions / key bindings ────────────────────────────────────────────────

    addAction(action: {
        id: string;
        label: string;
        keybindings?: any[];
        precondition?: any;
        keybindingContext?: any;
        contextMenuGroupId?: string;
        contextMenuOrder?: number;
        run: Callback;
    }): DisposableRef {
        if (action.run) this._actionRegistry.set(action.id, action.run);
        const payload: any = {
            id: action.id,
            label: action.label,
            keybindings: action.keybindings,
            precondition: action.precondition ?? null,
            keybindingContext: action.keybindingContext ?? null,
            contextMenuGroupId: action.contextMenuGroupId,
            contextMenuOrder: action.contextMenuOrder,
        };
        this.sendFn({
            type: EMonacoIframeCmd.ADD_ACTION,
            payload,
        });
        return { dispose: () => this._actionRegistry.delete(action.id) };
    }

    /** Whether the page registered an action (`idMonacoSaveCode` : the page saves its code with Ctrl/Cmd + S). */
    hasAction(actionId: string): boolean {
        return this._actionRegistry.has(actionId);
    }

    // ── Edits ─────────────────────────────────────────────────────────────────

    /** Routes executeEdits to INSERT_AT_CURSOR (handles the insertAtCursor use-case). */
    executeEdits(_source: string, edits: any[]) {
        for (const edit of edits) {
            if (edit.text != null) {
                this.sendFn({
                    type: EMonacoIframeCmd.INSERT_AT_CURSOR,
                    payload: { text: edit.text },
                });
            }
        }
    }

    // ── Decorations ───────────────────────────────────────────────────────────

    deltaDecorations(oldDecorationIds: string[], newDecorations: any[]): string[] {
        const newParentIds = newDecorations.map(() => `dec_${++this._decorationCounter}`);
        this.sendFn({
            type: EMonacoIframeCmd.DELTA_DECORATIONS,
            payload: {
                oldDecorationIds,
                newDecorations,
                newParentIds,
            },
        });
        return newParentIds;
    }

    removeDecorations(decorationIds: string[]) {
        this.sendFn({
            type: EMonacoIframeCmd.REMOVE_DECORATIONS,
            payload: { decorationIds },
        });
    }

    // ── Recorded changes of a migration script ────────────────────────────────

    /**
     * What became of each recorded change of the script the editor shows, on this server : the editor marks each
     * change of its list with it (recorded-changes.js of the editor page). `null` takes the marks away.
     */
    setRecordedChanges(states: IRecordedChangeStates | null) {
        this.sendFn({
            type: EMonacoIframeCmd.SET_RECORDED_CHANGES,
            payload: { states },
        });
    }

    // ── View state (graceful degradation — cursor/scroll persist is skipped) ──

    saveViewState() {
        return {
            position: this._cachedPosition,
            selection: this._cachedSelection,
        };
    }

    restoreViewState(state: any) {
        if (!state) return;
        if (state.selection) this.setSelection(state.selection);
        if (state.position) this.setPosition(state.position);
    }

    // ── Model stub ────────────────────────────────────────────────────────────

    private _escapeRegExp(text: string): string {
        return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    }

    private _getLineColumnFromIndex(text: string, index: number): { lineNumber: number; column: number } {
        if (index <= 0) {
            return {
                lineNumber: EMonacoConfig.DEFAULT_LINE_NUMBER,
                column: EMonacoConfig.DEFAULT_COLUMN_NUMBER,
            };
        }
        const slice = text.slice(0, index);
        const lines = slice.split('\n');
        return {
            lineNumber: lines.length,
            column: lines[lines.length - 1].length + 1,
        };
    }

    private _getIndexFromLineColumn(text: string, lineNumber: number, column: number): number {
        const safeLine = Math.max(1, Number(lineNumber) || 1);
        const safeColumn = Math.max(1, Number(column) || 1);
        const lines = text.split('\n');
        const lineIdx = Math.min(safeLine, lines.length) - 1;
        let index = 0;

        for (let i = 0; i < lineIdx; i += 1) {
            index += (lines[i] || '').length + 1;
        }

        const lineText = lines[lineIdx] || '';
        const colIdx = Math.min(safeColumn - 1, lineText.length);
        return index + colIdx;
    }

    private _findMatchesInCachedValue(searchStr: string, isRegex: boolean, matchCase: boolean): any[] {
        if (!searchStr) return [];
        const value = this._cachedValue || '';
        if (!value.length) return [];

        let regExp: RegExp;
        try {
            const pattern = isRegex ? searchStr : this._escapeRegExp(searchStr);
            regExp = new RegExp(pattern, matchCase ? 'g' : 'gi');
        } catch (_) {
            return [];
        }

        const out: any[] = [];
        let match: RegExpExecArray | null;
        while ((match = regExp.exec(value)) !== null) {
            const startIndex = match.index;
            const endIndex = startIndex + (match[0] || '').length;
            if (endIndex === startIndex) {
                regExp.lastIndex += 1;
                continue;
            }

            const start = this._getLineColumnFromIndex(value, startIndex);
            const end = this._getLineColumnFromIndex(value, endIndex);
            out.push({
                matches: [match[0]],
                range: {
                    startLineNumber: start.lineNumber,
                    startColumn: start.column,
                    endLineNumber: end.lineNumber,
                    endColumn: end.column,
                },
            });
        }

        return out;
    }

    getModel() {
        const getValueInRange = (range?: any) => {
            const value = this._cachedValue || '';
            if (!value.length) return '';

            const targetRange = range || this._cachedSelection;
            if (!targetRange) return '';

            const startLineNumber = targetRange.startLineNumber ?? targetRange.selectionStartLineNumber;
            const startColumn = targetRange.startColumn ?? targetRange.selectionStartColumn;
            const endLineNumber = targetRange.endLineNumber ?? targetRange.positionLineNumber ?? targetRange.selectionEndLineNumber;
            const endColumn = targetRange.endColumn ?? targetRange.positionColumn ?? targetRange.selectionEndColumn;

            if (startLineNumber == null || startColumn == null || endLineNumber == null || endColumn == null) return '';

            const startIndex = this._getIndexFromLineColumn(value, startLineNumber, startColumn);
            const endIndex = this._getIndexFromLineColumn(value, endLineNumber, endColumn);
            const from = Math.min(startIndex, endIndex);
            const to = Math.max(startIndex, endIndex);
            return value.slice(from, to);
        };

        return {
            getValueInRange,
            getLineCount: () => (this._cachedValue ? this._cachedValue.split('\n').length : 0),
            getLineMaxColumn: () => 0,
            findMatches: (searchStr?: any, _searchOnlyEditableRange?: any, isRegex?: any, matchCase?: any, _wordSeparators?: any, _captureMatches?: any) => this._findMatchesInCachedValue(searchStr || '', !!isRegex, !!matchCase),
        };
    }

    // ── Options stub ──────────────────────────────────────────────────────────

    getOptions() {
        return { get: (_option: any) => undefined };
    }

    // ── Event subscriptions ───────────────────────────────────────────────────

    onDidBlurEditorText(cb: () => void): DisposableRef {
        this._blurCallbacks.push(cb);
        return { dispose: () => { this._blurCallbacks = this._blurCallbacks.filter(c => c !== cb); } };
    }

    onDidChangeModelContent(cb: (e: any) => void): DisposableRef {
        this._changeCallbacks.push(cb);
        return { dispose: () => { this._changeCallbacks = this._changeCallbacks.filter(c => c !== cb); } };
    }

    onDidChangeCursorPosition(cb: Callback): DisposableRef {
        this._cursorPositionCallbacks.push(cb);
        return { dispose: () => { this._cursorPositionCallbacks = this._cursorPositionCallbacks.filter(c => c !== cb); } };
    }

    onDidChangeCursorSelection(cb: Callback): DisposableRef {
        this._cursorSelectionCallbacks.push(cb);
        return { dispose: () => { this._cursorSelectionCallbacks = this._cursorSelectionCallbacks.filter(c => c !== cb); } };
    }

    onDidFocusEditorWidget(_cb: Callback): DisposableRef { return { dispose: () => {} }; }
    onDidBlurEditorWidget(_cb: Callback): DisposableRef { return { dispose: () => {} }; }
    onDidChangeConfiguration(_cb: Callback): DisposableRef { return { dispose: () => {} }; }

    // ── Dispose ───────────────────────────────────────────────────────────────

    dispose() {
        this._blurCallbacks = [];
        this._changeCallbacks = [];
        this._cursorPositionCallbacks = [];
        this._cursorSelectionCallbacks = [];
        this._actionRegistry.clear();
    }
}

export enum EMonacoConfig {
    DEFAULT_LINE_NUMBER = 1,
    DEFAULT_COLUMN_NUMBER = 1,
    EDIT_IDENTIFIER_MAJOR = 1,
    EDIT_IDENTIFIER_MINOR = 1,
    REVEAL_RANGE_CENTER_IF_OUTSIDE_VIEWPORT = 1,
}

export enum EMonacoIframeCmd {
    // ── Parent → iframe ───────────────────────────────────────────────────────
    SET_VALUE = 'SET_VALUE',
    GET_VALUE = 'GET_VALUE',
    SET_OPTIONS = 'SET_OPTIONS',
    SET_LANGUAGE = 'SET_LANGUAGE',
    FORMAT_DOCUMENT = 'FORMAT_DOCUMENT',
    INSERT_AT_CURSOR = 'INSERT_AT_CURSOR',
    /**
     * Append text at the end of the document without rebuilding it.
     *
     * `SET_VALUE` is the only other way to get text in, and it replaces the whole model: on a tailing log
     * that means re-sending and re-tokenising megabytes every few seconds, and it throws away the
     * viewer's scroll position, selection and find state each time. This adds only what is new.
     */
    APPEND_VALUE = 'APPEND_VALUE',
    SET_EXTRA_LIBS = 'SET_EXTRA_LIBS',
    SET_TS_COMPILER_OPTIONS = 'SET_TS_COMPILER_OPTIONS',
    SET_TS_DIAGNOSTICS_OPTIONS = 'SET_TS_DIAGNOSTICS_OPTIONS', // send diagnostics options to iframe Monaco
    LOAD_TYPES = 'LOAD_TYPES', // iframe fetches type definitions itself using provided token
    INIT_DIFF = 'INIT_DIFF',
    RESET = 'RESET',
    FOCUS = 'FOCUS',
    SET_POSITION = 'SET_POSITION',
    SET_SELECTION = 'SET_SELECTION',
    SET_SCROLL_TOP = 'SET_SCROLL_TOP',
    SET_SCROLL_LEFT = 'SET_SCROLL_LEFT',
    TRIGGER = 'TRIGGER',
    ADD_ACTION = 'ADD_ACTION',
    DELTA_DECORATIONS = 'DELTA_DECORATIONS',
    REMOVE_DECORATIONS = 'REMOVE_DECORATIONS',
    REVEAL_POSITION = 'REVEAL_POSITION', // scroll editor to reveal a position in center
    SET_RECORDED_CHANGES = 'SET_RECORDED_CHANGES', // what became of each recorded change of a migration script here
    RELOAD_TYPES = 'RELOAD_TYPES', // the "Types" button : every type file is asked for again
    REFRESH_TYPES = 'REFRESH_TYPES', // { since, sources } : the account saved what types are made of (a utility class) : those files are asked again
    // ── iframe → parent ───────────────────────────────────────────────────────
    FRAME_BOOT = 'FRAME_BOOT', // iframe → parent: the page started (its first line of script, before Monaco is loaded)
    EDITOR_READY = 'EDITOR_READY',
    CONTENT_CHANGED = 'CONTENT_CHANGED',
    BLUR = 'BLUR',
    VALUE_RESPONSE = 'VALUE_RESPONSE',
    CURSOR_POSITION_CHANGED = 'CURSOR_POSITION_CHANGED',
    CURSOR_SELECTION_CHANGED = 'CURSOR_SELECTION_CHANGED',
    FONT_SIZE_CHANGED = 'FONT_SIZE_CHANGED',
    ACTION_TRIGGERED = 'ACTION_TRIGGERED', // iframe → parent: user triggered a registered action ({ actionId })
    TYPES_LOADING = 'TYPES_LOADING', // iframe → parent: types fetch started
    TYPES_LOADED = 'TYPES_LOADED', // iframe → parent: types fetch finished
    POINTER_DOWN = 'POINTER_DOWN', // iframe → parent: a mouse button / finger went down inside the editor page
}

export interface IMonacoIframeMessage {
    type: EMonacoIframeCmd;
    payload?: any;
    requestId?: string;
}

/** What became of one recorded change on this server, as the editor marks it. */
export interface IRecordedChangeState {
    /** on : made here ; warn : waits to be made here ; bad : failed here ; info : taken as made here. */
    tone: 'on' | 'warn' | 'bad' | 'info';
    label: string;
    detail?: string;
    /** When (ISO 8601). */
    at?: string;
}

/** The recorded changes of a script by their ids, as `SET_RECORDED_CHANGES` carries them. */
export interface IRecordedChangeStates {
    [id: string]: IRecordedChangeState;
}

/**
 * What an editor is written in, for its types : code which runs in a sandbox (a custom API, a hook, a utility class…),
 * or settings, the TypeScript which describes an item and which API Maker runs itself when it is saved (the Basic Info
 * of a custom API, the settings of APIs, a schema, a secret).
 */
export type EMonacoTypesFor = 'code' | 'settings';

export interface IMonacoIframeLoadTypesPayload {
    hostAndPort: string;
    adminId: string;
    token: string;
    typesRequestBody: any;
    typesUrl: string;
    /**
     * `settings` : the editor is given what settings find when API Maker runs them, in place of the declarations of
     * Node.js and of the packages of the account (`getTypeSources` of src/assets/public/monaco-editor/index.js).
     */
    typesFor?: EMonacoTypesFor;
}

export interface IMonacoIframeDiffPayload {
    text: string;
    editedText: string;
    language: string;
    isEditable: boolean;
    isReadOnly: boolean;
    /** false shows the two sides inlined in one single editor. Defaults to the side by side layout. */
    renderSideBySide?: boolean;
}
