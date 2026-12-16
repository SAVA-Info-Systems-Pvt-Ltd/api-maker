/* eslint-disable */
/* global monaco */

(function() {
    // ── Message types (must match EMonacoIframeCmd) ─────────────────────
    const CMD = {
        SET_VALUE: 'SET_VALUE',
        GET_VALUE: 'GET_VALUE',
        SET_OPTIONS: 'SET_OPTIONS',
        SET_THEME: 'SET_THEME',
        SET_LANGUAGE: 'SET_LANGUAGE',
        FORMAT_DOCUMENT: 'FORMAT_DOCUMENT',
        INSERT_AT_CURSOR: 'INSERT_AT_CURSOR',
        APPEND_VALUE: 'APPEND_VALUE',
        SET_EXTRA_LIBS: 'SET_EXTRA_LIBS',
        SET_TS_COMPILER_OPTIONS: 'SET_TS_COMPILER_OPTIONS',
        SET_TS_DIAGNOSTICS_OPTIONS: 'SET_TS_DIAGNOSTICS_OPTIONS',
        LOAD_TYPES: 'LOAD_TYPES',
        INIT_DIFF: 'INIT_DIFF',
        RESET: 'RESET',
        FOCUS: 'FOCUS',
        SET_POSITION: 'SET_POSITION',
        SET_SELECTION: 'SET_SELECTION',
        SET_SCROLL_TOP: 'SET_SCROLL_TOP',
        SET_SCROLL_LEFT: 'SET_SCROLL_LEFT',
        TRIGGER: 'TRIGGER',
        ADD_ACTION: 'ADD_ACTION',
        DELTA_DECORATIONS: 'DELTA_DECORATIONS',
        REMOVE_DECORATIONS: 'REMOVE_DECORATIONS',
        REVEAL_POSITION: 'REVEAL_POSITION',
        SET_RECORDED_CHANGES: 'SET_RECORDED_CHANGES',
        EDITOR_READY: 'EDITOR_READY',
        CONTENT_CHANGED: 'CONTENT_CHANGED',
        BLUR: 'BLUR',
        VALUE_RESPONSE: 'VALUE_RESPONSE',
        CURSOR_POSITION_CHANGED: 'CURSOR_POSITION_CHANGED',
        CURSOR_SELECTION_CHANGED: 'CURSOR_SELECTION_CHANGED',
        FONT_SIZE_CHANGED: 'FONT_SIZE_CHANGED',
        ACTION_TRIGGERED: 'ACTION_TRIGGERED',
        TYPES_LOADING: 'TYPES_LOADING',
        TYPES_LOADED: 'TYPES_LOADED',
        POINTER_DOWN: 'POINTER_DOWN',
        RELOAD_TYPES: 'RELOAD_TYPES',
        REFRESH_TYPES: 'REFRESH_TYPES', // { since, sources } : the account saved what these type files are made of
    };

    let editorInstance = null;
    let diffEditorInstance = null;
    /**
     * Set while an append is being applied, to stop the content-change listener below shipping the whole
     * document back to the parent.
     *
     * That listener sends `editor.getValue()` on every model change, which is right for an edited file
     * and catastrophic for a streaming log: each appended handful of lines would serialise the entire
     * multi-megabyte document and postMessage it across the iframe boundary, which is precisely the cost
     * the append path exists to avoid. The append sends its own valueless notification instead.
     */
    let suppressContentBroadcast = false;
    const registeredActionIds = {};

    // decorationMap: parentId → monacoDecorationId[]
    let decorationMap = {};

    // ── Helpers ─────────────────────────────────────────────────────────
    function sendToParent(msg) {
        window.parent.postMessage(msg, '*');
    }

    // A click in this page never reaches the document of the admin panel, so its open dropdowns and menus
    // do not see it as a click outside of them. The parent is told, and repeats the click on the iframe
    // element. Capture phase : Monaco stops some of its mouse events.
    window.addEventListener('pointerdown', function() {
        sendToParent({ type: CMD.POINTER_DOWN });
    }, true);

    // The font of the editors as they come. Keep identical to EDITOR_FONT_STACK of appearance-engine.ts and to
    // getDefaultOptions() of MonacoEditorC : a different text, even for the same fonts, makes Monaco measure again.
    const DEFAULT_FONT_FAMILY = '"JetBrains Mono", "MonoLisa", "Cascadia Code", "Cascadia Mono", '
        + 'ui-monospace, "SF Mono", "SFMono-Regular", Menlo, Monaco, Consolas, '
        + '"DejaVu Sans Mono", "Liberation Mono", "Courier New", monospace';

    // The font of the code the person chose on the Appearance page of the panel (AM_EDITOR_FONT, which the panel writes
    // for this page) : { family, weight, css } — its fontFamily, its fontWeight and the stylesheet of Google Fonts it
    // needs. Nothing : JetBrains Mono, regular, as the editors come.
    function appearanceEditorFont() {
        try {
            const font = JSON.parse(localStorage.getItem('AM_EDITOR_FONT') || 'null');
            return font && typeof font.family === 'string' && font.family ? font : null;
        } catch (e) {
            return null;
        }
    }

    let editorFont = appearanceEditorFont();

    // The first family of a fontFamily, as document.fonts.load() takes it.
    function firstFamily(family) {
        return String(family).split(',')[0].trim();
    }

    // Once the letters of the font are there the editors measure them again : Monaco measures once, and the cursor and
    // the selections would keep the widths of the font shown while it loaded.
    function remeasureWhenLoaded(font) {
        if (!font || typeof monaco === 'undefined' || !monaco.editor) return;
        const remeasure = function() {
            monaco.editor.remeasureFonts();
        };
        try {
            document.fonts.load(font.weight + ' 14px ' + firstFamily(font.family)).then(remeasure, remeasure);
        } catch (e) {
            remeasure();
        }
    }

    // The stylesheet of Google Fonts of the font, asked for once : the browser fetches the files of the weights drawn.
    function loadEditorFont(font) {
        if (!font || !font.css) return;
        const there = Array.prototype.some.call(document.querySelectorAll('link[data-am-editor-font]'), function(link) {
            return link.getAttribute('href') === font.css;
        });
        if (there) return;
        const link = document.createElement('link');
        link.rel = 'stylesheet';
        link.href = font.css;
        link.setAttribute('data-am-editor-font', '');
        link.onload = function() {
            if (font === editorFont) remeasureWhenLoaded(font);
        };
        document.head.appendChild(link);
    }

    loadEditorFont(editorFont);

    // The font of the person in options sent to an editor : the panel sends the family of the editors as they come
    // (MonacoEditorC), and a page opened before the person changed the font keeps sending the one of then.
    function withEditorFont(options) {
        if (!options || !Object.prototype.hasOwnProperty.call(options, 'fontFamily')) return options;
        const copy = Object.assign({}, options);
        copy.fontFamily = editorFont ? editorFont.family : DEFAULT_FONT_FAMILY;
        copy.fontWeight = editorFont ? String(editorFont.weight) : 'normal';
        return copy;
    }

    // The size of the text the person chose on the Appearance page of the panel (AM_APPEARANCE, shared localStorage) :
    // the size of code, until the person zooms an editor (MONACO_FONT_SIZE).
    function appearanceTextSize() {
        try {
            const size = Number((JSON.parse(localStorage.getItem('AM_APPEARANCE') || '{}') || {}).textSize);
            return size >= 10 && size <= 20 ? size : 0;
        } catch (e) {
            return 0;
        }
    }

    function getLocalFontSize() {
        return Number(localStorage.getItem('MONACO_FONT_SIZE') || 0) || appearanceTextSize() || 14;
    }

    // The size of code changes with the size of the text of the panel : a size the person did not choose by zooming,
    // so it is not kept as theirs (MONACO_FONT_SIZE).
    let sizeOfThePanel = false;

    function isToggleZoomShortcut(event) {
        const hasPrimaryModifier = event.ctrlKey || event.metaKey;
        return hasPrimaryModifier
            && event.altKey
            && event.shiftKey
            && (event.code === 'Backslash' || event.key === '\\' || event.key === '|');
    }

    function triggerRegisteredAction(actionId) {
        if (!registeredActionIds[actionId]) return;
        sendToParent({
            type: CMD.ACTION_TRIGGERED,
            payload: { actionId },
        });
    }

    // ── Editor-instance ready queue ─────────────────────────────────────
    // Operations that arrive before the editor is created are queued and
    // flushed once the instance is available. This avoids silently dropping
    // commands sent before EDITOR_READY (or between RESET and re-create).
    const pendingEditorCallbacks = [];

    function whenEditorReady(fn) {
        if (editorInstance) {
            try {
                fn(editorInstance);
            } catch (e) {
                console.error('[monaco-iframe] whenEditorReady callback failed', e);
            }
            return;
        }
        pendingEditorCallbacks.push(fn);
    }

    function flushPendingEditorCallbacks() {
        if (!editorInstance || pendingEditorCallbacks.length === 0) return;
        const callbacks = pendingEditorCallbacks.splice(0);
        callbacks.forEach(function(cb) {
            try {
                cb(editorInstance);
            } catch (e) {
                console.error('[monaco-iframe] Pending editor callback failed', e);
            }
        });
    }

    // ── The tables of the account ───────────────────────────────────────
    // One more answer of the server ("language-types"), fetched and kept with the type files below : the tables of the
    // account with their columns, which the statements of a migration script name.
    let languageTypes = null;

    function isLanguageTypes(files) {
        return !!files && typeof files.tables === 'object' && !!files.tables;
    }

    // ── The recorded changes of a migration script ──────────────────────
    // recorded-changes.js : the statements of the list a migration script holds are coloured as the SQL of their
    // database, the tables of that database are offered in them (from the same answer of the server as above), and what
    // became of each change on this server shows beside it when the page says it (SET_RECORDED_CHANGES). Registered
    // before the editor exists : its grammar of TypeScript is the one every TypeScript editor of this page starts with.
    if (window.AmRecordedChanges) {
        window.AmRecordedChanges.register(monaco, {
            tables: function() {
                return languageTypes && languageTypes.tables;
            },
        });
    }

    // ── Type files of the TypeScript editors ────────────────────────────
    // What the TypeScript service of an editor needs to understand the code : the types of API Maker (two files of
    // the admin panel), of the packages ("get-common-types-from-be", megabytes), of the utility classes and of
    // the database tables. The last of the sources is the tables with their columns (see above).
    //
    // An editor of settings (the Basic Info of a custom API, the settings of APIs, a schema, a secret)
    // is given other files than an editor of code : settings are run by API Maker itself, in no sandbox,
    // so they have no package of npm and nothing of Node.js but a few names. In place of the packages such an editor
    // is given what settings find ("settings-types", a small file of the server), and then offers what is there
    // and marks what is not. See getTypeSources.
    //
    // An editor takes what is already known at once, and asks the server only for what can have changed :
    //  - known to the page : one copy for all its editors, kept by the window of the admin panel (every editor
    //    is an iframe of it);
    //  - known to the browser : IndexedDB. The files are megabytes, the 5 MB of localStorage held one or two
    //    sets of them and then refused every other one. They are valid as long as the mark in localStorage is
    //    there : the admin panel empties localStorage on logout, which drops these files with it.
    //
    // It used to wait for every answer of the server, one after the other, before TypeScript got anything, and
    // 5 seconds more when the browser had not kept the package types (first visit, every login) : red marks on
    // every API Maker type and no autocomplete meanwhile.
    const TYPES_DB_NAME = 'am-monaco-types';
    const TYPES_DB_STORE = 'files';
    const TYPES_EPOCH_KEY = 'MONACO_TYPES_EPOCH'; // the mark : files of another mark are not used
    const TYPES_LAST_KEY = 'MONACO_TYPES_LAST'; // the last request of types, which the next editor starts with
    const TYPES_FRAME_ATTRIBUTE = 'data-am-monaco-types'; // MonacoEditorC puts it on the iframe of an editor which will ask for types
    const SETTINGS = 'settings'; // what that attribute, and a request of types, say of an editor of settings (IMonacoIframeLoadTypesPayload.typesFor)

    // Whether a request of types is the one of an editor of settings.
    function isForSettings(opts) {
        return !!opts && opts.typesFor === SETTINGS;
    }

    // The last request of types is kept for each kind of editor : an editor of settings which started with the
    // files of an editor of code would hand TypeScript megabytes it then takes away again.
    function lastTypesKey(forSettings) {
        return forSettings ? TYPES_LAST_KEY + '_SETTINGS' : TYPES_LAST_KEY;
    }

    // The window which keeps the one copy. Everything put in it is made by that window (host.JSON.parse,
    // host.indexedDB), never by this page : an object made here would keep this whole page, Monaco included,
    // in memory after its editor is closed.
    function getTypesHost() {
        try {
            const host = window.parent && window.parent !== window ? window.parent : window;
            if (host.document && host.JSON && host.indexedDB) return host; // reading these throws when the parent is another site
        } catch (e) {
        }
        return window;
    }

    // files : key of a source → { file path → content }
    // asked : key → when the server last answered it in this page
    // asking : key → since when an editor is waiting for the server's answer
    // sent : key → when the request of the files known was sent (an answer to a request sent after a save has it)
    function getSharedTypes() {
        const host = getTypesHost();
        if (!host.__amMonacoTypes) host.__amMonacoTypes = host.JSON.parse('{"files":{},"asked":{},"asking":{},"sent":{}}');
        if (!host.__amMonacoTypes.sent) host.__amMonacoTypes.sent = host.JSON.parse('{}');
        return host.__amMonacoTypes;
    }

    function getTypesEpoch() {
        try {
            let epoch = localStorage.getItem(TYPES_EPOCH_KEY);
            if (!epoch) {
                epoch = Date.now().toString(36) + Math.random().toString(36).slice(2);
                localStorage.setItem(TYPES_EPOCH_KEY, epoch);
                clearStoredFiles(); // a new mark = after a logout : the files of the session before are deleted, not only ignored
            }
            return epoch;
        } catch (e) {
            return null; // no localStorage : nothing is kept in the browser
        }
    }

    // Runs "work" on the object store, and gives what it resolves with (null when the browser has no database).
    function withTypesStore(mode, work) {
        return new Promise(function(resolve) {
            let result = null;
            // A database which never answers must not keep the types away : the server is asked instead.
            setTimeout(function() {
                resolve(null);
            }, 2500);
            try {
                const open = getTypesHost().indexedDB.open(TYPES_DB_NAME, 1);
                open.onupgradeneeded = function() {
                    open.result.createObjectStore(TYPES_DB_STORE);
                };
                open.onerror = function() {
                    resolve(null);
                };
                open.onblocked = function() {
                    resolve(null);
                };
                open.onsuccess = function() {
                    const db = open.result;
                    try {
                        const transaction = db.transaction(TYPES_DB_STORE, mode);
                        transaction.oncomplete = function() {
                            db.close();
                            resolve(result);
                        };
                        transaction.onerror = transaction.onabort = function() {
                            db.close();
                            resolve(null);
                        };
                        work(transaction.objectStore(TYPES_DB_STORE), function(value) {
                            result = value;
                        });
                    } catch (e) {
                        db.close();
                        resolve(null);
                    }
                };
            } catch (e) {
                resolve(null);
            }
        });
    }

    function readStoredFiles(key) {
        const epoch = getTypesEpoch();
        if (!epoch) return Promise.resolve(null);
        return withTypesStore('readonly', function(store, give) {
            const request = store.get(key);
            request.onsuccess = function() {
                const record = request.result;
                if (record && record.epoch === epoch && record.files && typeof record.files === 'object') give(record.files);
            };
        });
    }

    function storeFiles(key, files) {
        const epoch = getTypesEpoch();
        if (!epoch) return;
        withTypesStore('readwrite', function(store) {
            store.put({
                epoch,
                files,
                savedAt: Date.now(),
            }, key);
        });
    }

    function clearStoredFiles() {
        return withTypesStore('readwrite', function(store) {
            store.clear();
        });
    }

    // The package types used to be kept here, gzipped, in localStorage. They are megabytes : give the room back.
    (function() {
        try {
            Object.keys(localStorage).forEach(function(key) {
                if (key.indexOf('monaco_ct_') === 0) localStorage.removeItem(key);
            });
        } catch (e) {
        }
    }());

    // The places the type files of a request come from.
    //   refresh "never" : what is known is used until the user asks again with the "Types" button (the server
    //                     reads megabytes from its disk and from the sandbox for this one);
    //   refresh "page"  : asked once per page load (files of the admin panel itself, they change with an upgrade);
    //   refresh "always": asked every time, they change whenever a utility class or a table is saved.
    //
    // An editor of settings (opts.typesFor "settings") is given what settings find in place of the packages, and
    // not the tables with their columns.
    function getTypeSources(opts) {
        const base = opts.hostAndPort;
        const adminId = opts.adminId;
        const forSettings = isForSettings(opts);
        // The packages of a group of separate sandboxes are no business of settings : their request is the same for all.
        const body = JSON.stringify((!forSettings && opts.typesRequestBody) || {});
        const scope = base + '|' + adminId + '|' + body;
        const typesApi = base + '/api/sites/types/' + adminId + '/';
        const apiMaker = {
            key: 'asset|' + opts.typesUrl,
            url: opts.typesUrl,
            filePath: 'file:///node_modules/@types/types/index.d.ts',
            // Code saved before imports the enums of the requests from `store-types` : they are in `types` now.
            also: { 'file:///node_modules/@types/store-types/index.d.ts': 'export * from \'types\';\n' },
            refresh: 'page',
        };
        const utilityClasses = {
            key: 'utility|' + scope,
            url: typesApi + 'utility-class-types',
            body,
            inData: true,
            refresh: 'always',
        };
        const tables = {
            key: 'db|' + base + '|' + adminId,
            url: typesApi + 'db-interfaces',
            body: JSON.stringify({}),
            refresh: 'always',
        };
        if (forSettings) {
            return [
                apiMaker,
                {
                    // What settings find when API Maker runs them : the same for every account, it changes with an upgrade.
                    key: 'settings|' + base,
                    url: typesApi + 'settings-types',
                    body: JSON.stringify({}),
                    inData: true,
                    refresh: 'page',
                },
                utilityClasses,
                tables,
            ];
        }
        return [
            apiMaker,
            {
                key: 'common|' + scope,
                url: typesApi + 'get-common-types-from-be',
                body,
                inData: true,
                refresh: 'never',
            },
            utilityClasses,
            tables,
            {
                // No file of TypeScript : the tables with their columns.
                key: 'tables|' + base + '|' + adminId,
                url: typesApi + 'language-types',
                body: JSON.stringify({}),
                inData: true,
                refresh: 'always',
            },
        ];
    }

    // The answer of the server as { file path → content }, made by the window which keeps it.
    function toTypeFiles(source, text) {
        const host = getTypesHost();
        if (source.filePath) {
            const single = host.JSON.parse('{}');
            single[source.filePath] = text;
            Object.keys(source.also || {}).forEach(function(filePath) {
                single[filePath] = source.also[filePath];
            });
            return single;
        }
        const answer = host.JSON.parse(text);
        const files = source.inData ? answer && answer.data : answer;
        // An error of the server has no files in it : it must not replace the ones which are known.
        if (!files || typeof files !== 'object' || (answer && answer.success === false)) return null;
        return files;
    }

    function askServerForFiles(source, opts) {
        const shared = getSharedTypes();
        const sentAt = Date.now();
        shared.asking[source.key] = sentAt;
        const init = source.body === undefined
            ? undefined
            : {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    authorization: opts.token || '',
                },
                body: source.body,
            };
        // A request for the backend goes inside the encrypted channel of the admin panel when the panel offers it
        // (SecureChannelCS, as window.__amSecureFetch) : the token of the panel goes with it.
        const panel = getTypesHost();
        const send = typeof panel.__amSecureFetch === 'function'
            ? function(url, options) { return panel.__amSecureFetch(url, options); }
            : function(url, options) { return fetch(url, options); };
        return send(source.url, init).then(function(response) {
            if (!response.ok) throw new Error('HTTP ' + response.status);
            return response.text();
        }).then(function(text) {
            const files = toTypeFiles(source, text);
            if (!files) throw new Error('no type files in the answer');
            shared.files[source.key] = files;
            shared.asked[source.key] = Date.now();
            shared.sent[source.key] = sentAt;
            storeFiles(source.key, files);
            return files;
        }).catch(function(e) {
            console.error('[monaco-iframe] Failed to load types from ' + source.url, e);
            return null;
        }).then(function(files) {
            delete shared.asking[source.key];
            return files;
        });
    }

    // Several editors of a page open together : the megabytes are asked for once, the others take that answer.
    // An editor closed while it was asking leaves its mark behind : nobody waits longer than a few seconds for it.
    function waitForOtherEditor(source, maxWaitMs) {
        const shared = getSharedTypes();
        return new Promise(function(resolve) {
            const started = Date.now();
            const timer = setInterval(function() {
                if (shared.files[source.key]) {
                    clearInterval(timer);
                    resolve(shared.files[source.key]);
                } else if (!shared.asking[source.key] || Date.now() - started > maxWaitMs) {
                    clearInterval(timer);
                    resolve(null);
                }
            }, 25);
        });
    }

    // Another editor asked for files after a change : its answer, or null when it gave up (or failed) meanwhile.
    function waitForFreshFiles(source, changedAt, maxWaitMs) {
        const shared = getSharedTypes();
        return new Promise(function(resolve) {
            const started = Date.now();
            const timer = setInterval(function() {
                if (shared.files[source.key] && (shared.sent[source.key] || 0) >= changedAt) {
                    clearInterval(timer);
                    resolve(shared.files[source.key]);
                } else if (!shared.asking[source.key] || Date.now() - started > maxWaitMs) {
                    clearInterval(timer);
                    resolve(null);
                }
            }, 25);
        });
    }

    function getFilesFromServer(source, opts, changedAt) {
        const shared = getSharedTypes();
        const since = shared.asking[source.key];
        // The account saved something these files are made of (a utility class) : every editor of the panel asks at the
        // same moment, the server is asked once. Files asked after the change are fresh, the ones asked before are not.
        if (changedAt) {
            if (shared.files[source.key] && (shared.sent[source.key] || 0) >= changedAt) return Promise.resolve(shared.files[source.key]);
            if (since && since >= changedAt && Date.now() - since <= 4000) {
                return waitForFreshFiles(source, changedAt, 4000).then(function(files) {
                    return files || askServerForFiles(source, opts);
                });
            }
            return askServerForFiles(source, opts);
        }
        if (source.refresh === 'always' || !since || Date.now() - since > 4000) return askServerForFiles(source, opts);
        return waitForOtherEditor(source, 4000).then(function(files) {
            return files || askServerForFiles(source, opts);
        });
    }

    const storedFilesReads = {}; // key → the read of the browser's copy which is under way

    // What is known without the server : the copy of the page, else the one of the browser. The editor reads
    // the browser's copy when it starts, and its page asks for the same types a moment later : one read serves both.
    function getKnownFiles(source) {
        const shared = getSharedTypes();
        if (shared.files[source.key]) return Promise.resolve(shared.files[source.key]);
        if (!storedFilesReads[source.key]) {
            storedFilesReads[source.key] = readStoredFiles(source.key).then(function(files) {
                delete storedFilesReads[source.key];
                if (files && !shared.files[source.key]) shared.files[source.key] = files;
                return shared.files[source.key] || null;
            });
        }
        return storedFilesReads[source.key];
    }

    const appliedTypeFiles = new Map(); // file path → { content, handle } : what the TypeScript of this editor has now

    // Gives TypeScript these files and touches only what differs. setExtraLibs() hands every file over as a new
    // one, and TypeScript then reads all the megabytes again because one utility class changed, or nothing did.
    // exact : files which are not in the list are taken away (the list is the whole answer of a request).
    function applyTypeFiles(fileMaps, exact) {
        const wanted = new Map();
        fileMaps.forEach(function(files) {
            if (!files) return;
            // The tables of the account are read by recorded-changes.js : TypeScript is given none of them.
            if (isLanguageTypes(files)) {
                languageTypes = files;
                return;
            }
            Object.keys(files).forEach(function(filePath) {
                if (typeof files[filePath] === 'string') wanted.set(filePath, files[filePath]);
            });
        });
        if (exact) {
            appliedTypeFiles.forEach(function(applied, filePath) {
                if (wanted.has(filePath)) return;
                applied.handle.dispose();
                appliedTypeFiles.delete(filePath);
            });
        }
        const defaults = monaco.languages.typescript.typescriptDefaults;
        wanted.forEach(function(content, filePath) {
            const applied = appliedTypeFiles.get(filePath);
            if (applied && applied.content === content) return;
            appliedTypeFiles.set(filePath, {
                content,
                handle: defaults.addExtraLib(content, filePath),
            });
        });
    }

    // ── Error marks while the types are on their way ────────────────────
    // TypeScript checks the code the moment it has a model. An editor which has no types yet (first visit, right
    // after a login : nothing is known, and the page asks for the types a moment or a second later) gets every
    // API Maker type and every package marked as an error, until the types are here. Those marks are held back
    // until the first complete set of types is with TypeScript, 4 seconds at the most.
    let holdTypeScriptMarks = false;
    let holdTypeScriptMarksTimer = null;
    let typeScriptRechecks = 0;
    let typesPreloading = false; // the types of the last request are being read from the browser (preloadLastTypes)

    // The iframe element of this page, in the admin panel, says whether this editor will ask for types.
    function isEditorWithTypes() {
        try {
            return !!window.frameElement && window.frameElement.hasAttribute(TYPES_FRAME_ATTRIBUTE);
        } catch (e) {
            return false;
        }
    }

    // The last request of types of this page (loadTypes) : the "Types" button asks it again.
    let lastLoadTypesOpts = null;

    // And for what : the types of settings, or the ones of code. What the page was asked last says it : one editor
    // shows both in turn (the IDE of an editor of settings shows code). Before any request, what its iframe says.
    function isEditorOfSettings() {
        if (lastLoadTypesOpts) return isForSettings(lastLoadTypesOpts);
        try {
            return !!window.frameElement && window.frameElement.getAttribute(TYPES_FRAME_ATTRIBUTE) === SETTINGS;
        } catch (e) {
            return false;
        }
    }

    // Called when the code becomes a TypeScript model. Not while the known types are being read : they are with
    // TypeScript long before its worker has started (it loads 5 MB of script first), so its first check has them.
    function holdTypeScriptMarksUntilTypes() {
        if (holdTypeScriptMarks || typesPreloading || appliedTypeFiles.size > 0 || !isEditorWithTypes()) return;
        holdTypeScriptMarks = true;
        holdTypeScriptMarksTimer = setTimeout(showTypeScriptMarks, 4000);
    }

    monaco.editor.onDidChangeMarkers(function(uris) {
        if (!holdTypeScriptMarks) return;
        uris.forEach(function(uri) {
            const model = monaco.editor.getModel(uri);
            if (model && monaco.editor.getModelMarkers({
                resource: uri,
                owner: 'typescript',
            }).length) monaco.editor.setModelMarkers(model, 'typescript', []);
        });
    });

    // ── Why a module is not there, in an editor of settings ─────────────
    // Of a package of npm, or of a module of Node.js settings do not have, TypeScript says that it finds no such
    // module, and no more. An editor of settings says why, next to it : what settings have, in the words their
    // save answers when the code is saved all the same.
    const SETTINGS_OWNER = 'am-settings';
    const MODULE_NOT_FOUND = '2307'; // the code of « Cannot find module … » of TypeScript
    const SETTINGS_HAVE = 'Settings are run by the server itself when they are saved, not in a sandbox. They have what '
        + 'JavaScript itself has, \'types\', the utility classes of the account which are written in TypeScript or '
        + 'JavaScript, \'crypto\', \'buffer\' and \'util\' : not the packages of npm, nor the other modules of Node.js.';
    const explainedModules = {}; // model → the places which are explained now : a change of them is written once

    monaco.editor.onDidChangeMarkers(function(uris) {
        const ofSettings = isEditorOfSettings();
        uris.forEach(function(uri) {
            const model = monaco.editor.getModel(uri);
            if (!model) return;
            // An editor which holds code now, after settings : what was explained there is taken away.
            const missing = !ofSettings ? [] : monaco.editor.getModelMarkers({
                resource: uri,
                owner: 'typescript',
            }).filter(function(marker) {
                return String(marker.code) === MODULE_NOT_FOUND;
            });
            const places = missing.map(function(marker) {
                return [marker.startLineNumber, marker.startColumn, marker.endLineNumber, marker.endColumn].join(':');
            }).join('|');
            // Writing these marks is a change of marks too : the same places are not written again.
            const key = uri.toString();
            if ((explainedModules[key] || '') === places) return;
            explainedModules[key] = places;
            monaco.editor.setModelMarkers(model, SETTINGS_OWNER, missing.map(function(marker) {
                return {
                    severity: monaco.MarkerSeverity.Info,
                    message: SETTINGS_HAVE,
                    startLineNumber: marker.startLineNumber,
                    startColumn: marker.startColumn,
                    endLineNumber: marker.endLineNumber,
                    endColumn: marker.endColumn,
                };
            }));
        });
    });

    function showTypeScriptMarks() {
        if (!holdTypeScriptMarks) return;
        holdTypeScriptMarks = false;
        clearTimeout(holdTypeScriptMarksTimer);
        // TypeScript checks every model again when its type files change : a file which comes and goes at once
        // changes nothing for it, and puts the marks of now on the code.
        monaco.languages.typescript.typescriptDefaults.addExtraLib('', 'file:///am-recheck-' + (++typeScriptRechecks) + '.d.ts').dispose();
    }

    // The types are with TypeScript. Its worker answers in the order it was asked : once it has answered a
    // question asked now, every check from before the types has come back (and was held), and the marks can show.
    function showTypeScriptMarksAfterTypes() {
        if (!holdTypeScriptMarks) return;
        // In a timer : Monaco hands the new files to its worker in a timer of its own, which was set before this one.
        setTimeout(function() {
            const model = monaco.editor.getModels().find(function(m) {
                return m.getLanguageId() === 'typescript';
            });
            if (!model) {
                showTypeScriptMarks();
                return;
            }
            monaco.languages.typescript.getTypeScriptWorker().then(function(getWorker) {
                return getWorker(model.uri);
            }).then(function(worker) {
                return worker.getSyntacticDiagnostics(model.uri.toString());
            }).then(showTypeScriptMarks, showTypeScriptMarks);
        }, 0);
    }

    // TypeScript restarts its worker (5 MB of script, then every type file again) whenever its options are set,
    // also to what they already are. The pages send the same options every time they ask for types.
    function sameOptions(a, b) {
        const normal = function(options) {
            const sorted = {};
            Object.keys(options || {}).sort().forEach(function(key) {
                sorted[key] = options[key];
            });
            return JSON.stringify(sorted);
        };
        return normal(a) === normal(b);
    }

    // The colours of the editors are steps of the palette of the panel (assets/styles/root-styles.css) : Monaco takes
    // them as '#rrggbb' strings (two more digits for an alpha), and the colours of the tokens of code without the '#'.
    const palette = getComputedStyle(document.documentElement);
    function tok(step, alpha) {
        return palette.getPropertyValue(step).trim() + (alpha || '');
    }
    function ink(step) {
        return tok(step).slice(1);
    }

    function defineThemes() {
        // ── VS Code Dark+ theme ─────────────────────────────────────────────
        monaco.editor.defineTheme('vscode-dark-plus', {
            base: 'vs-dark',
            inherit: true,
            rules: [
                {
                    token: 'comment',
                    foreground: ink('--am-green-47'),
                    fontStyle: 'italic',
                },
                {
                    token: 'comment.line',
                    foreground: ink('--am-green-47'),
                    fontStyle: 'italic',
                },
                {
                    token: 'comment.block',
                    foreground: ink('--am-green-47'),
                    fontStyle: 'italic',
                },
                {
                    token: 'keyword',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'keyword.control',
                    foreground: ink('--am-pink-66'),
                },
                {
                    token: 'keyword.operator',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'storage.type',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'storage.modifier',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'type',
                    foreground: ink('--am-teal-55'),
                },
                {
                    token: 'entity.name.type',
                    foreground: ink('--am-teal-55'),
                },
                {
                    token: 'entity.name.class',
                    foreground: ink('--am-teal-55'),
                },
                {
                    token: 'support.type',
                    foreground: ink('--am-teal-55'),
                },
                {
                    token: 'entity.name.function',
                    foreground: ink('--am-yellow-76'),
                },
                {
                    token: 'support.function',
                    foreground: ink('--am-yellow-76'),
                },
                {
                    token: 'identifier',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'string',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'string.template',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'number',
                    foreground: ink('--am-green-73'),
                },
                {
                    token: 'constant.language',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'variable',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'variable.parameter',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'variable.language',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'operator',
                    foreground: ink('--am-slate-84'),
                },
                {
                    token: 'delimiter',
                    foreground: ink('--am-slate-84'),
                },
                {
                    token: 'annotation',
                    foreground: ink('--am-yellow-76'),
                },
                {
                    token: 'regexp',
                    foreground: ink('--am-red-62'),
                },
                // The SQL of the statements of recorded changes : the base theme paints its texts red, the words it knows
                // (DEFAULT, CURRENT_TIMESTAMP) magenta and its operators (NOT NULL, AND, IS) grey. Same colours as the code.
                {
                    token: 'string.sql',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'predefined.sql',
                    foreground: ink('--am-yellow-76'),
                },
                {
                    token: 'operator.sql',
                    foreground: ink('--am-blue-59'),
                },
                {
                    token: 'key',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'string.key.json',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'string.value.json',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'tag.css',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'tag.scss',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'tag.less',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'entity.name.tag.css',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'attribute.name.css',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'attribute.name.scss',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'attribute.name.less',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'attribute.value.css',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'attribute.value.scss',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'attribute.value.less',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'attribute.value.number.css',
                    foreground: ink('--am-green-73'),
                },
                {
                    token: 'attribute.value.unit.css',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'attribute.value.hex.css',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'string.css',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'string.scss',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'string.less',
                    foreground: ink('--am-orange-64'),
                },
                {
                    token: 'keyword.css',
                    foreground: ink('--am-pink-66'),
                },
                {
                    token: 'keyword.scss',
                    foreground: ink('--am-pink-66'),
                },
                {
                    token: 'keyword.less',
                    foreground: ink('--am-pink-66'),
                },
                {
                    token: 'number.css',
                    foreground: ink('--am-green-73'),
                },
                {
                    token: 'number.scss',
                    foreground: ink('--am-green-73'),
                },
                {
                    token: 'delimiter.css',
                    foreground: ink('--am-slate-84'),
                },
                {
                    token: 'delimiter.scss',
                    foreground: ink('--am-slate-84'),
                },
                {
                    token: 'delimiter.less',
                    foreground: ink('--am-slate-84'),
                },
                {
                    token: 'pseudo.css',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'unit.css',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'variable.css',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'variable.scss',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'variable.less',
                    foreground: ink('--am-blue-80'),
                },
                {
                    token: 'selector.css',
                    foreground: ink('--am-amber-67'),
                },
                {
                    token: 'operator.css',
                    foreground: ink('--am-slate-84'),
                },
                // The tokens the other grammars of the editors name : HTML, Dockerfiles, shell scripts, YAML.
                { token: 'metatag', foreground: ink('--am-blue-59') },
                { token: 'attribute', foreground: ink('--am-teal-55') },
                { token: 'namespace', foreground: ink('--am-teal-55') },
                { token: 'type.identifier', foreground: ink('--am-teal-55') },
                { token: 'keyword.type', foreground: ink('--am-blue-59') },
                { token: 'predefined', foreground: ink('--am-yellow-76') },
                { token: 'string.escape', foreground: ink('--am-amber-67') },
                { token: 'variable.predefined', foreground: ink('--am-blue-59') },
                { token: 'decorator', foreground: ink('--am-yellow-76') },
            ],
            colors: {
                // Brand dark surface: deep navy (matches app dark theme #0e1726 navy
                // base) with a soft blue-tinted off-white foreground for readability.
                'editor.background': tok('--am-slate-09'),
                'editor.foreground': tok('--am-slate-88'),
                'editor.lineHighlightBackground': tok('--am-slate-17'),
                // Selection / highlights tinted toward brand blue. A brighter,
                // more opaque blue so the whole selected region reads as one clean
                // block (the previous low-alpha #0C53A455 looked patchy on dark code).
                'editor.selectionBackground': tok('--am-blue-45', 'AA'),
                'editor.inactiveSelectionBackground': tok('--am-blue-45', '55'),
                'editor.selectionHighlightBackground': tok('--am-blue-45', '40'),
                'editor.wordHighlightBackground': tok('--am-blue-28', '88'),
                'editor.wordHighlightStrongBackground': tok('--am-green-27', '55'),
                'editorLineNumber.foreground': tok('--am-blue-49'),
                'editorLineNumber.activeForeground': tok('--am-blue-76'),
                'editorCursor.foreground': tok('--am-blue-66'),
                'editorWhitespace.foreground': tok('--am-slate-27'),
                'editorIndentGuide.background': tok('--am-slate-25b'),
                'editorIndentGuide.activeBackground': tok('--am-slate-44'),
                'editorBracketMatch.background': tok('--am-green-19', '1A'),
                'editorBracketMatch.border': tok('--am-slate-53'),
                'editor.findMatchBackground': tok('--am-slate-37'),
                'editor.findMatchHighlightBackground': tok('--am-orange-46', '55'),
                'editorOverviewRuler.findMatchForeground': tok('--am-amber-43', '7E'),
                // Autocomplete (IntelliSense) + hover widgets — brand navy surface
                // and brand-blue selection, matching the editor + context menu.
                'editorSuggestWidget.background': tok('--am-slate-12'),
                'editorSuggestWidget.border': tok('--am-slate-21b'),
                'editorSuggestWidget.foreground': tok('--am-slate-88'),
                'editorSuggestWidget.selectedBackground': tok('--am-blue-35'),
                'editorSuggestWidget.selectedForeground': tok('--am-slate-100'),
                'editorSuggestWidget.selectedIconForeground': tok('--am-slate-100'),
                'editorSuggestWidget.highlightForeground': tok('--am-blue-66'),
                'editorSuggestWidget.focusHighlightForeground': tok('--am-blue-76'),
                'editorHoverWidget.background': tok('--am-slate-12'),
                'editorHoverWidget.border': tok('--am-slate-21b'),
                'editorHoverWidget.foreground': tok('--am-slate-88'),
                'peekView.border': tok('--am-blue-42'),
                'peekViewEditor.background': tok('--am-blue-10'),
                'peekViewResult.background': tok('--am-slate-15c'),
                // Scrollbar slider — brand blue/green tinted (matches the app's
                // brand scrollbar standard). The gradient thumb is applied via CSS
                // in index.html; these flat values are the fallback / overview-ruler
                // slider color.
                'scrollbarSlider.background': tok('--am-blue-28', '99'),
                'scrollbarSlider.hoverBackground': tok('--am-blue-37', 'CC'),
                'scrollbarSlider.activeBackground': tok('--am-teal-26', 'CC'),
                // Context menu (right-click) — brand navy surface, brand-blue
                // selected item, matching the app dark theme.
                'menu.background': tok('--am-slate-12'),
                'menu.foreground': tok('--am-slate-88'),
                'menu.border': tok('--am-slate-21b'),
                'menu.selectionBackground': tok('--am-blue-35'),
                'menu.selectionForeground': tok('--am-slate-100'),
                'menu.selectionBorder': tok('--am-blue-35'),
                'menu.separatorBackground': tok('--am-slate-21b'),
                // Command palette / quick-open (F1, Ctrl/Cmd+P) — brand navy surface,
                // brand-blue search box + selected row, matching the context menu.
                'quickInput.background': tok('--am-slate-12'),
                'quickInput.foreground': tok('--am-slate-88'),
                'quickInputList.focusBackground': tok('--am-blue-35'),
                'quickInputList.focusForeground': tok('--am-slate-100'),
                'quickInputList.focusIconForeground': tok('--am-slate-100'),
                'pickerGroup.foreground': tok('--am-blue-66'),
                'pickerGroup.border': tok('--am-slate-21b'),
                'input.background': tok('--am-slate-09'),
                'input.foreground': tok('--am-slate-88'),
                'input.border': tok('--am-slate-21b'),
                'input.placeholderForeground': tok('--am-blue-49'),
                'inputOption.activeBorder': tok('--am-blue-35'),
                'inputOption.activeBackground': tok('--am-blue-35', '55'),
                'focusBorder': tok('--am-blue-66'),
                'widget.shadow': tok('--am-slate-00', '66'),
                'keybindingLabel.background': tok('--am-slate-09'),
                'keybindingLabel.foreground': tok('--am-slate-88'),
                'keybindingLabel.border': tok('--am-slate-21b'),
                'keybindingLabel.bottomBorder': tok('--am-slate-21b'),
            },
        });

        // ── VS Code Light+ theme (used when the app is in LIGHT mode) ───────
        monaco.editor.defineTheme('vscode-light-plus', {
            base: 'vs',
            inherit: true,
            rules: [
                // Comments — green
                { token: 'comment', foreground: ink('--am-green-25'), fontStyle: 'italic' },
                { token: 'comment.line', foreground: ink('--am-green-25'), fontStyle: 'italic' },
                { token: 'comment.block', foreground: ink('--am-green-25'), fontStyle: 'italic' },
                // Keywords — blue, control flow — magenta
                { token: 'keyword', foreground: ink('--am-blue-50') },
                { token: 'keyword.control', foreground: ink('--am-violet-43') },
                { token: 'keyword.operator', foreground: ink('--am-blue-50') },
                { token: 'storage.type', foreground: ink('--am-blue-50') },
                { token: 'storage.modifier', foreground: ink('--am-blue-50') },
                // Types / classes — teal
                { token: 'type', foreground: ink('--am-cyan-37') },
                { token: 'entity.name.type', foreground: ink('--am-cyan-37') },
                { token: 'entity.name.class', foreground: ink('--am-cyan-37') },
                { token: 'support.type', foreground: ink('--am-cyan-37') },
                // Functions — olive/brown
                { token: 'entity.name.function', foreground: ink('--am-amber-31') },
                { token: 'support.function', foreground: ink('--am-amber-31') },
                // Identifiers / variables — dark blue
                { token: 'identifier', foreground: ink('--am-blue-25') },
                { token: 'variable', foreground: ink('--am-blue-25') },
                { token: 'variable.parameter', foreground: ink('--am-blue-25') },
                { token: 'variable.language', foreground: ink('--am-blue-50') },
                // Strings — red/brown
                { token: 'string', foreground: ink('--am-red-36') },
                { token: 'string.template', foreground: ink('--am-red-36') },
                // Numbers / constants
                { token: 'number', foreground: ink('--am-green-29') },
                { token: 'constant.language', foreground: ink('--am-blue-50') },
                { token: 'constant.numeric', foreground: ink('--am-green-29') },
                // Punctuation
                { token: 'operator', foreground: ink('--am-slate-00') },
                { token: 'delimiter', foreground: ink('--am-slate-00') },
                { token: 'annotation', foreground: ink('--am-amber-31') },
                { token: 'regexp', foreground: ink('--am-pink-31') },
                // The SQL of the statements of recorded changes (see the dark theme).
                { token: 'string.sql', foreground: ink('--am-red-36') },
                { token: 'predefined.sql', foreground: ink('--am-amber-31') },
                { token: 'operator.sql', foreground: ink('--am-blue-50') },
                // JSON
                { token: 'key', foreground: ink('--am-blue-34') },
                { token: 'string.key.json', foreground: ink('--am-blue-34') },
                { token: 'string.value.json', foreground: ink('--am-red-36') },
                // CSS / SCSS / LESS
                { token: 'tag.css', foreground: ink('--am-red-25') },
                { token: 'tag.scss', foreground: ink('--am-red-25') },
                { token: 'tag.less', foreground: ink('--am-red-25') },
                { token: 'entity.name.tag.css', foreground: ink('--am-red-25') },
                { token: 'attribute.name.css', foreground: ink('--am-red-51') },
                { token: 'attribute.name.scss', foreground: ink('--am-red-51') },
                { token: 'attribute.name.less', foreground: ink('--am-red-51') },
                { token: 'attribute.value.css', foreground: ink('--am-blue-34') },
                { token: 'attribute.value.scss', foreground: ink('--am-blue-34') },
                { token: 'attribute.value.less', foreground: ink('--am-blue-34') },
                { token: 'attribute.value.number.css', foreground: ink('--am-green-29') },
                { token: 'attribute.value.unit.css', foreground: ink('--am-green-29') },
                { token: 'attribute.value.hex.css', foreground: ink('--am-blue-34') },
                { token: 'string.css', foreground: ink('--am-red-36') },
                { token: 'string.scss', foreground: ink('--am-red-36') },
                { token: 'string.less', foreground: ink('--am-red-36') },
                { token: 'keyword.css', foreground: ink('--am-violet-43') },
                { token: 'keyword.scss', foreground: ink('--am-violet-43') },
                { token: 'keyword.less', foreground: ink('--am-violet-43') },
                { token: 'number.css', foreground: ink('--am-green-29') },
                { token: 'number.scss', foreground: ink('--am-green-29') },
                { token: 'delimiter.css', foreground: ink('--am-slate-00') },
                { token: 'delimiter.scss', foreground: ink('--am-slate-00') },
                { token: 'delimiter.less', foreground: ink('--am-slate-00') },
                { token: 'pseudo.css', foreground: ink('--am-red-25') },
                { token: 'unit.css', foreground: ink('--am-green-29') },
                { token: 'variable.css', foreground: ink('--am-red-47') },
                { token: 'variable.scss', foreground: ink('--am-blue-25') },
                { token: 'variable.less', foreground: ink('--am-blue-25') },
                { token: 'selector.css', foreground: ink('--am-red-25') },
                { token: 'operator.css', foreground: ink('--am-slate-00') },
                // The tokens the other grammars of the editors name (see the dark theme).
                { token: 'metatag', foreground: ink('--am-red-25') },
                { token: 'attribute', foreground: ink('--am-cyan-37') },
                { token: 'namespace', foreground: ink('--am-cyan-37') },
                { token: 'type.identifier', foreground: ink('--am-cyan-37') },
                { token: 'keyword.type', foreground: ink('--am-blue-50') },
                { token: 'predefined', foreground: ink('--am-amber-31') },
                { token: 'string.escape', foreground: ink('--am-red-48') },
                { token: 'variable.predefined', foreground: ink('--am-blue-50') },
                { token: 'decorator', foreground: ink('--am-amber-31') },
            ],
            colors: {
                // Brand light surface: crisp cool-white (matches app light theme
                // #f5f8fc / #eef2f7 family) with a dark navy-ink foreground instead
                // of pure black — softer and brand-consistent.
                'editor.background': tok('--am-slate-99'),
                'editor.foreground': tok('--am-slate-12c'),
                'editor.lineHighlightBackground': tok('--am-slate-94'),
                // Selection / highlights tinted toward brand blue — a clean,
                // clearly-visible soft blue (the previous #0C53A433 was too faint).
                'editor.selectionBackground': tok('--am-blue-76', 'AA'),
                'editor.inactiveSelectionBackground': tok('--am-blue-76', '66'),
                'editor.selectionHighlightBackground': tok('--am-blue-76', '55'),
                'editor.wordHighlightBackground': tok('--am-blue-35', '22'),
                'editor.wordHighlightStrongBackground': tok('--am-green-27', '2E'),
                'editorLineNumber.foreground': tok('--am-blue-62'),
                'editorLineNumber.activeForeground': tok('--am-blue-35'),
                'editorCursor.foreground': tok('--am-blue-35'),
                'editorWhitespace.foreground': tok('--am-slate-70'),
                'editorIndentGuide.background': tok('--am-slate-82'),
                'editorIndentGuide.activeBackground': tok('--am-slate-57'),
                'editorBracketMatch.background': tok('--am-green-19', '1A'),
                'editorBracketMatch.border': tok('--am-slate-72'),
                'editor.findMatchBackground': tok('--am-slate-63'),
                'editor.findMatchHighlightBackground': tok('--am-orange-46', '55'),
                'editorOverviewRuler.findMatchForeground': tok('--am-amber-43', '7E'),
                // Autocomplete (IntelliSense) + hover widgets — brand light surface
                // and brand-blue selection, matching the editor + context menu.
                'editorSuggestWidget.background': tok('--am-slate-100'),
                'editorSuggestWidget.border': tok('--am-slate-87'),
                'editorSuggestWidget.foreground': tok('--am-slate-12c'),
                'editorSuggestWidget.selectedBackground': tok('--am-blue-35', '29'),
                'editorSuggestWidget.selectedForeground': tok('--am-slate-12c'),
                'editorSuggestWidget.selectedIconForeground': tok('--am-blue-35'),
                'editorSuggestWidget.highlightForeground': tok('--am-blue-35'),
                'editorSuggestWidget.focusHighlightForeground': tok('--am-blue-35'),   // matched letters on the soft tinted row : brand blue
                'editorHoverWidget.background': tok('--am-slate-100'),
                'editorHoverWidget.border': tok('--am-slate-87'),
                'editorHoverWidget.foreground': tok('--am-slate-12c'),
                'peekView.border': tok('--am-blue-42'),
                'peekViewEditor.background': tok('--am-slate-97c'),
                'peekViewResult.background': tok('--am-slate-95b'),
                // Scrollbar slider — soft brand-blue tinted (matches the app's
                // brand scrollbar standard). The gradient thumb is applied via CSS
                // in index.html; these flat values are the fallback color.
                'scrollbarSlider.background': tok('--am-slate-76', 'AA'),
                'scrollbarSlider.hoverBackground': tok('--am-blue-60b', 'CC'),
                'scrollbarSlider.activeBackground': tok('--am-green-51', 'CC'),
                // Context menu (right-click) — crisp white surface, brand-blue
                // selected item, matching the app light theme.
                'menu.background': tok('--am-slate-100'),
                'menu.foreground': tok('--am-slate-12c'),
                'menu.border': tok('--am-slate-87'),
                'menu.selectionBackground': tok('--am-blue-35'),
                'menu.selectionForeground': tok('--am-slate-100'),
                'menu.selectionBorder': tok('--am-blue-35'),
                'menu.separatorBackground': tok('--am-slate-87'),
                // Command palette / quick-open (F1, Ctrl/Cmd+P) — light surface,
                // brand-blue search box + selected row, matching the context menu.
                'quickInput.background': tok('--am-slate-100'),
                'quickInput.foreground': tok('--am-slate-12c'),
                'quickInputList.focusBackground': tok('--am-blue-35'),
                'quickInputList.focusForeground': tok('--am-slate-100'),
                'quickInputList.focusIconForeground': tok('--am-slate-100'),
                'pickerGroup.foreground': tok('--am-blue-35'),
                'pickerGroup.border': tok('--am-slate-87'),
                'input.background': tok('--am-slate-99'),
                'input.foreground': tok('--am-slate-12c'),
                'input.border': tok('--am-slate-87'),
                'input.placeholderForeground': tok('--am-blue-62'),
                'inputOption.activeBorder': tok('--am-blue-35'),
                'inputOption.activeBackground': tok('--am-blue-35', '33'),
                'focusBorder': tok('--am-blue-35'),
                'widget.shadow': tok('--am-blue-15', '20'),
                'keybindingLabel.background': tok('--am-slate-94'),
                'keybindingLabel.foreground': tok('--am-slate-12c'),
                'keybindingLabel.border': tok('--am-slate-87'),
                'keybindingLabel.bottomBorder': tok('--am-slate-87'),
            },
        });
    }

    // The style sheet of the palette comes after the scripts of the page, which do not wait for it. This script starts
    // once the whole of Monaco has loaded, so its steps are nearly always there : the themes are made at once. Else they
    // are made when the steps are there, and the editors take theirs again (a timer : a hidden frame draws no frames).
    if (tok('--am-slate-00')) {
        defineThemes();
    } else {
        (function waitForPalette() {
            if (!tok('--am-slate-00')) return setTimeout(waitForPalette, 20);
            defineThemes();
            monaco.editor.setTheme(resolveTheme());
        }());
    }

    // Resolve the Monaco theme from the app's persisted theme (shared localStorage, same origin).
    function resolveTheme() {
        try {
            return localStorage.getItem('THEME') === 'LIGHT' ? 'vscode-light-plus' : 'vscode-dark-plus';
        } catch (e) {
            return 'vscode-dark-plus';
        }
    }

    // Toggle the iframe document's `light` class so the page-level loading
    // background (html.light in index.html) matches the active theme. Without
    // this the light loading background never activates and the editor shows a
    // dark loading surface in light mode.
    function applyPageThemeClass(isLight) {
        try {
            document.documentElement.classList.toggle('light', !!isLight);
        } catch (e) {
        }
    }

    function isLightTheme() {
        try {
            return localStorage.getItem('THEME') === 'LIGHT';
        } catch (e) {
            return false;
        }
    }

    // Apply the correct page background class as early as possible (before the
    // editor is created) so the loading background is brand-correct immediately.
    applyPageThemeClass(isLightTheme());

    function getDefaultOptions() {
        return {
            automaticLayout: true,
            minimap: { enabled: false },
            theme: resolveTheme(),
            fontSize: getLocalFontSize(),
            // Keep identical to getDefaultOptions() of MonacoEditorC, which sends its own list right after
            // EDITOR_READY : a different text, even for the same fonts, makes Monaco measure everything again.
            // The font the person chose on the Appearance page, else JetBrains Mono.
            fontFamily: editorFont ? editorFont.family : DEFAULT_FONT_FAMILY,
            fontWeight: editorFont ? String(editorFont.weight) : 'normal',
            wordWrap: 'off',
            wrappingIndent: 'indent',
            renderLineHighlight: 'all',
            cursorBlinking: 'blink',
            cursorSmoothCaretAnimation: 'off',
            smoothScrolling: false,
            bracketPairColorization: { enabled: true },
            guides: {
                bracketPairs: true,
                indentation: true,
            },
            'semanticHighlighting.enabled': true,
            stickyScroll: { enabled: false },
            // Monaco 0.52 draws the context menu (and hovers) inside a shadow root by default : the page's CSS (the
            // brand gradient of the hovered menu row in index.html) never reaches it, and only the flat theme colour
            // (menu.selectionBackground) shows. Outside the shadow root the menu takes the page's styles.
            useShadowDOM: false,
            // Wider scrollbars for easier grabbing.
            scrollbar: {
                verticalScrollbarSize: 14,
                horizontalScrollbarSize: 14,
                verticalSliderSize: 14,
                horizontalSliderSize: 14,
                useShadows: false,
            },
        };
    }

    function resetEditors() {
        if (editorInstance) {
            editorInstance.dispose();
            editorInstance = null;
        }
        if (diffEditorInstance) {
            diffEditorInstance.dispose();
            diffEditorInstance = null;
        }
        decorationMap = {};
        document.getElementById('editor').innerHTML = '';
    }

    function registerBuiltInKeybindings(editor) {
        editor.addCommand(
            monaco.KeyMod.Shift | monaco.KeyCode.Delete,
            function() {
                editor.trigger('keyboard', 'editor.action.deleteLines');
            },
        );

        editor.addCommand(
            monaco.KeyMod.Shift | monaco.KeyCode.Backspace,
            function() {
                editor.trigger('keyboard', 'editor.action.deleteLines');
            },
        );
    }

    function createEditor(options) {
        resetEditors();
        const opts = withEditorFont(Object.assign({}, getDefaultOptions(), options || {}));
        editorInstance = monaco.editor.create(document.getElementById('editor'), opts);
        registerBuiltInKeybindings(editorInstance);

        editorInstance.onDidChangeModelContent(function() {
            // See `suppressContentBroadcast`: an append notifies separately, without the document.
            if (suppressContentBroadcast) return;
            sendToParent({
                type: CMD.CONTENT_CHANGED,
                payload: { value: editorInstance.getValue() },
            });
        });

        editorInstance.onDidBlurEditorText(function() {
            sendToParent({
                type: CMD.BLUR,
                payload: { value: editorInstance.getValue() },
            });
        });

        editorInstance.onDidChangeConfiguration(function(e) {
            const EditorOption = monaco.editor.EditorOption;
            if (e.hasChanged(EditorOption.fontSize) && !sizeOfThePanel) {
                const fontSize = editorInstance.getOptions().get(EditorOption.fontSize);
                localStorage.setItem('MONACO_FONT_SIZE', fontSize);
                sendToParent({
                    type: CMD.FONT_SIZE_CHANGED,
                    payload: { fontSize },
                });
            }
        });

        editorInstance.onDidChangeCursorPosition(function(e) {
            sendToParent({
                type: CMD.CURSOR_POSITION_CHANGED,
                payload: { position: e.position },
            });
        });

        editorInstance.onDidChangeCursorSelection(function(e) {
            sendToParent({
                type: CMD.CURSOR_SELECTION_CHANGED,
                payload: { selection: e.selection },
            });
        });

        // Drain any operations that arrived before the editor was ready.
        flushPendingEditorCallbacks();
    }

    let loadTypesGeneration = 0;

    function rememberTypesRequest(opts) {
        try {
            const forSettings = isForSettings(opts);
            const request = {
                hostAndPort: opts.hostAndPort,
                adminId: opts.adminId,
                typesRequestBody: (!forSettings && opts.typesRequestBody) || {},
                typesUrl: opts.typesUrl,
            };
            if (forSettings) request.typesFor = SETTINGS;
            const last = JSON.stringify(request);
            const key = lastTypesKey(forSettings);
            if (localStorage.getItem(key) !== last) localStorage.setItem(key, last);
        } catch (e) {
        }
    }

    /**
     * `refresh` : { since, sources } : the account saved what some of the type files are made of (`sources` : the names
     * the keys of the sources start with, `utility`), at `since` : those files are asked again, the others are taken as
     * they are known, and no spinner shows (the editor keeps what it has meanwhile).
     */
    async function loadTypes(opts, forceRefresh, refresh) {
        // An editor asked for the other kind of types (code after settings : its IDE opens, settings after code : it
        // closes) : what it has of the kind it leaves goes with the first files of the new one, not when the last
        // answer is here. Settings never show what the packages have meanwhile.
        const otherKind = !!lastLoadTypesOpts && isForSettings(lastLoadTypesOpts) !== isForSettings(opts);
        lastLoadTypesOpts = opts;
        const myGen = ++loadTypesGeneration;
        rememberTypesRequest(opts);
        const sources = getTypeSources(opts);
        const shared = getSharedTypes();

        if (forceRefresh) {
            // The "Types" button : nothing known is trusted. The files TypeScript has stay until the new ones are here.
            sources.forEach(function(source) {
                delete shared.files[source.key];
                delete shared.asked[source.key];
            });
            await clearStoredFiles();
        }

        // What the page has goes to TypeScript in this very turn, what only the browser has a moment later.
        let known = sources.map(function(source) {
            return shared.files[source.key] || null;
        });
        if (known.some(Boolean) || otherKind) applyTypeFiles(known, otherKind);
        if (!forceRefresh && !known.every(Boolean)) {
            known = await Promise.all(sources.map(getKnownFiles));
            if (myGen !== loadTypesGeneration) return;
            if (known.some(Boolean)) applyTypeFiles(known, false);
        }

        // The spinner on the editor is for types the editor has to wait for, not for a check behind its back.
        if (!known.every(Boolean)) sendToParent({ type: CMD.TYPES_LOADING });

        const refreshed = function(source) {
            return !!refresh && (refresh.sources || []).some(function(name) { return source.key.indexOf(name + '|') === 0; });
        };
        const fresh = await Promise.all(sources.map(function(source, i) {
            const ask = refresh
                ? !known[i] || refreshed(source)
                : !known[i]
                || source.refresh === 'always'
                || (source.refresh === 'page' && !shared.asked[source.key]);
            if (!ask) return null;
            return getFilesFromServer(source, opts, refreshed(source) ? refresh.since : 0).then(function(files) {
                // Every answer goes to TypeScript as it comes : the small ones do not wait for the megabytes.
                if (files && myGen === loadTypesGeneration) applyTypeFiles([files], false);
                return files;
            });
        }));

        if (myGen !== loadTypesGeneration) {
            // A newer loadTypes call is in progress — it will send TYPES_LOADED when done.
            return;
        }
        // An answer which failed keeps the files which were known.
        applyTypeFiles(sources.map(function(source, i) {
            return fresh[i] || known[i];
        }), true);
        showTypeScriptMarksAfterTypes();
        sendToParent({ type: CMD.TYPES_LOADED });
    }

    // An editor which opens starts with the types of the last request : the pages ask for the same ones nearly
    // every time, a moment after the editor is ready. TypeScript then starts once, and with its types. Without
    // them it starts at once all the same, marks every API Maker type as an error, and reads everything again
    // when they come.
    function preloadLastTypes() {
        const forSettings = isEditorOfSettings();
        let last = null;
        try {
            last = JSON.parse(localStorage.getItem(lastTypesKey(forSettings)) || 'null');
        } catch (e) {
        }
        // The files of one kind of editor never start another kind.
        if (!last || !last.hostAndPort || !last.adminId || isForSettings(last) !== forSettings) return;
        typesPreloading = true;
        Promise.all(getTypeSources(last).map(getKnownFiles)).then(function(known) {
            typesPreloading = false;
            if (loadTypesGeneration > 0) return; // the page has asked meanwhile : its request gives TypeScript the files
            if (known.some(Boolean)) applyTypeFiles(known, false);
            else if (monaco.editor.getModels().some(function(model) {
                return model.getLanguageId() === 'typescript';
            })) holdTypeScriptMarksUntilTypes(); // nothing was kept after all, and the code is already TypeScript
        });
    }

    // The editor never waits for the font. index.html asks for it the moment the page starts, so it is normally
    // here before Monaco is; when it is not (first visit, slow network) the code shows in the fallback font and
    // the editor is measured again once the font arrives. Monaco measures the characters once and never
    // notices a web font by itself : without this the cursor and the selections keep the fallback font's
    // positions and drift away from the text.
    // (This used to be "document.fonts.ready.then(...)", which did not wait for the font either : nothing had
    // used the font yet, so it was not loading and the promise was already resolved.)

    // The @font-face of index.html. Its own status is read, not document.fonts.check() : check() answers true
    // while the file is still on its way on a computer which has a JetBrains Mono of its own installed.
    function getEditorFontFace() {
        let found = null;
        try {
            document.fonts.forEach(function(face) {
                if (!found && face.family.replace(/["']/g, '') === 'JetBrains Mono') found = face;
            });
        } catch (e) {
        }
        return found;
    }

    function startEditor() {
        const editorFontFace = getEditorFontFace();
        const fontLoadedBeforeEditor = !editorFontFace || editorFontFace.status === 'loaded';
        createEditor();
        sendToParent({ type: CMD.EDITOR_READY });
        // A font of Google Fonts the person chose : measured again once its letters are there.
        if (editorFont) remeasureWhenLoaded(editorFont);
        if (!fontLoadedBeforeEditor) {
            const remeasure = function() {
                monaco.editor.remeasureFonts();
            };
            // On a failed download too : the fallback font is then the final one, and measuring it again costs nothing.
            editorFontFace.load().then(remeasure, remeasure);
        }
    }

    // An editor made while its page is hidden (display: none : the code of the test cases page until a file is chosen,
    // a dialog not open yet) can not measure its font : every width reads 0. Monaco then takes 5 px a character, keeps
    // the reading as "not trusted" and measures again only 5 seconds later. Until then the line numbers are too narrow,
    // and the guides of the brackets, the cursor, the selections and the marks of errors sit off the text.
    // So the moment the editor gets a size, its font is measured again, and it is laid out and drawn at once : the
    // first frame on screen is already right (Monaco's own observer would draw it one frame later).
    // Made before the editor on purpose : resize observers run in the order they were made, so this one runs before
    // Monaco's own. The new size must reach Monaco after the new measures, or the ruler beside the scrollbar (the
    // marks of errors) stays blank : Monaco clears it for the new size, then the cursor event of the new measures
    // makes it skip drawing it again.
    (function() {
        if (typeof ResizeObserver !== 'function') return;
        const holder = document.getElementById('editor');
        if (!holder) return;
        let shown = false;
        new ResizeObserver(function(entries) {
            const box = entries[entries.length - 1].contentRect;
            const wasShown = shown;
            shown = box.width > 0 && box.height > 0;
            if (!shown) return;
            const measuredHidden = monaco.editor.getEditors().some(function(editor) {
                return !editor.getOption(monaco.editor.EditorOption.fontInfo).isTrusted;
            });
            if (measuredHidden) monaco.editor.remeasureFonts();
            if (wasShown) return;
            if (editorInstance) editorInstance.layout();
            if (diffEditorInstance) diffEditorInstance.layout();
        }).observe(holder);
    }());

    // A code editor takes the known types while it starts. From the page they are there before its first message
    // arrives; from the browser (first editor after a page load) a few hundredths of a second later, which is
    // still long before TypeScript has started. The editor itself never waits for them.
    if (isEditorWithTypes()) preloadLastTypes();
    startEditor();

    window.addEventListener('keydown', function(event) {
        if (!editorInstance) return;

        // Shift+Delete → delete current line and notify parent.
        // Using the capture listener (3rd arg true) so we intercept before Monaco's
        // built-in deleteLines binding, which otherwise swallows the event.
        if (event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey && event.key === 'Delete') {
            event.preventDefault();
            event.stopPropagation();
            editorInstance.trigger('keyboard', 'editor.action.deleteLines', undefined);
            triggerRegisteredAction('idMonacoDeleteLine');
            return;
        }

        if (!isToggleZoomShortcut(event)) return;
        event.preventDefault();
        event.stopPropagation();
        triggerRegisteredAction('idMonacoToggleZoom');
    }, true);

    /**
     * Append text to the end of the model, trim the document back to `maxLines`, and follow the tail.
     *
     * Written for one job: a log viewer that is streaming. Three things matter and each is a deliberate
     * choice rather than a default.
     *
     *  - **`applyEdits`, not `setValue`.** Monaco patches the appended range and re-tokenises only the
     *    new lines. `setValue` throws the model away and rebuilds it, which on a multi-megabyte log is
     *    a visible freeze every poll and also drops the user's selection and find state.
     *  - **The ring buffer.** A viewer left following overnight would otherwise grow without bound until
     *    the tab dies. Trimming from the top keeps memory flat, and it is a second `applyEdits` so the
     *    append does not have to know the final size.
     *  - **Sticky tail, conditional.** Scrolling to the bottom is right only when the reader was already
     *    there. Someone who scrolled up to read a stack trace is doing so *because* lines keep arriving;
     *    yanking them back to the bottom every few seconds makes the viewer unusable — so whether they
     *    were at the bottom is measured **before** the edit, when it still means something.
     */
    function appendToModel(editor, payload) {
        const model = editor.getModel();
        if (!model) return;

        const text = String(payload.text);
        const maxLines = Number(payload.maxLines) || 0;
        const stickyTail = payload.stickyTail !== false;

        const lineCountBefore = model.getLineCount();
        const visible = editor.getVisibleRanges();
        const lastVisibleLine = visible && visible.length ? visible[visible.length - 1].endLineNumber : 0;
        // "Within two lines of the end" rather than exactly at it: a partially scrolled last line, or a
        // reader who nudged the wheel once, still counts as following.
        const wasAtBottom = lineCountBefore <= 1 || lastVisibleLine >= lineCountBefore - 2;

        const documentWasEmpty = lineCountBefore === 1 && model.getLineMaxColumn(1) === 1;
        const endColumn = model.getLineMaxColumn(lineCountBefore);

        suppressContentBroadcast = true;
        try {
            model.applyEdits([{
                range: new monaco.Range(lineCountBefore, endColumn, lineCountBefore, endColumn),
                // The payload carries no leading newline of its own, so the separator is added here —
                // except into an empty document, where it would show up as a blank first line.
                text: documentWasEmpty ? text : '\n' + text,
            }]);

            if (maxLines > 0) {
                const lineCountAfter = model.getLineCount();
                if (lineCountAfter > maxLines) {
                    const dropTo = lineCountAfter - maxLines + 1;
                    model.applyEdits([{
                        range: new monaco.Range(1, 1, dropTo, 1),
                        text: '',
                    }]);
                }
            }
        } finally {
            // `finally` and not a plain assignment: a throw from `applyEdits` that left this set would
            // silently stop every later edit in this editor from reaching the parent.
            suppressContentBroadcast = false;
        }

        if (stickyTail && wasAtBottom) editor.revealLine(model.getLineCount());

        sendToParent({
            type: CMD.CONTENT_CHANGED,
            payload: {},
        });
    }

    window.addEventListener('message', function(event) {
        const msg = event.data;
        if (!msg || !msg.type) return;

        switch (msg.type) {
        // The panel drew another appearance (Appearance page) into this page : its colours, flat colours, its size of
        // text. The themes take the colours of the palette again ; code takes the size, unless the person zoomed it.
        case 'AM_APPEARANCE': {
            // The font of the code : kept for the editors made later, given to the ones there.
            if (Object.prototype.hasOwnProperty.call(msg, 'editorFont')) {
                const next = msg.editorFont && msg.editorFont.family ? msg.editorFont : null;
                if (JSON.stringify(next) !== JSON.stringify(editorFont)) {
                    editorFont = next;
                    loadEditorFont(editorFont);
                    if (typeof monaco !== 'undefined' && monaco.editor) {
                        [editorInstance, diffEditorInstance].forEach(function(one) {
                            if (one) one.updateOptions(withEditorFont({ fontFamily: '' }));
                        });
                        remeasureWhenLoaded(editorFont);
                    }
                }
            }
            if (typeof monaco === 'undefined' || !monaco.editor) break;
            defineThemes();
            monaco.editor.setTheme(resolveTheme());
            const size = Number(msg.textSize);
            if (size >= 10 && size <= 20 && !localStorage.getItem('MONACO_FONT_SIZE')) {
                [editorInstance, diffEditorInstance].forEach(function(one) {
                    if (!one) return;
                    sizeOfThePanel = true;
                    try {
                        one.updateOptions({ fontSize: size });
                    } finally {
                        sizeOfThePanel = false;
                    }
                });
            }
            break;
        }
        case CMD.SET_VALUE:
            whenEditorReady(function(editor) {
                editor.setValue(msg.payload.value || '');
            });
            break;
        case CMD.GET_VALUE: {
            const requestId = msg.requestId;
            whenEditorReady(function(editor) {
                sendToParent({
                    type: CMD.VALUE_RESPONSE,
                    payload: { value: editor.getValue() },
                    requestId,
                });
            });
            break;
        }
        case CMD.SET_OPTIONS:
            if (msg.payload) {
                whenEditorReady(function(editor) {
                    const _modelUri = msg.payload._modelUri;
                    const cleanOpts = Object.assign({}, msg.payload);
                    delete cleanOpts._modelUri;
                    editor.updateOptions(withEditorFont(cleanOpts));
                    if (_modelUri) {
                        const current = editor.getModel();
                        const currentLang = current && current.getLanguageId();
                        const lang = cleanOpts.language
                                || (currentLang !== 'plaintext' && currentLang)
                                || 'typescript';
                        if (lang === 'typescript') holdTypeScriptMarksUntilTypes();
                        const curVal = current ? current.getValue() : '';
                        // A model of that address is there already when an editor opens a file again (the files of
                        // an SSR website, `file:///pages/index.tsx`) : it is taken again as it is, a second one can not
                        // be made. The page which opens it sets its value.
                        const uri = monaco.Uri.parse(_modelUri);
                        const known = monaco.editor.getModel(uri);
                        let next = known;
                        if (known) {
                            if (known !== current) monaco.editor.setModelLanguage(known, lang);
                        } else {
                            next = monaco.editor.createModel(curVal, lang, uri);
                        }
                        if (next !== current) editor.setModel(next);
                    }
                });
            }
            break;
        case CMD.SET_THEME: {
            // payload.theme = 'LIGHT' | 'DARK' (optional; falls back to persisted localStorage value)
            const wantLight = msg.payload && msg.payload.theme
                ? msg.payload.theme === 'LIGHT'
                : isLightTheme();
            monaco.editor.setTheme(wantLight ? 'vscode-light-plus' : 'vscode-dark-plus');
            applyPageThemeClass(wantLight);
            break;
        }
        case CMD.SET_LANGUAGE:
            whenEditorReady(function(editor) {
                const model = editor.getModel();
                if (msg.payload.language === 'typescript') holdTypeScriptMarksUntilTypes();
                if (model) monaco.editor.setModelLanguage(model, msg.payload.language);
            });
            break;
        case CMD.FORMAT_DOCUMENT:
            whenEditorReady(function(editor) {
                editor.trigger(undefined, 'editor.action.formatDocument', undefined);
            });
            break;
        case CMD.INSERT_AT_CURSOR:
            if (msg.payload && msg.payload.text != null) {
                whenEditorReady(function(editor) {
                    const sel = editor.getSelection();
                    editor.executeEdits('iframe-insert', [{
                        identifier: {
                            major: 1,
                            minor: 1,
                        },
                        range: sel,
                        text: msg.payload.text,
                        forceMoveMarkers: true,
                    }]);
                });
            }
            break;
        case CMD.APPEND_VALUE:
            if (msg.payload && msg.payload.text != null) {
                whenEditorReady(function(editor) {
                    appendToModel(editor, msg.payload);
                });
            }
            break;
        case CMD.LOAD_TYPES:
            if (msg.payload) loadTypes(msg.payload);
            break;
        case CMD.RELOAD_TYPES:
            // The "Types" button of the editor (MonacoEditorC) : nothing known is trusted, everything is asked again.
            if (lastLoadTypesOpts) loadTypes(lastLoadTypesOpts, true);
            break;
        case CMD.REFRESH_TYPES:
            // A utility class was saved (here, in another tab, by the local client) : its declarations are asked again,
            // once for every editor of the panel ; an editor which was never given types has none to refresh.
            if (lastLoadTypesOpts && msg.payload) {
                loadTypes(lastLoadTypesOpts, false, {
                    since: Number(msg.payload.since) || Date.now(),
                    sources: Array.isArray(msg.payload.sources) ? msg.payload.sources : ['utility'],
                });
            }
            break;
        case CMD.SET_EXTRA_LIBS:
            if (msg.payload && Array.isArray(msg.payload.libs)) {
                monaco.languages.typescript.typescriptDefaults.setExtraLibs(msg.payload.libs);
                appliedTypeFiles.clear(); // setExtraLibs replaced everything : the next types start from nothing
            }
            break;
        case CMD.SET_TS_COMPILER_OPTIONS:
            if (msg.payload && !sameOptions(msg.payload, monaco.languages.typescript.typescriptDefaults.getCompilerOptions())) {
                monaco.languages.typescript.typescriptDefaults.setCompilerOptions(msg.payload);
            }
            break;
        case CMD.SET_TS_DIAGNOSTICS_OPTIONS:
            if (msg.payload && !sameOptions(msg.payload, monaco.languages.typescript.typescriptDefaults.getDiagnosticsOptions())) {
                monaco.languages.typescript.typescriptDefaults.setDiagnosticsOptions(msg.payload);
            }
            break;
        case CMD.SET_POSITION:
            if (msg.payload && msg.payload.position) {
                whenEditorReady(function(editor) {
                    editor.setPosition(msg.payload.position);
                });
            }
            break;
        case CMD.SET_SELECTION:
            if (msg.payload && msg.payload.selection) {
                whenEditorReady(function(editor) {
                    editor.setSelection(msg.payload.selection);
                });
            }
            break;
        case CMD.SET_SCROLL_TOP:
            if (msg.payload && msg.payload.top != null) {
                whenEditorReady(function(editor) {
                    editor.setScrollTop(msg.payload.top);
                });
            }
            break;
        case CMD.SET_SCROLL_LEFT:
            if (msg.payload && msg.payload.left != null) {
                whenEditorReady(function(editor) {
                    editor.setScrollLeft(msg.payload.left);
                });
            }
            break;
        case CMD.TRIGGER:
            if (msg.payload) {
                whenEditorReady(function(editor) {
                    editor.trigger(msg.payload.source, msg.payload.handlerId, msg.payload.payload);
                });
            }
            break;
        case CMD.ADD_ACTION:
            if (msg.payload) {
                const actionDef = msg.payload;
                registeredActionIds[actionDef.id] = true;
                whenEditorReady(function(editor) {
                    editor.addAction({
                        id: actionDef.id,
                        label: actionDef.label,
                        keybindings: actionDef.keybindings,
                        precondition: actionDef.precondition || null,
                        keybindingContext: actionDef.keybindingContext || null,
                        contextMenuGroupId: actionDef.contextMenuGroupId,
                        contextMenuOrder: actionDef.contextMenuOrder,
                        run: function() {
                            sendToParent({
                                type: CMD.ACTION_TRIGGERED,
                                payload: { actionId: actionDef.id },
                            });
                        },
                    });
                });
            }
            break;
        case CMD.DELTA_DECORATIONS:
            if (msg.payload) {
                whenEditorReady(function(editor) {
                    const oldParentIds = msg.payload.oldDecorationIds || [];
                    const newDecorations = msg.payload.newDecorations || [];
                    const newParentIds = msg.payload.newParentIds || [];

                    const oldMonacoIds = [];
                    oldParentIds.forEach(function(pid) {
                        if (decorationMap[pid]) {
                            decorationMap[pid].forEach(function(mid) {
                                oldMonacoIds.push(mid);
                            });
                            delete decorationMap[pid];
                        }
                    });

                    const newHandles = editor.deltaDecorations(oldMonacoIds, newDecorations);

                    newParentIds.forEach(function(pid, i) {
                        decorationMap[pid] = newHandles[i] ? [newHandles[i]] : [];
                    });
                });
            }
            break;
        case CMD.REMOVE_DECORATIONS:
            if (msg.payload && Array.isArray(msg.payload.decorationIds)) {
                whenEditorReady(function(editor) {
                    const toRemove = [];
                    msg.payload.decorationIds.forEach(function(pid) {
                        if (decorationMap[pid]) {
                            decorationMap[pid].forEach(function(mid) {
                                toRemove.push(mid);
                            });
                            delete decorationMap[pid];
                        }
                    });
                    if (toRemove.length) editor.deltaDecorations(toRemove, []);
                });
            }
            break;
        case CMD.INIT_DIFF: {
            const p = msg.payload || {};
            resetEditors();
            const rand1 = Math.round(Math.random() * 1e9);
            const rand2 = Math.round(Math.random() * 1e9);
            const lang = p.language || 'typescript';
            const origModel = monaco.editor.createModel(
                p.text || '', lang,
                monaco.Uri.parse('file:///' + rand1 + '_Main.ts'),
            );
            const modModel = monaco.editor.createModel(
                p.editedText || '', lang,
                monaco.Uri.parse('file:///' + rand2 + '_Main.ts'),
            );
            diffEditorInstance = monaco.editor.createDiffEditor(
                document.getElementById('editor'),
                {
                    originalEditable: !!p.isEditable,
                    readOnly: !!p.isReadOnly,
                    // false puts both sides into one single editor with the changes inlined ("unified" diff).
                    // Defaults to the two editor layout, so the callers which do not ask for it are unaffected.
                    renderSideBySide: p.renderSideBySide !== false,
                    automaticLayout: true,
                    theme: resolveTheme(),
                    // The diff editor does not inherit "getDefaultOptions", so this is repeated here on purpose.
                    stickyScroll: { enabled: false },
                    // The font the person chose on the Appearance page ; as it comes, Monaco's own.
                    fontFamily: editorFont ? editorFont.family : undefined,
                    fontWeight: editorFont ? String(editorFont.weight) : undefined,
                    useShadowDOM: false,
                    // Wider scrollbars for easier grabbing.
                    scrollbar: {
                        verticalScrollbarSize: 14,
                        horizontalScrollbarSize: 14,
                        verticalSliderSize: 14,
                        horizontalSliderSize: 14,
                        useShadows: false,
                    },
                },
            );
            diffEditorInstance.setModel({
                original: origModel,
                modified: modModel,
            });
            // The right side is what the page reads as the value of the editor : a schema reviewed in a diff is
            // saved with what the person changed there. Its changes are told as the ones of an editor.
            modModel.onDidChangeContent(function() {
                sendToParent({
                    type: CMD.CONTENT_CHANGED,
                    payload: { value: modModel.getValue() },
                });
            });
            break;
        }
        case CMD.RESET:
            createEditor(msg.payload || {});
            sendToParent({ type: CMD.EDITOR_READY });
            break;
        case CMD.FOCUS:
            whenEditorReady(function(editor) {
                editor.focus();
            });
            break;
        case CMD.REVEAL_POSITION:
            if (msg.payload && msg.payload.position) {
                whenEditorReady(function(editor) {
                    editor.revealPositionInCenter(msg.payload.position);
                });
            }
            break;
        case CMD.SET_RECORDED_CHANGES:
            // What became of each recorded change of the script on this server ({ states : { [id] : … } }, or null).
            whenEditorReady(function(editor) {
                if (window.AmRecordedChanges) window.AmRecordedChanges.setStates(editor, msg.payload && msg.payload.states);
            });
            break;
        }
    });
}());
