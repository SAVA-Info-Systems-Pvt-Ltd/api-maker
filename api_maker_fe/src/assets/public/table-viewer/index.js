/* ============================================================
   Table Viewer — index.js
   Communicates with parent Angular app via postMessage.
   Uses AG Grid Community for the grid, SheetJS for Excel,
   jsPDF + autotable for PDF.
   ============================================================ */

(function() {
    'use strict';

    // ── Message types (mirror these in the Angular component) ─────────────────
    const CMD = {
        // parent → iframe
        INIT: 'TV_INIT', // { data, updateUrl, updateMethod, keyField }
        CLEAR: 'TV_CLEAR', // clears the grid

        // iframe → parent
        READY: 'TV_READY', // { }
        DATA_LOADED: 'TV_DATA_LOADED', // { count }
        ROW_UPDATED: 'TV_ROW_UPDATED', // { count, errors }
        ERROR: 'TV_ERROR', // { message }
    };

    // ── State ─────────────────────────────────────────────────────────────────
    let gridApi = null;
    let config = null; // last received INIT payload
    let originalData = []; // deep-copy of rows at last successful load/save
    /** @type {Map<string, { changes: Object, node: any, rowData: Object }>} */
    const pendingChanges = new Map();
    /** @type {Map<string, Set<string>>} rowKey → set of field names that have server errors */
    const errorCells = new Map();
    /** @type {Map<string, { message: string, action: string }>} "rowKey::field" → error detail */
    const errorMessages = new Map();
    let gridReady = false;

    // ── PostMessage: receive ───────────────────────────────────────────────────
    window.addEventListener('message', function(event) {
        const msg = event.data;
        if (!msg || !msg.type) return;

        switch (msg.type) {
        case CMD.INIT:
            config = msg.payload || {};
            fetchData();
            break;
        case CMD.CLEAR:
            clearGrid();
            break;
        }
    });

    function postToParent(type, payload) {
        try {
            window.parent.postMessage({
                type,
                payload: payload || {},
            }, '*');
        } catch (_) {}
    }

    // ── Load data from config (data is always pushed from the parent Angular app) ──
    function fetchData() {
        if (!config || config.data === undefined || config.data === null) {
            showEmpty(true);
            setStatus('', 'No data');
            return;
        }
        setStatus('loading', 'Loading…');
        showLoading(true);
        hideEmpty(true);
        // Defer so the grid has time to render before we pump data in
        setTimeout(function() { loadData(config.data); }, 0);
    }

    // ── Clear grid ────────────────────────────────────────────────────────────
    function clearGrid() {
        originalData = [];
        pendingChanges.clear();
        updatePendingUI();
        if (gridApi) {
            gridApi.setGridOption('columnDefs', []);
            gridApi.setGridOption('rowData', []);
        }
        setStatus('', 'Cleared');
        setRowCount(0);
        updateSelectionUI();
        updateAddColumnUI(false);
        showEmpty(true);
    }

    // ── Load data into grid ────────────────────────────────────────────────────
    function loadData(data) {
        showLoading(false);

        const rows = normalizeToArray(data);

        if (!rows.length) {
            showEmpty(true);
            setStatus('', 'No data');
            setRowCount(0);
            if (gridApi) {
                gridApi.setGridOption('columnDefs', []);
                gridApi.setGridOption('rowData', []);
            }
            postToParent(CMD.DATA_LOADED, { count: 0 });
            return;
        }

        showEmpty(false);

        // Preserve original for discard / change-detection
        originalData = deepClone(rows);
        pendingChanges.clear();
        updatePendingUI();

        const colDefs = buildColumnDefs(rows);

        if (gridApi) {
            gridApi.setGridOption('columnDefs', colDefs);
            gridApi.setGridOption('rowData', rows);
            setTimeout(function() {
                if (gridApi) gridApi.autoSizeAllColumns();
            }, 120);
        }

        setStatus('success', 'Loaded');
        setRowCount(rows.length);
        updateSelectionUI();
        updateAddColumnUI(true);
        postToParent(CMD.DATA_LOADED, { count: rows.length });
    }

    // ── JSON popup cell editor ─────────────────────────────────────────────────
    // Used for object/array fields. Opens a floating textarea with pretty-printed
    // JSON; parses back to the native type on commit; rejects malformed JSON.
    function createJsonCellEditor() {
        function JsonEditor() {}
        JsonEditor.prototype.init = function(params) {
            this._params = params;
            this._originalType = typeof params.value; // 'object' for arrays too

            // Outer wrapper: positions the popup relative to the cell
            this._container = document.createElement('div');
            this._container.style.cssText = [
                'position:fixed',
                'z-index:9999',
                'background:var(--am-slate-12d)',
                'border:1px solid var(--am-blue-48)',
                'border-radius:5px',
                'box-shadow:0 8px 24px rgba(var(--am-slate-00-rgb), .5)',
                'display:flex',
                'flex-direction:column',
            ].join(';');

            // Textarea
            this._ta = document.createElement('textarea');
            this._ta.spellcheck = false;
            this._ta.style.cssText = [
                'background:var(--am-slate-12d)',
                'color:var(--am-slate-93)',
                'border:none',
                'outline:none',
                'resize:none',
                'font-family:JetBrains Mono,Menlo,Monaco,Consolas,monospace',
                'font-size:11px',
                'line-height:1.5',
                'padding:8px',
                'height:100%',
                'width:100%',
                'box-sizing:border-box',
                'tab-size:2',
            ].join(';');

            var raw = params.value;
            if (raw === null || raw === undefined) {
                this._ta.value = '';
            } else if (typeof raw === 'object') {
                try { this._ta.value = JSON.stringify(raw, null, 2); } catch (_) { this._ta.value = String(raw); }
            } else {
                this._ta.value = String(raw);
            }

            // Footer: error hint + buttons
            this._footer = document.createElement('div');
            this._footer.style.cssText = [
                'display:flex',
                'align-items:center',
                'gap:6px',
                'padding:4px 6px',
                'border-top:1px solid var(--am-slate-23c)',
                'background:var(--am-slate-15b)',
                'border-radius:0 0 4px 4px',
            ].join(';');

            this._errSpan = document.createElement('span');
            this._errSpan.style.cssText = 'flex:1;font-size:10px;color:var(--am-red-61);font-family:inherit;';

            var self = this;

            var btnOk = document.createElement('button');
            btnOk.textContent = 'Save';
            btnOk.style.cssText = _editorBtnStyle('var(--am-green-43)', 'rgba(var(--am-green-43-rgb), .35)');
            btnOk.addEventListener('mousedown', function(e) { e.preventDefault(); self._commit(); });

            var btnCancel = document.createElement('button');
            btnCancel.textContent = 'Cancel';
            btnCancel.style.cssText = _editorBtnStyle('var(--am-slate-61)', 'var(--am-slate-23c)');
            btnCancel.addEventListener('mousedown', function(e) { e.preventDefault(); params.stopEditing(true); });

            this._footer.appendChild(this._errSpan);
            this._footer.appendChild(btnCancel);
            this._footer.appendChild(btnOk);
            this._container.appendChild(this._ta);
            this._container.appendChild(this._footer);

            // Keyboard: Ctrl/Cmd+Enter → save; Escape → cancel; Tab → indent
            // Plain Enter is stopped from bubbling so AG Grid doesn't close the editor.
            this._ta.addEventListener('keydown', function(e) {
                if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
                    e.preventDefault();
                    e.stopPropagation();
                    self._commit();
                } else if (e.key === 'Enter') {
                    e.stopPropagation();
                } else if (e.key === 'Escape') {
                    e.preventDefault();
                    e.stopPropagation();
                    params.stopEditing(true);
                } else if (e.shiftKey && (e.key === 'Delete' || e.key === 'Backspace')) {
                    e.preventDefault();
                    var v = self._ta.value;
                    var pos = self._ta.selectionStart;
                    var lineStart = v.lastIndexOf('\n', pos - 1) + 1;
                    var lineEnd = v.indexOf('\n', pos);
                    if (lineEnd === -1) lineEnd = v.length;
                    // Include the trailing newline if not the last line, else leading newline
                    var delStart = lineStart;
                    var delEnd = lineEnd < v.length ? lineEnd + 1 : lineEnd;
                    if (delStart === delEnd && lineStart > 0) { delStart = lineStart - 1; delEnd = lineEnd; }
                    self._ta.value = v.slice(0, delStart) + v.slice(delEnd);
                    self._ta.selectionStart = self._ta.selectionEnd = delStart;
                } else if (e.key === 'Tab') {
                    e.preventDefault();
                    var s = self._ta.selectionStart;
                    var v = self._ta.value;
                    self._ta.value = v.slice(0, s) + '  ' + v.slice(self._ta.selectionEnd);
                    self._ta.selectionStart = self._ta.selectionEnd = s + 2;
                }
            });
        };

        JsonEditor.prototype._commit = function() {
            var text = this._ta.value.trim();
            // If field was originally an object/array, parse back
            if (this._originalType === 'object') {
                try {
                    this._parsed = JSON.parse(text === '' ? 'null' : text);
                    this._errSpan.textContent = '';
                    this._ta.style.borderBottom = 'none';
                    this._params.stopEditing(false);
                } catch (err) {
                    this._errSpan.textContent = 'Invalid JSON — ' + err.message;
                    this._ta.style.borderBottom = '2px solid var(--am-red-61)';
                    this._ta.focus();
                }
            } else {
                this._parsed = text;
                this._params.stopEditing(false);
            }
        };

        JsonEditor.prototype.getGui = function() { return this._container; };

        JsonEditor.prototype.afterGuiAttached = function() {
            var vp = { w: window.innerWidth, h: window.innerHeight };
            var popW = Math.round(vp.w * 0.8);
            var popH = Math.round(vp.h * 0.8);
            var left = Math.round((vp.w - popW) / 2);
            var top = Math.round((vp.h - popH) / 2);
            this._container.style.left = left + 'px';
            this._container.style.top = top + 'px';
            this._container.style.width = popW + 'px';
            this._container.style.height = popH + 'px';
            this._ta.focus();
            // Place cursor at end
            var len = this._ta.value.length;
            this._ta.setSelectionRange(len, len);
        };

        JsonEditor.prototype.getValue = function() {
            // Return parsed value if we successfully parsed, otherwise raw text
            if (this._parsed !== undefined) return this._parsed;
            var text = this._ta.value.trim();
            if (this._originalType === 'object') {
                try { return JSON.parse(text === '' ? 'null' : text); } catch (_) { return text; }
            }
            return text;
        };

        JsonEditor.prototype.isPopup = function() { return true; };
        JsonEditor.prototype.isCancelAfterEnd = function() { return false; };
        JsonEditor.prototype.focusIn = function() { this._ta.focus(); };

        return JsonEditor;
    }

    function _editorBtnStyle(color, bg) {
        return [
            'background:' + bg,
            'border:1px solid ' + color,
            'color:' + color,
            'padding:2px 9px',
            'border-radius:3px',
            'cursor:pointer',
            'font-size:10px',
            'font-family:inherit',
            'line-height:16px',
            'height:20px',
        ].join(';');
    }

    // ── Column definitions ─────────────────────────────────────────────────────
    function buildColumnDefs(rows) {
    // Collect all unique keys across first N rows (handles sparse documents)
        const keys = [];
        const seen = {};
        const sampleSize = Math.min(rows.length, 50);
        for (let i = 0; i < sampleSize; i++) {
            const row = rows[i];
            if (row && typeof row === 'object') {
                Object.keys(row).forEach(function(k) {
                    if (!seen[k]) { seen[k] = true; keys.push(k); }
                });
            }
        }

        // Determine editability from config (only instance/collection APIs allow edits)
        const editable = !!(config && config.isEditable);

        return keys.map(function(field) {
            const sample = getSampleValue(rows, field, sampleSize);
            const isNum = typeof sample === 'number';
            const isBool = typeof sample === 'boolean';
            const isObj = sample !== null && typeof sample === 'object';

            // Primary key fields (_id, id) should never be edited
            const isPkField = field === '_id' || field === '__v';
            const cellEditable = editable && !isPkField;

            var cellEditor, cellEditorParams;
            if (isBool) {
                cellEditor = 'agCheckboxCellEditor';
                cellEditorParams = {};
            } else if (isObj) {
                cellEditor = createJsonCellEditor();
                cellEditorParams = {};
            } else {
                cellEditor = 'agTextCellEditor';
                cellEditorParams = { useFormatter: false };
            }

            return {
                field,
                headerName: field,
                editable: cellEditable,
                sortable: true,
                filter: isNum ? 'agNumberColumnFilter' : 'agTextColumnFilter',
                resizable: true,
                minWidth: 70,
                maxWidth: 600,
                flex: 1,
                wrapText: false,
                suppressSizeToFit: false,
                // Tooltip: show error detail for errored cells, otherwise show full value
                tooltipValueGetter: function(p) {
                    const key = rowKey(p.data, p.node ? p.node.rowIndex : -1);
                    const errKey = key + '::' + field;
                    if (errorMessages.has(errKey)) {
                        const e = errorMessages.get(errKey);
                        return e.message + (e.action ? '\n\nAction: ' + e.action : '');
                    }
                    if (p.value === null || p.value === undefined) return null;
                    if (typeof p.value === 'object') return JSON.stringify(p.value, null, 2);
                    return String(p.value);
                },
                // Render objects as compact JSON
                valueFormatter: function(p) {
                    if (p.value === null || p.value === undefined) return '';
                    if (typeof p.value === 'object') {
                        try { return JSON.stringify(p.value); } catch (_) { return '[Object]'; }
                    }
                    return String(p.value);
                },
                cellEditor: cellEditor,
                cellEditorParams: cellEditorParams,
                // Dynamic cell class: error takes priority over modified
                cellClass: function(p) {
                    const key = rowKey(p.data, p.node ? p.node.rowIndex : -1);
                    if (errorCells.has(key) && errorCells.get(key).has(field)) {
                        return 'cell-error';
                    }
                    if (pendingChanges.has(key) && pendingChanges.get(key).changes[field] !== undefined) {
                        return 'cell-modified';
                    }
                    return '';
                },
                // Dim non-editable cells slightly
                cellStyle: isPkField
                    ? {
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        color: 'var(--am-slate-41)',
                    }
                    : {
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                    },
                headerTooltip: field,
            };
        });
    }

    function getSampleValue(rows, field, limit) {
        for (let i = 0; i < limit; i++) {
            const v = rows[i] && rows[i][field];
            if (v !== null && v !== undefined) return v;
        }
        return null;
    }

    // ── Row identity ───────────────────────────────────────────────────────────
    function rowKey(data, rowIndex) {
        if (!data) return String(rowIndex);
        const kf = (config && config.keyField) || autoKeyField(data);
        if (kf && data[kf] !== undefined && data[kf] !== null) return String(data[kf]);
        return String(rowIndex);
    }

    function autoKeyField(row) {
        const candidates = ['_id', 'id', 'ID', 'Id', 'guid', 'uuid', 'key'];
        for (let i = 0; i < candidates.length; i++) {
            if (row[candidates[i]] !== undefined) return candidates[i];
        }
        return null;
    }

    // The id of a row in the grid : its key, else an id of its own for each row object (an answer of a custom API
    // often has no key field). AG Grid gives getRowId no node, so an index made every such row "-1" : the rows of the
    // answer before then stayed in the grid, mixed with the new ones.
    /** @type {WeakMap<object, string>} */
    const ownRowIds = new WeakMap();
    let lastOwnRowId = 0;
    function gridRowId(data) {
        const kf = data && ((config && config.keyField) || autoKeyField(data));
        if (kf && data[kf] !== undefined && data[kf] !== null) return String(data[kf]);
        if (!data || typeof data !== 'object') return 'row-' + (++lastOwnRowId);
        let id = ownRowIds.get(data);
        if (!id) {
            id = 'row-' + (++lastOwnRowId);
            ownRowIds.set(data, id);
        }
        return id;
    }

    // ── Grid initialization ────────────────────────────────────────────────────
    function initGrid() {
        const gridDiv = document.getElementById('myGrid');

        const gridOptions = {
            columnDefs: [],
            rowData: [],

            defaultColDef: {
                sortable: true,
                resizable: true,
                filter: true,
                editable: false, // overridden per-column in buildColumnDefs
                minWidth: 70,
                flex: 1,
                wrapText: false,
                cellStyle: {
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                },
            },

            // Row selection
            rowSelection: 'multiple',
            // Enable cell selection
            cellSelection: true,
            // suppressRowClickSelection: true,
            rowMultiSelectWithClick: false,

            // Keyboard navigation
            enableCellTextSelection: true,
            suppressScrollOnNewData: true,
            stopEditingWhenCellsLoseFocus: true,

            // Excel-like tab/enter navigation
            tabToNextCell: function(params) {
                return params.nextCellPosition;
            },

            // Copy focused cell value on Ctrl/Cmd+C
            onCellKeyDown: function(params) {
                const e = params.event;
                if ((e.ctrlKey || e.metaKey) && e.key === 'c') {
                    const val = params.value;
                    let text;
                    if (val === null || val === undefined) {
                        text = '';
                    } else if (typeof val === 'object') {
                        try { text = JSON.stringify(val); } catch (_) { text = '[Object]'; }
                    } else {
                        text = String(val);
                    }
                    navigator.clipboard.writeText(text).catch(function() {
                        const ta = document.createElement('textarea');
                        ta.value = text;
                        document.body.appendChild(ta);
                        ta.select();
                        document.execCommand('copy');
                        document.body.removeChild(ta);
                    });
                    e.preventDefault();
                }
            },

            // Edit events
            onCellValueChanged,

            // Selection change for status bar + delete button state
            onSelectionChanged: updateSelectionUI,

            // Row ID for stable updates
            getRowId: function(params) {
                return gridRowId(params.data);
            },

            // Enable tooltips
            tooltipShowDelay: 400,
            tooltipHideDelay: 3000,

            onGridReady: function(params) {
                gridApi = params.api;
                gridReady = true;
                postToParent(CMD.READY, {});
            },
        };

        agGrid.createGrid(gridDiv, gridOptions);
    }

    // ── Cell value change tracking ─────────────────────────────────────────────
    function onCellValueChanged(event) {
        const data = event.data;
        const field = event.colDef.field;
        const newVal = event.newValue;
        const oldVal = event.oldValue;
        const node = event.node;
        const rowIndex = node.rowIndex;

        if (newVal === oldVal) return;

        const key = rowKey(data, rowIndex);

        if (!pendingChanges.has(key)) {
            pendingChanges.set(key, {
                changes: {},
                node,
                rowData: deepClone(data),
            });
        }

        const entry = pendingChanges.get(key);
        entry.changes[field] = {
            old: oldVal,
            new: newVal,
        };

        // Clear any server-side error on this field so the cell goes back to modified state
        const errKey = key + '::' + field;
        if (errorCells.has(key)) {
            errorCells.get(key).delete(field);
            if (errorCells.get(key).size === 0) errorCells.delete(key);
        }
        errorMessages.delete(errKey);

        // Revert check: if new value equals the original loaded value, remove from changes
        const origRow = originalData[rowIndex];
        if (origRow) {
            const origVal = origRow[field];
            const isOrigObj = origVal !== null && typeof origVal === 'object';
            const isNewObj = newVal !== null && typeof newVal === 'object';
            const origStr = isOrigObj ? JSON.stringify(origVal) : String(origVal ?? '');
            const newStr = isNewObj ? JSON.stringify(newVal) : String(newVal ?? '');
            if (origStr === newStr) {
                delete entry.changes[field];
                if (Object.keys(entry.changes).length === 0) {
                    pendingChanges.delete(key);
                }
            }
        }

        updatePendingUI();

        // Refresh this cell to apply/remove cell-modified class
        if (gridApi) {
            gridApi.refreshCells({
                rowNodes: [node],
                columns: [field],
                force: true,
            });
        }
    }

    // ── Pending UI ─────────────────────────────────────────────────────────────
    function updatePendingUI() {
        const count = pendingChanges.size;
        const hasPending = count > 0 && !!(config && config.isEditable);
        const saveBtn = document.getElementById('btnSaveEdits');
        const discardBtn = document.getElementById('btnDiscardEdits');
        const sep = document.getElementById('editSep');
        const pill = document.getElementById('pendingPill');

        saveBtn.style.display = hasPending ? '' : 'none';
        discardBtn.style.display = hasPending ? '' : 'none';
        sep.style.display = hasPending ? '' : 'none';
        pill.textContent = String(count);
    }

    function updateAddColumnUI(hasData) {
        const btn = document.getElementById('btnAddColumn');
        if (btn) btn.style.display = hasData ? '' : 'none';
    }

    function updateSelectionUI() {
        if (!gridApi) return;

        const selectedRows = gridApi.getSelectedRows().length;
        const el = document.getElementById('selCount');
        const sep2 = document.getElementById('statusSep2');
        const deleteBtn = document.getElementById('btnDeleteRows');
        const canDelete = !!(config && config.updateUrl);

        if (deleteBtn) {
            deleteBtn.style.display = canDelete ? '' : 'none';
            deleteBtn.disabled = !canDelete || selectedRows === 0;
        }

        if (selectedRows > 0) {
            el.textContent = selectedRows + ' selected';
            el.style.display = '';
            sep2.style.display = '';
        } else {
            el.style.display = 'none';
            sep2.style.display = 'none';
        }
    }

    function showConfirmation(message, confirmLabel, cancelLabel) {
        return new Promise(function(resolve) {
            const overlay = document.getElementById('confirmOverlay');
            const messageEl = document.getElementById('confirmMessage');
            const okBtn = document.getElementById('confirmOkBtn');
            const cancelBtn = document.getElementById('confirmCancelBtn');

            if (!overlay || !messageEl || !okBtn || !cancelBtn) {
                resolve(false);
                return;
            }

            messageEl.textContent = message;
            okBtn.textContent = confirmLabel || 'Delete';
            cancelBtn.textContent = cancelLabel || 'Cancel';
            overlay.style.display = 'flex';

            const cleanup = function(result) {
                overlay.style.display = 'none';
                okBtn.removeEventListener('click', onConfirm);
                cancelBtn.removeEventListener('click', onCancel);
                window.removeEventListener('keydown', onKeyDown);
                resolve(result);
            };

            const onConfirm = function() { cleanup(true); };
            const onCancel = function() { cleanup(false); };
            const onKeyDown = function(event) {
                if (event.key === 'Escape') {
                    event.preventDefault();
                    cleanup(false);
                }
            };

            okBtn.addEventListener('click', onConfirm);
            cancelBtn.addEventListener('click', onCancel);
            window.addEventListener('keydown', onKeyDown);
            cancelBtn.focus();
        });
    }

    function getDeleteUrl(key) {
        if (!config || !config.updateUrl) return null;
        const url = config.updateUrl;
        const encodedKey = encodeURIComponent(key);

        if (url.indexOf('{id}') !== -1) {
            const replaced = url.replace('{id}', encodedKey);
            return replaced.replace(/\/update-by-id\/[^/?]+/i, '/' + encodedKey);
        }
        if (url.indexOf(':id') !== -1) {
            const replaced = url.replace(':id', encodedKey);
            return replaced.replace(/\/update-by-id\/[^/?]+/i, '/' + encodedKey);
        }

        const qIdx = url.indexOf('?');
        if (qIdx === -1) {
            return url.replace(/\/+$/, '') + '/' + encodedKey;
        }
        return url.slice(0, qIdx).replace(/\/+$/, '') + '/' + encodedKey + url.slice(qIdx);
    }

    // A request for the backend goes inside the encrypted channel of the admin panel when the panel offers it
    // (SecureChannelCS, as window.__amSecureFetch) : the tokens of the API under test go with it.
    function send(url, init) {
        try {
            const panel = window.parent;
            if (panel && panel !== window && typeof panel.__amSecureFetch === 'function') return panel.__amSecureFetch(url, init);
        } catch (e) {
            // the parent is of another origin : plain fetch
        }
        return fetch(url, init);
    }

    function deleteRow(key) {
        const url = getDeleteUrl(key);
        if (!url) {
            return Promise.resolve({ error: 'Unable to build delete URL' });
        }

        const headers = Object.assign({}, config.headers || {});

        return send(url, {
            method: 'DELETE',
            headers,
        })
            .then(function(res) {
                if (!res.ok) {
                    return res.text().then(function(t) {
                        return { error: 'HTTP ' + res.status + (t ? ': ' + t.slice(0, 80) : '') };
                    });
                }
                return { ok: true };
            })
            .catch(function(err) {
                return { error: err.message };
            });
    }

    function deleteSelectedRows() {
        if (!gridApi) return;

        const selectedNodes = gridApi.getSelectedNodes();
        if (!selectedNodes || !selectedNodes.length) {
            setStatus('error', 'No rows selected to delete');
            return;
        }

        const selectedKeys = selectedNodes.map(function(node) {
            return rowKey(node.data, node.rowIndex);
        }).filter(Boolean);

        if (!selectedKeys.length) {
            setStatus('error', 'Unable to determine selected row key');
            return;
        }

        showConfirmation(
            'Delete ' + selectedKeys.length + ' selected row' + (selectedKeys.length !== 1 ? 's' : '') + '?\n\nThis action cannot be undone.',
            'Delete',
            'Cancel'
        ).then(function(confirmed) {
            if (!confirmed) return;

            setStatus('loading', 'Deleting…');
            showLoading(true);

            Promise.all(selectedKeys.map(deleteRow))
                .then(function(results) {
                    showLoading(false);
                    const failed = [];
                    const successKeys = new Set();

                    results.forEach(function(result, idx) {
                        if (result && result.error) {
                            failed.push(result.error);
                        } else {
                            successKeys.add(selectedKeys[idx]);
                        }
                    });

                    if (successKeys.size) {
                        const removedData = selectedNodes
                            .filter(function(node) { return successKeys.has(rowKey(node.data, node.rowIndex)); })
                            .map(function(node) { return node.data; });

                        if (gridApi) {
                            gridApi.applyTransaction({ remove: removedData });
                        }

                        originalData = originalData.filter(function(row, idx) {
                            return !successKeys.has(rowKey(row, idx));
                        });

                        successKeys.forEach(function(key) {
                            if (pendingChanges.has(key)) pendingChanges.delete(key);
                        });

                        updatePendingUI();
                        updateSelectionUI();
                        setRowCount(originalData.length);
                    }

                    if (failed.length === 0) {
                        setStatus('success', 'Deleted ' + successKeys.size + ' row' + (successKeys.size !== 1 ? 's' : ''));
                    } else {
                        setStatus('error', failed.length + ' delete error(s): ' + failed.slice(0, 2).join('; '));
                    }
                })
                .catch(function(err) {
                    showLoading(false);
                    setStatus('error', 'Delete failed: ' + err.message);
                });
        });

    }

    // ── Save pending edits ─────────────────────────────────────────────────────
    function saveEdits() {
        if (!pendingChanges.size) return;

        setStatus('loading', 'Saving…');
        showLoading(true);

        const keys = [];
        const promises = [];
        pendingChanges.forEach(function(entry, key) {
            keys.push(key);
            promises.push(updateRow(key, entry));
        });

        Promise.all(promises)
            .then(function(results) {
                showLoading(false);

                // Reset error state before re-evaluating
                errorCells.clear();
                errorMessages.clear();

                const errors = results.filter(function(r) { return r && r.error; });
                const ok = results.length - errors.length;

                if (errors.length === 0) {
                    // Commit originals
                    pendingChanges.forEach(function(entry) {
                        const idx = entry.node.rowIndex;
                        if (originalData[idx]) {
                            Object.keys(entry.changes).forEach(function(f) {
                                originalData[idx][f] = entry.changes[f].new;
                            });
                        }
                    });
                    pendingChanges.clear();
                    updatePendingUI();
                    if (gridApi) gridApi.refreshCells({ force: true });
                    setStatus('success', 'Saved ' + ok + ' row' + (ok !== 1 ? 's' : ''));
                    postToParent(CMD.ROW_UPDATED, {
                        count: ok,
                        errors: [],
                    });
                } else {
                    // Populate field-level error state and refresh affected cells
                    const nodesToRefresh = [];
                    results.forEach(function(result, i) {
                        if (result && result.fieldErrors && result.fieldErrors.length > 0) {
                            const key = keys[i];
                            result.fieldErrors.forEach(function(fe) {
                                if (!errorCells.has(key)) errorCells.set(key, new Set());
                                errorCells.get(key).add(fe.field);
                                errorMessages.set(key + '::' + fe.field, {
                                    message: fe.message || '',
                                    action: fe.action || '',
                                });
                            });
                            const entry = pendingChanges.get(key);
                            if (entry && entry.node) nodesToRefresh.push(entry.node);
                        }
                    });

                    if (gridApi && nodesToRefresh.length > 0) {
                        gridApi.refreshCells({ rowNodes: nodesToRefresh, force: true });
                    }

                    const errMsgs = errors.map(function(e) { return e.error; });
                    setStatus('error', errors.length + ' error(s): ' + errMsgs.slice(0, 2).join('; '));
                    postToParent(CMD.ROW_UPDATED, {
                        count: ok,
                        errors: errMsgs,
                    });
                }
            })
            .catch(function(err) {
                showLoading(false);
                setStatus('error', 'Save failed: ' + err.message);
            });
    }

    function updateRow(key, entry) {
        // Without an updateUrl, no network call — edits are local only
        if (!config || !config.updateUrl) {
            return Promise.resolve({ ok: true });
        }

        // URL format from Angular: {baseUrl}/update-by-id/{id}/?...
        // Replace the {id} placeholder with the actual row key
        let url = config.updateUrl;
        if (url.indexOf('{id}') !== -1) {
            url = url.replace('{id}', encodeURIComponent(key));
        } else if (url.indexOf(':id') !== -1) {
            url = url.replace(':id', encodeURIComponent(key));
        } else {
            // Fallback: append the key before any query string
            const qIdx = url.indexOf('?');
            if (qIdx === -1) {
                url = url.replace(/\/+$/, '') + '/' + encodeURIComponent(key) + '/';
            } else {
                url = url.slice(0, qIdx).replace(/\/+$/, '') + '/' + encodeURIComponent(key) + '/' + url.slice(qIdx);
            }
        }

        const method = (config.updateMethod || 'PUT').toUpperCase();
        // The headers of the request the rows came from, but its own content type and length : the body here is JSON,
        // and a content-type of that request next to this one is joined to it ("application/json, application/json"),
        // which the server refuses as Unsupported Media Type.
        const headers = { 'Content-Type': 'application/json' };
        Object.keys(config.headers || {}).forEach(function(name) {
            if (!/^content-(type|length)$/i.test(name)) headers[name] = config.headers[name];
        });

        // Build request body with only the changed fields
        const body = {};
        Object.keys(entry.changes).forEach(function(f) {
            body[f] = entry.changes[f].new;
        });

        return send(url, {
            method,
            headers,
            body: JSON.stringify(body),
        })
            .then(function(res) {
                if (!res.ok) {
                    return res.text().then(function(t) {
                        // Try to parse a structured error response (success:false + errors array)
                        try {
                            const json = JSON.parse(t);
                            if (json && json.success === false && Array.isArray(json.errors) && json.errors.length > 0) {
                                const fieldErrors = json.errors.map(function(e) {
                                    return { field: e.field, message: e.message, action: e.action, code: e.code };
                                });
                                const errMsg = json.errors.map(function(e) { return e.message; }).join('; ');
                                return { error: errMsg, fieldErrors: fieldErrors };
                            }
                        } catch (_) { /* not JSON — fall through */ }
                        return { error: 'HTTP ' + res.status + (t ? ': ' + t.slice(0, 120) : '') };
                    });
                }
                return { ok: true };
            })
            .catch(function(err) {
                return { error: err.message };
            });
    }

    // ── Discard pending edits ──────────────────────────────────────────────────
    function discardEdits() {
        if (!pendingChanges.size) return;

        pendingChanges.forEach(function(entry) {
            const origRow = originalData[entry.node.rowIndex];
            if (origRow) {
                // Restore each changed field on the node
                const restored = Object.assign({}, entry.node.data);
                Object.keys(entry.changes).forEach(function(f) {
                    restored[f] = origRow[f];
                });
                entry.node.setData(restored);
            }
        });

        pendingChanges.clear();
        updatePendingUI();
        if (gridApi) gridApi.refreshCells({ force: true });
        setStatus('', 'Edits discarded');
    }

    // ── Add column ─────────────────────────────────────────────────────────────
    function promptAddColumn() {
        return new Promise(function(resolve) {
            const overlay = document.getElementById('addColOverlay');
            const input = document.getElementById('addColInput');
            const okBtn = document.getElementById('addColOkBtn');
            const cancelBtn = document.getElementById('addColCancelBtn');

            input.value = '';
            overlay.style.display = 'flex';
            setTimeout(function() { input.focus(); }, 50);

            const cleanup = function(result) {
                overlay.style.display = 'none';
                okBtn.removeEventListener('click', onConfirm);
                cancelBtn.removeEventListener('click', onCancel);
                input.removeEventListener('keydown', onKeyDown);
                window.removeEventListener('keydown', onEscape);
                resolve(result);
            };

            const onConfirm = function() { cleanup(input.value.trim()); };
            const onCancel = function() { cleanup(null); };
            const onKeyDown = function(e) {
                if (e.key === 'Enter') { e.preventDefault(); onConfirm(); }
            };
            const onEscape = function(e) {
                if (e.key === 'Escape') { e.preventDefault(); cleanup(null); }
            };

            okBtn.addEventListener('click', onConfirm);
            cancelBtn.addEventListener('click', onCancel);
            input.addEventListener('keydown', onKeyDown);
            window.addEventListener('keydown', onEscape);
        });
    }

    function addColumn() {
        promptAddColumn().then(function(name) {
            if (!name) return;

            const existingCols = gridApi ? (gridApi.getColumnDefs() || []) : [];
            const exists = existingCols.some(function(c) { return c.field === name; });
            if (exists) {
                setStatus('error', 'Column "' + name + '" already exists');
                return;
            }

            const editable = !!(config && config.isEditable);
            const newColDef = {
                field: name,
                headerName: name,
                editable: editable,
                sortable: true,
                filter: 'agTextColumnFilter',
                resizable: true,
                minWidth: 70,
                flex: 1,
                wrapText: false,
                tooltipValueGetter: function(p) {
                    if (p.value === null || p.value === undefined) return null;
                    return String(p.value);
                },
                valueFormatter: function(p) {
                    if (p.value === null || p.value === undefined) return '';
                    if (typeof p.value === 'object') { try { return JSON.stringify(p.value); } catch (_) { return '[Object]'; } }
                    return String(p.value);
                },
                cellEditor: 'agTextCellEditor',
                cellEditorParams: { useFormatter: false },
                cellClass: function(p) {
                    const key = rowKey(p.data, p.node ? p.node.rowIndex : -1);
                    if (pendingChanges.has(key) && pendingChanges.get(key).changes[name] !== undefined) {
                        return 'cell-modified';
                    }
                    return '';
                },
                cellStyle: { overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' },
                headerTooltip: name,
            };

            if (gridApi) {
                gridApi.setGridOption('columnDefs', existingCols.concat([newColDef]));
                setStatus('success', 'Column "' + name + '" added');
            }
        });
    }

    // ── Export ─────────────────────────────────────────────────────────────────
    function exportCsv() {
        if (!gridApi) return;
        gridApi.exportDataAsCsv({
            fileName: 'export.csv',
            processCellCallback: function(params) {
                const v = params.value;
                if (v === null || v === undefined) return '';
                if (typeof v === 'object') { try { return JSON.stringify(v); } catch (_) { return ''; } }
                return String(v);
            },
        });
    }

    function exportExcel() {
        if (!gridApi || !window.XLSX) {
            alert('SheetJS library not loaded. Check your network connection.');
            return;
        }

        const rows = getAllRows();
        if (!rows.length) { alert('No data to export.'); return; }

        const headers = getVisibleColumns();
        const wsData = [headers].concat(rows.map(function(r) {
            return headers.map(function(h) {
                const v = r[h];
                if (v === null || v === undefined) return '';
                if (typeof v === 'object') { try { return JSON.stringify(v); } catch (_) { return ''; } }
                return v;
            });
        }));

        const ws = XLSX.utils.aoa_to_sheet(wsData);

        // Auto column widths (rough heuristic)
        ws['!cols'] = headers.map(function(h, i) {
            let max = h.length;
            for (let r = 1; r < Math.min(wsData.length, 100); r++) {
                const s = wsData[r][i];
                if (s != null) max = Math.max(max, String(s).length);
            }
            return { wch: Math.min(max + 2, 60) };
        });

        const wb = XLSX.utils.book_new();
        XLSX.utils.book_append_sheet(wb, ws, 'Data');
        XLSX.writeFile(wb, 'export.xlsx');
    }

    function exportPdf() {
        if (!window.jspdf) {
            alert('jsPDF library not loaded. Check your network connection.');
            return;
        }

        const rows = getAllRows();
        if (!rows.length) { alert('No data to export.'); return; }

        const jsPDF = window.jspdf.jsPDF;
        const doc = new jsPDF({
            orientation: 'landscape',
            unit: 'pt',
            format: 'a4',
        });
        const headers = getVisibleColumns();

        const body = rows.map(function(r) {
            return headers.map(function(h) {
                const v = r[h];
                if (v === null || v === undefined) return '';
                if (typeof v === 'object') { try { return JSON.stringify(v); } catch (_) { return ''; } }
                return String(v);
            });
        });

        doc.autoTable({
            head: [headers],
            body,
            startY: 20,
            styles: {
                fontSize: 7,
                cellPadding: 3,
                overflow: 'ellipsize',
                cellWidth: 'wrap',
                font: 'helvetica',
                textColor: [30, 30, 30],
                lineColor: [210, 210, 210],
                lineWidth: 0.1,
            },
            headStyles: {
                fillColor: [55, 65, 81],
                textColor: [255, 255, 255],
                fontStyle: 'bold',
            },
            bodyStyles: {
                fillColor: [255, 255, 255],
                textColor: [30, 30, 30],
            },
            alternateRowStyles: {
                fillColor: [248, 249, 250],
            },
            margin: {
                top: 20,
                left: 10,
                right: 10,
            },
        });

        doc.save('export.pdf');
    }

    function getAllRows() {
        const rows = [];
        if (gridApi) {
            gridApi.forEachNodeAfterFilterAndSort(function(node) {
                if (node.data) rows.push(node.data);
            });
        }
        return rows;
    }

    function getVisibleColumns() {
        if (!gridApi) return [];
        return gridApi.getColumnDefs().map(function(c) { return c.field; }).filter(Boolean);
    }

    // ── UI helpers ─────────────────────────────────────────────────────────────
    function setStatus(type, text) {
        const dot = document.getElementById('statusDot');
        const span = document.getElementById('statusText');
        dot.className = 'status-dot' + (type ? ' ' + type : '');
        span.textContent = text;
    }

    function showLoading(show) {
        document.getElementById('loadingOverlay').style.display = show ? 'flex' : 'none';
    }

    function showEmpty(show) {
        document.getElementById('emptyState').style.display = show ? 'flex' : 'none';
    }

    function hideEmpty(hide) {
        document.getElementById('emptyState').style.display = hide ? 'none' : '';
    }

    function setRowCount(count) {
        const el = document.getElementById('rowCount');
        const sep = document.getElementById('statusSep');
        if (count > 0) {
            el.textContent = count.toLocaleString() + ' row' + (count !== 1 ? 's' : '');
            el.style.display = '';
            sep.style.display = '';
        } else {
            el.style.display = 'none';
            sep.style.display = 'none';
        }
    }

    // ── Utilities ──────────────────────────────────────────────────────────────
    function normalizeToArray(data) {
        if (!data) return [];
        if (Array.isArray(data)) {
            // Drop null/undefined entries — AG Grid renders them as blank rows.
            return data.filter(function(r) { return r != null; });
        }
        if (typeof data === 'object') return [data];
        return [];
    }

    function deepClone(obj) {
        try { return JSON.parse(JSON.stringify(obj)); } catch (_) { return obj; }
    }

    // ── Bootstrap ──────────────────────────────────────────────────────────────
    document.addEventListener('DOMContentLoaded', function() {
    // Wait for AG Grid to be available (CDN async)
        waitForAgGrid(function() {
            initGrid();

            // Toolbar buttons
            document.getElementById('btnSaveEdits').addEventListener('click', saveEdits);
            document.getElementById('btnDiscardEdits').addEventListener('click', discardEdits);
            document.getElementById('btnDeleteRows').addEventListener('click', deleteSelectedRows);
            document.getElementById('btnAddColumn').addEventListener('click', addColumn);

            document.getElementById('btnAutoSize').addEventListener('click', function() {
                if (gridApi) gridApi.autoSizeAllColumns();
            });

            document.getElementById('btnFitGrid').addEventListener('click', function() {
                if (gridApi) gridApi.sizeColumnsToFit();
            });

            document.getElementById('quickFilter').addEventListener('input', function(e) {
                if (gridApi) gridApi.setGridOption('quickFilterText', e.target.value);
            });

            // Export dropdown toggle
            const exportMenu = document.getElementById('exportMenu');
            document.getElementById('btnExport').addEventListener('click', function(e) {
                e.stopPropagation();
                exportMenu.classList.toggle('open');
            });
            document.addEventListener('click', function() {
                exportMenu.classList.remove('open');
            });

            document.getElementById('btnExportCsv').addEventListener('click', function() {
                exportMenu.classList.remove('open');
                exportCsv();
            });
            document.getElementById('btnExportExcel').addEventListener('click', function() {
                exportMenu.classList.remove('open');
                exportExcel();
            });
            document.getElementById('btnExportPdf').addEventListener('click', function() {
                exportMenu.classList.remove('open');
                exportPdf();
            });

            // Keyboard shortcut: Ctrl+S / Cmd+S → save edits
            document.addEventListener('keydown', function(e) {
                if ((e.ctrlKey || e.metaKey) && e.key === 's') {
                    e.preventDefault();
                    if (pendingChanges.size) saveEdits();
                }
                // Ctrl+Z → discard
                if ((e.ctrlKey || e.metaKey) && e.key === 'z') {
                    e.preventDefault();
                    discardEdits();
                }
            });
        });
    });

    function waitForAgGrid(cb) {
        if (window.agGrid) { cb(); return; }
        let tries = 0;
        var iv = setInterval(function() {
            if (window.agGrid) { clearInterval(iv); cb(); return; }
            if (++tries > 100) {
                clearInterval(iv);
                document.getElementById('emptyState').querySelector('span').textContent = 'Failed to load AG Grid.';
                showEmpty(true);
            }
        }, 100);
    }
})();
