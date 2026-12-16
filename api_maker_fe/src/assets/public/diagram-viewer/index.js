/**
 * Entity Diagram Viewer — index.js
 * Dark-mode, canvas-based ER diagram with instance/database/table hierarchy,
 * relations, validations, conversions, zoom/pan, export, animations.
 */

// Global variable — set to an array of schemas to override data.json loading.
// Can also be used from the browser console: window.DIAGRAM_DATA = [...]; loadFromGlobal();
window.DIAGRAM_DATA = null;

// ═══════════════════════════════════════════════════════════════════
// CONSTANTS
// ═══════════════════════════════════════════════════════════════════

// The colours are steps of the palette of the panel (assets/styles/root-styles.css, loaded before this script) : a
// canvas takes colour strings, not CSS variables, so the steps are read here.
const PALETTE = getComputedStyle(document.documentElement);
function css(step) {
    return PALETTE.getPropertyValue(step).trim();
}
function cssRgba(step, alpha) {
    return `rgba(${css(step + '-rgb')},${alpha})`;
}

// Brand accent — single source of truth. All shades are derived via ac().
let ACCENT = css('--am-blue-35-rgb').split(',').map(Number); // the brand blue

/**
 * ac(factor, alpha) — produce a shade of the brand accent colour.
 *   factor > 1  → lighter   (e.g. 1.44 → #a8000c)
 *   factor < 1  → darker    (e.g. 0.52 → #3d0004)
 *   alpha  < 1  → semi-transparent rgba, otherwise solid hex
 */
function ac(factor = 1, alpha = 1) {
    const [r, g, b] = ACCENT;
    const nr = Math.min(255, Math.round(r * factor));
    const ng = Math.min(255, Math.round(g * factor));
    const nb = Math.min(255, Math.round(b * factor));
    if (alpha < 1) return `rgba(${nr},${ng},${nb},${alpha})`;
    return '#' + [nr, ng, nb].map(x => x.toString(16).padStart(2, '0')).join('');
}

/** The colours of the dark canvas, read from the palette now : a palette of the Appearance page changes them. */
function darkColours() {
    return {
        bg: css('--am-slate-07b'),
        grid: cssRgba('--am-slate-21c', 0.35),
    
        // Instance box
        instBg: cssRgba('--am-slate-03', 0.98),
        instBorder: css('--am-slate-21d'),
        instHeader1: css('--am-slate-10b'),
        instHeader2: css('--am-slate-07c'),
    
        // Database box
        dbBg: cssRgba('--am-slate-11b', 0.97),
        dbBorder: css('--am-slate-28b'),
        dbHeader1: css('--am-slate-13b'),
        dbHeader2: css('--am-slate-16c'),
    
        // Table
        tableBg: css('--am-slate-07b'),
        tableBgHov: css('--am-slate-08b'),
        tableBgSel: css('--am-slate-02'),
        // tableBorder:      ac(1.18, 0.85),  // visible border
        tableBorder: css('--am-slate-28b'),
        tableBorderHov: ac(1.44, 1.0), // lighter on hover
        // Table header = the panel's .card-header (colors-dark.scss) : a slate base under a brand blue -> green tint
        tableHeader1: css('--am-slate-22'),
        tableHeader2: css('--am-slate-16'),
        tableHeaderTint: [
            [0, cssRgba('--am-blue-35', 0.34)],
            [0.45, cssRgba('--am-blue-35', 0.14)],
            [0.7, cssRgba('--am-green-27', 0.12)],
            [1, cssRgba('--am-green-27', 0.26)],
        ],
        tableHdrLine: ac(1, 0.5), // header separator
        // Selected table header = the panel's .btn-primary : brand blue -> teal -> green (--am-grad-brand-3)
        tableHeaderSel: [
            [0, css('--am-blue-35')],
            [0.55, css('--am-teal-23')],
            [1, css('--am-green-27')],
        ],
        tableAccent: ac(), // #750008
        tableAccentSel: css('--am-blue-66'),
        tableAccentSel2: css('--am-green-44'),
    
        // Text
        text: css('--am-slate-93b'),
        textMuted: css('--am-slate-58b'),
        textDim: css('--am-slate-33'),
    
        // Semantic
        pk: css('--am-amber-56'),
        fk: css('--am-cyan-53'),
        virtual: css('--am-amber-30'),
        required: css('--am-red-72'),
        glow: cssRgba('--am-blue-68', 0.6),
    
        // Type colors
        types: {
            string: css('--am-blue-68'),
            number: css('--am-indigo-76'),
            boolean: css('--am-green-52'),
            date: css('--am-orange-62'),
            objectId: css('--am-amber-56'),
            file: css('--am-violet-75'),
            files: css('--am-violet-75'),
        },
        // A type without its own colour
        typeOther: css('--am-slate-64'),
    
        // Relation palette (gradient pairs [from, to])
        rels: [
            [css('--am-blue-68'), css('--am-cyan-53')],
            [css('--am-pink-70'), css('--am-violet-75')],
            [css('--am-green-52'), css('--am-blue-68')],
            [css('--am-amber-56'), css('--am-orange-62')],
            [css('--am-indigo-76'), css('--am-pink-70')],
            [css('--am-cyan-53'), css('--am-green-52')],
        ],
    
        // Grid dots
        gridDot: cssRgba('--am-slate-21c', 0.6),
    
        // Instance header : name, INSTANCE badge, server icon
        instName: css('--am-slate-100'),
        instBadgeBg: cssRgba('--am-slate-100', 0.1),
        instBadgeText: cssRgba('--am-slate-100', 0.55),
        serverStroke: cssRgba('--am-slate-100', 0.75),
        serverFill: cssRgba('--am-slate-100', 0.08),
        serverLedOff: cssRgba('--am-slate-100', 0.2),
    
        // Database header : name, database icon
        dbName: css('--am-slate-81'),
        dbIconStroke: cssRgba('--am-slate-100', 0.55),
        dbIconFill: cssRgba('--am-slate-100', 0.08),
        dbIconFillLow: cssRgba('--am-slate-100', 0.05),
    
        // Table header : name and the column count chip (Sel = selected table, on the blue header)
        tableShadow: cssRgba('--am-slate-00', 0.5),
        tableName: css('--am-slate-96b'),
        tableNameSel: css('--am-slate-96b'),
        chipBg: cssRgba('--am-slate-100', 0.12),
        chipText: cssRgba('--am-slate-100', 0.55),
        chipBgSel: cssRgba('--am-slate-100', 0.12),
        chipTextSel: cssRgba('--am-slate-100', 0.55),
    
        // Column marks on the right of a row
        marks: {
            virtual: css('--am-amber-52'),
            unique: css('--am-blue-68'),
            email: css('--am-blue-68'),
            enum: css('--am-indigo-76'),
            lock: css('--am-amber-56'),
            hash: css('--am-amber-52'),
            def: css('--am-green-67'),
            autoInc: css('--am-orange-62'),
        },
    
        // Label of a selected relation
        relLabelBg: cssRgba('--am-slate-07b', 0.9),
    
        // Export SVG
        svg: {
            instBg: css('--am-slate-09c'),
            instBorder: css('--am-blue-60'),
            instHeader: css('--am-blue-47'),
            instName: 'white',
            dbBg: css('--am-slate-11b'),
            dbBorder: css('--am-slate-20b'),
            dbHeader: css('--am-slate-13b'),
            dbName: css('--am-slate-81'),
            tableBg: css('--am-slate-11b'),
            tableBorder: css('--am-slate-21c'),
            tableHeader: css('--am-slate-17c'),
            tableAccent: css('--am-blue-60'),
            tableName: css('--am-slate-96b'),
            tableHdrLine: css('--am-slate-15e'),
            groupText: css('--am-slate-58b'),
            colText: css('--am-slate-93b'),
        },
    };
}
const DARK_C = darkColours();


// LIGHT canvas palette (brand blue/green, white surfaces). Inherits accent-derived values.
// Every text colour here is dark enough to read on the white and pale blue surfaces : the bright steps of the dark
// palette (amber-56, cyan-53, blue-68...) are too pale on white.
function lightColours(dark) {
    return Object.assign({}, dark, {
        bg: css('--am-slate-95'),
        grid: cssRgba('--am-blue-35', 0.10),
        instBg: cssRgba('--am-slate-100', 0.98),
        instBorder: css('--am-slate-85b'),
        instHeader1: css('--am-slate-94'),
        instHeader2: css('--am-slate-92b'),
        dbBg: cssRgba('--am-slate-100', 0.98),
        dbBorder: css('--am-slate-85b'),
        dbHeader1: css('--am-slate-97d'),
        dbHeader2: css('--am-slate-94b'),
        tableBg: css('--am-slate-100'),
        tableBgHov: css('--am-slate-97d'),
        tableBgSel: css('--am-slate-96'),
        tableBorder: css('--am-slate-85b'),
        // Table header = the panel's .card-header (colors-light.scss)
        tableHeader1: css('--am-slate-95'),
        tableHeader2: css('--am-slate-95'),
        tableHeaderTint: [
            [0, cssRgba('--am-blue-35', 0.12)],
            [0.45, cssRgba('--am-blue-35', 0.04)],
            [0.7, cssRgba('--am-green-27', 0.04)],
            [1, cssRgba('--am-green-27', 0.1)],
        ],
        text: css('--am-slate-15d'),
        textMuted: css('--am-slate-34'),
        textDim: css('--am-slate-53b'),
    
        // Semantic
        pk: css('--am-amber-30'),
        fk: css('--am-cyan-37'),
        virtual: css('--am-orange-28'),
        required: css('--am-red-46'),
        glow: cssRgba('--am-blue-35', 0.5),
    
        types: {
            string: css('--am-blue-40'),
            number: css('--am-indigo-57'),
            boolean: css('--am-green-29'),
            date: css('--am-orange-38'),
            objectId: css('--am-amber-30'),
            file: css('--am-violet-44'),
            files: css('--am-violet-44'),
        },
        typeOther: css('--am-slate-45'),
    
        rels: [
            [css('--am-blue-40'), css('--am-cyan-37')],
            [css('--am-pink-45'), css('--am-violet-44')],
            [css('--am-green-29'), css('--am-blue-40')],
            [css('--am-amber-30'), css('--am-orange-38')],
            [css('--am-indigo-57'), css('--am-pink-45')],
            [css('--am-cyan-37'), css('--am-green-29')],
        ],
    
        gridDot: cssRgba('--am-blue-35', 0.18),
    
        instName: css('--am-slate-15d'),
        instBadgeBg: cssRgba('--am-blue-35', 0.1),
        instBadgeText: css('--am-slate-34'),
        serverStroke: cssRgba('--am-slate-34', 0.85),
        serverFill: cssRgba('--am-blue-35', 0.06),
        serverLedOff: cssRgba('--am-slate-34', 0.25),
    
        dbName: css('--am-slate-16'),
        dbIconStroke: cssRgba('--am-slate-34', 0.7),
        dbIconFill: cssRgba('--am-blue-35', 0.06),
        dbIconFillLow: cssRgba('--am-blue-35', 0.04),
    
        // The selected table keeps its brand blue header : its name stays white there
        tableShadow: cssRgba('--am-blue-14', 0.12),
        tableName: css('--am-slate-15d'),
        tableNameSel: css('--am-slate-100'),
        chipBg: cssRgba('--am-blue-35', 0.1),
        chipText: css('--am-slate-34'),
        chipBgSel: cssRgba('--am-slate-100', 0.2),
        chipTextSel: cssRgba('--am-slate-100', 0.85),
    
        marks: {
            virtual: css('--am-orange-28'),
            unique: css('--am-blue-40'),
            email: css('--am-blue-40'),
            enum: css('--am-indigo-57'),
            lock: css('--am-amber-30'),
            hash: css('--am-amber-30'),
            def: css('--am-green-29'),
            autoInc: css('--am-orange-38'),
        },
    
        relLabelBg: cssRgba('--am-slate-100', 0.92),
    
        svg: {
            instBg: css('--am-slate-100'),
            instBorder: css('--am-blue-60'),
            instHeader: css('--am-blue-47'),
            instName: 'white',
            dbBg: css('--am-slate-97d'),
            dbBorder: css('--am-slate-85b'),
            dbHeader: css('--am-slate-94'),
            dbName: css('--am-slate-16'),
            tableBg: css('--am-slate-100'),
            tableBorder: css('--am-slate-85b'),
            tableHeader: css('--am-slate-94'),
            tableAccent: css('--am-blue-35'),
            tableName: css('--am-slate-15d'),
            tableHdrLine: css('--am-slate-85b'),
            groupText: css('--am-slate-34'),
            colText: css('--am-slate-15d'),
        },
    });
}
const LIGHT_C = lightColours(DARK_C);

// Active palette (mutable so theme can switch at runtime). Reassigned by applyDiagramTheme().
let C = DARK_C;

function applyDiagramTheme(isLight) {
    C = isLight ? LIGHT_C : DARK_C;
    document.documentElement.classList.toggle('light', !!isLight);
    if (typeof scheduleRender === 'function') {
        try { scheduleRender(); } catch (e) {}
    }
}

const L = {
    // Table geometry
    TABLE_MIN_W: 230,
    TABLE_MAX_W: 320,
    TABLE_HDR_H: 40,
    TABLE_ROW_H: 27,
    TABLE_PAD_X: 12,
    TABLE_FOOT_PAD: 6,
    TABLE_R: 8,

    // Database box
    DB_HDR_H: 44,
    DB_PAD_X: 40,
    DB_PAD_Y: 68, // extra vertical space so connectors can route between the header and first table
    DB_GAP_X: 56,
    DB_GAP_Y: 48,
    DB_R: 12,

    // Instance box
    INST_HDR_H: 52,
    INST_PAD_X: 52,
    INST_PAD_Y: 68, // same intent — room for connectors above the first DB box
    INST_GAP: 120,
    INST_R: 16,

    // Grid
    GRID_SIZE: 40,

    // Relation curve tension
    TENSION_MIN: 60,
    TENSION_MAX: 220,
};

// ═══════════════════════════════════════════════════════════════════
// STATE
// ═══════════════════════════════════════════════════════════════════

/** @type {HTMLCanvasElement} */ const canvas = document.getElementById('canvas');
/** @type {CanvasRenderingContext2D} */ const ctx = canvas.getContext('2d');

/**
 * Flat colours (the Appearance page of the panel draws `html.am-flat` on this page) : a gradient of the canvas is its
 * first colour at every stop, and a coloured glow is gone, as the panel's flat pass does to its stylesheets.
 */
let FLAT = document.documentElement.classList.contains('am-flat');
const nativeLinearGradient = CanvasRenderingContext2D.prototype.createLinearGradient;
CanvasRenderingContext2D.prototype.createLinearGradient = function (...args) {
    const gradient = nativeLinearGradient.apply(this, args);
    if (!FLAT) return gradient;
    const add = gradient.addColorStop.bind(gradient);
    let first = null;
    gradient.addColorStop = (offset, colour) => {
        if (first === null) first = colour;
        add(offset, first);
    };
    return gradient;
};

const S = {
    // Raw data
    rawData: [],

    // Diagram nodes
    tables: {}, // key -> TableNode
    databases: {}, // dbKey -> { key, inst, name, tables:[key] }
    instances: {}, // instName -> { name, databases:[dbKey] }
    relations: [], // RelNode[]

    // Camera
    panX: 0,
    panY: 0,
    zoom: 1,

    // Viewport
    vw: 0,
    vh: 0,

    // Interaction
    selected: null, // table key
    hovTable: null,
    hovRow: -1,
    dragging: null, // DragState
    mouseDown: false,
    mouseStartX: 0,
    mouseStartY: 0,
    mouseMoved: false,
    mouseTarget: null,
    hovConn: null, // { rel, segIdx } — connector handle being hovered
    connDrag: null, // { rel, segIdx, isHoriz, startWx, startWy, origPts }

    // Animation
    raf: null,
    pulseT: 0,
    ripples: [], // {x,y,r,a}
    animating: false,

    // Performance caches
    _headerObsCache: null, // cached getHeaderObstacles() result
    _layoutVersion: 0, // bumped whenever table positions change
    _gradCache: new Map(), // key -> { version, isSel, isHov, grad }
    _lastPulse: -1, // last pulse value that triggered redraw
};

// ═══════════════════════════════════════════════════════════════════
// CANVAS / RESIZE
// ═══════════════════════════════════════════════════════════════════

function invalidateLayout() {
    S._layoutVersion++;
    S._headerObsCache = null;
    S._gradCache.clear();
}

function resize() {
    const dpr = window.devicePixelRatio || 1;
    const toolbarH = 40;
    S.vw = window.innerWidth;
    S.vh = window.innerHeight - toolbarH;
    canvas.style.width = S.vw + 'px';
    canvas.style.height = S.vh + 'px';
    canvas.width = S.vw * dpr;
    canvas.height = S.vh * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    scheduleRender();
}

window.addEventListener('resize', resize);

// ═══════════════════════════════════════════════════════════════════
// DATA PARSING
// ═══════════════════════════════════════════════════════════════════

function parseData(raw) {
    S.rawData = raw;
    S.tables = {};
    S.databases = {};
    S.instances = {};
    S.relations = [];

    // Build table nodes
    raw.forEach(entity => {
        const inst = entity.instanceName || 'default';
        const db = entity.databaseName || 'default';
        const coll = entity.collectionName;
        const key = `${inst}\x00${db}\x00${coll}`;
        const pk = entity.calculated?.primaryKey || null;

        const columns = buildColumns(entity.properties || {}, pk);

        S.tables[key] = {
            key,
            inst,
            db,
            coll,
            columns,
            pk,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        };

        if (!S.instances[inst]) {
            S.instances[inst] = {
                name: inst,
                databases: [],
            };
        }
        const dbKey = `${inst}\x00${db}`;
        if (!S.databases[dbKey]) {
            S.databases[dbKey] = {
                key: dbKey,
                inst,
                name: db,
                tables: [],
            };
            S.instances[inst].databases.push(dbKey);
        }
        if (!S.databases[dbKey].tables.includes(key)) {
            S.databases[dbKey].tables.push(key);
        }
    });

    // Build relations
    let relIdx = 0;
    raw.forEach(entity => {
        const inst = entity.instanceName || 'default';
        const db = entity.databaseName || 'default';
        const coll = entity.collectionName;
        const fromKey = `${inst}\x00${db}\x00${coll}`;

        function collectRelations(propMap, prefix) {
            Object.entries(propMap).forEach(([colName, propRaw]) => {
                const fullName = prefix ? prefix + '.' + colName : colName;
                // Unwrap array
                if (Array.isArray(propRaw)) propRaw = propRaw[0] ?? {};
                if (typeof propRaw !== 'object' || !propRaw) return;
                // Recurse into nested objects (no __type, no collection)
                if (!propRaw.__type && !propRaw.collection && !propRaw.table && !propRaw.instance && !propRaw.isVirtualField) {
                    collectRelations(propRaw, fullName);
                    return;
                }
                const targetColl = propRaw.collection || propRaw.table;
                if (!targetColl) return;
                const tInst = propRaw.instance || inst;
                const tDb = propRaw.database || db;
                const toKey = `${tInst}\x00${tDb}\x00${targetColl}`;
                if (!S.tables[toKey]) return;
                const toTable = S.tables[toKey];
                S.relations.push({
                    fromTable: fromKey,
                    fromCol: fullName,
                    toTable: toKey,
                    // The column the property names (a sku, a code...), else the primary key of the target
                    toCol: propRaw.column || (propRaw.isVirtualField && propRaw.t_columnVirtualLinker) || toTable.pk || '_id',
                    // Read from the palette of the moment : a theme switch after the load recolours the relations
                    get color() { return C.rels[this.idx % C.rels.length]; },
                    idx: relIdx,
                });
                relIdx++;
            });
        }
        collectRelations(entity.properties || {}, '');
    });

    computeTableSizes();
    autoArrange();
}

function buildColumns(props, pk, prefix, depth) {
    prefix = prefix || '';
    depth = depth || 0;
    const cols = [];

    Object.entries(props).forEach(([name, raw]) => {
        const fullName = prefix ? prefix + '.' + name : name;

        // ── Array: unwrap single-element array to get the item descriptor ──
        let isArray = false;
        if (Array.isArray(raw)) {
            isArray = true;
            raw = raw[0] ?? {};
        }

        // ── Shorthand string type ─────────────────────────────────────────
        if (typeof raw === 'string') {
            cols.push({
                name: fullName,
                depth,
                type: raw,
                isArray,
                isPK: fullName === pk,
                isFK: false,
                isVirtual: false,
                isAutoIncDB: false,
                isAutoIncAM: false,
                validations: {},
                conversions: {},
                targetInst: null,
                targetDb: null,
                targetColl: null,
                targetCol: null,
            });
            return;
        }

        const p = raw || {};

        // ── Nested object (no __type and not a leaf) ──────────────────────
        if (!p.__type && !p.collection && !p.table && !p.instance && !p.isVirtualField) {
            // Group header row
            cols.push({
                name: fullName,
                depth,
                type: 'object',
                isArray,
                isPK: false,
                isFK: false,
                isVirtual: false,
                isAutoIncDB: false,
                isAutoIncAM: false,
                isGroupHeader: true,
                validations: {},
                conversions: {},
                targetInst: null,
                targetDb: null,
                targetColl: null,
                targetCol: null,
            });
            // Recurse into children
            cols.push(...buildColumns(p, pk, fullName, depth + 1));
            return;
        }

        // ── Leaf property ─────────────────────────────────────────────────
        const targetColl = p.collection || p.table || null;
        cols.push({
            name: fullName,
            depth,
            type: p.__type || 'object',
            isArray,
            isPK: fullName === pk || !!p.isPrimaryKey,
            isFK: !!targetColl && !p.isVirtualField,
            isVirtual: !!p.isVirtualField,
            isAutoIncDB: !!p.isAutoIncrementByDB,
            isAutoIncAM: !!p.isAutoIncrementByAM,
            validations: p.validations || {},
            conversions: p.conversions || {},
            targetInst: p.instance || null,
            targetDb: p.database || null,
            targetColl,
            targetCol: p.column || null,
        });
    });

    return cols;
}

// ═══════════════════════════════════════════════════════════════════
// LAYOUT
// ═══════════════════════════════════════════════════════════════════

function computeTableSizes() {
    // Measure column text widths with an offscreen approach
    ctx.save();
    Object.values(S.tables).forEach(t => {
        ctx.font = 'bold 13px "JetBrains Mono", monospace';
        let maxW = ctx.measureText(t.coll).width + 64;

        ctx.font = '11px "JetBrains Mono", monospace';
        t.columns.forEach(col => {
            const indent = (col.depth || 0) * 10;
            const leafName = col.name.includes('.') ? col.name.split('.').pop() : col.name;
            const displayName = col.isGroupHeader ? leafName + (col.isArray ? ' []' : ' {}') : leafName + (col.isArray ? ' []' : '');
            const typeStr = col.isGroupHeader ? '' : (col.type || '');
            const nameW = ctx.measureText(displayName).width + indent;
            const typeW = typeStr ? ctx.measureText(typeStr).width + 14 : 0; // badge width
            // Extra space for icons (each ~13px)
            const iconW = col.isGroupHeader ? 0 : countIcons(col) * 13;
            const rowW = nameW + typeW + iconW + 36;
            if (rowW > maxW) maxW = rowW;
        });

        t.w = Math.max(L.TABLE_MIN_W, Math.min(L.TABLE_MAX_W, Math.ceil(maxW)));
        t.h = L.TABLE_HDR_H + t.columns.length * L.TABLE_ROW_H + L.TABLE_FOOT_PAD;
    });
    ctx.restore();
}

function countIcons(col) {
    const v = col.validations; const c = col.conversions;
    let n = 1; // type badge always
    if (col.isVirtual) n++;
    if (v.required) n++;
    if (v.unique) n++;
    if (v.email) n++;
    if (v.enum) n++;
    if (c.encryption) n++;
    if (c.hashing) n++;
    if (c.defaults?.defaultFun || c.defaults?.defaultValue) n++;
    return n;
}

function autoArrange() {
    // Connection-aware hierarchical layout:
    // Within each database, tables are arranged in topological levels
    // (FK source tables on left, FK target tables on right).
    // Each level becomes a column; up to MAX_PER_COL tables per sub-column.
    const MAX_PER_COL = 3;
    const TABLE_GAP_X = 180; // wide enough to fit connector labels between columns
    const TABLE_GAP_Y = L.DB_GAP_Y;

    // Each instance is laid out on its own from x = 0, then the instances are placed in rows (placeInstances)
    const instOffsetX = 0;

    Object.values(S.instances).forEach(inst => {
        let dbOffsetY = L.INST_HDR_H + L.INST_PAD_Y;
        let maxInstW = 0;

        inst.databases.forEach(dbKey => {
            const db = S.databases[dbKey];
            const tableKeys = db.tables;

            // Assign topological levels based on FK connections within this database
            const levels = computeTableLevels(tableKeys);
            const maxLevel = tableKeys.length > 0
                ? Math.max(...tableKeys.map(k => levels[k] ?? 0))
                : 0;

            // Group tables by their topological level
            const byLevel = Array.from({ length: maxLevel + 1 }, () => []);
            tableKeys.forEach(k => byLevel[levels[k] ?? 0].push(k));

            const dbOriginX = instOffsetX + L.INST_PAD_X + L.DB_PAD_X;
            const dbOriginY = dbOffsetY + L.INST_PAD_Y + L.DB_HDR_H + L.DB_PAD_Y;

            let colX = dbOriginX;
            let totalDbH = 0;

            byLevel.forEach(tablesInLevel => {
                if (tablesInLevel.length === 0) return;

                // Split into sub-columns if too many tables at this level
                for (let i = 0; i < tablesInLevel.length; i += MAX_PER_COL) {
                    const chunk = tablesInLevel.slice(i, i + MAX_PER_COL);
                    let colY = dbOriginY;
                    let maxColW = 0;

                    chunk.forEach(k => {
                        const t = S.tables[k];
                        t.x = colX;
                        t.y = colY;
                        colY += t.h + TABLE_GAP_Y;
                        maxColW = Math.max(maxColW, t.w);
                    });

                    totalDbH = Math.max(totalDbH, colY - dbOriginY - TABLE_GAP_Y);
                    colX += maxColW + TABLE_GAP_X;
                }
            });

            const totalDbW = colX - dbOriginX - TABLE_GAP_X;
            db._layoutW = Math.max(totalDbW, L.TABLE_MIN_W) + L.DB_PAD_X * 2;
            db._layoutH = totalDbH + L.DB_HDR_H + L.DB_PAD_Y * 2;

            maxInstW = Math.max(maxInstW, db._layoutW);
            dbOffsetY += db._layoutH + TABLE_GAP_Y;
        });
    });

    placeInstances();
    centerView();
}

/**
 * Places the instance boxes in rows : as many rows as make the whole diagram fit the screen best (one row for two
 * instances on a wide screen, two or three rows for six). The tables of an instance move with its box.
 */
function placeInstances() {
    const names = Object.keys(S.instances).filter(name => S.instances[name].databases.some(k => S.databases[k].tables.length));
    if (!names.length) return;
    const boxes = names.map(name => ({ name, ...instBounds(name) }));
    const vw = S.vw > 0 ? S.vw : 1600;
    const vh = S.vh > 0 ? S.vh : 900;

    // The rows a width gives, greedily, and the size of the whole
    const rowsFor = maxW => {
        const placed = [];
        let x = 0; let y = 0; let rowH = 0; let width = 0;
        boxes.forEach(b => {
            if (x > 0 && x + b.w > maxW) { x = 0; y += rowH + L.INST_GAP; rowH = 0; }
            placed.push({ b, x, y });
            width = Math.max(width, x + b.w);
            x += b.w + L.INST_GAP;
            rowH = Math.max(rowH, b.h);
        });
        return { placed, width, height: y + rowH };
    };
    // Every width that ends a row after one more box is a candidate : the one with the largest zoom wins
    let best = null;
    let sum = 0;
    boxes.forEach(b => {
        sum += b.w + (sum > 0 ? L.INST_GAP : 0);
        const layout = rowsFor(sum);
        const zoom = Math.min(vw / layout.width, vh / layout.height);
        if (!best || zoom > best.zoom) best = { ...layout, zoom };
    });

    best.placed.forEach(({ b, x, y }) => {
        const dx = x - b.x;
        const dy = y - b.y;
        S.instances[b.name].databases.forEach(dbKey => {
            S.databases[dbKey].tables.forEach(k => {
                S.tables[k].x += dx;
                S.tables[k].y += dy;
            });
        });
    });
}

/**
 * Compute topological levels for a set of table keys using Kahn's algorithm.
 * FK source tables (tables that reference others) get lower levels (placed left).
 * FK target tables (referenced by others) get higher levels (placed right).
 */
function computeTableLevels(tableKeys) {
    if (!tableKeys || tableKeys.length === 0) return {};

    const tableSet = new Set(tableKeys);
    const outAdj = {}; // k -> list of tables k points to (FK targets)
    const inDeg = {}; // k -> count of incoming FK references

    tableKeys.forEach(k => { outAdj[k] = []; inDeg[k] = 0; });

    S.relations.forEach(rel => {
        if (rel.fromTable === rel.toTable) return; // skip self-references
        if (!tableSet.has(rel.fromTable) || !tableSet.has(rel.toTable)) return;
        if (!outAdj[rel.fromTable].includes(rel.toTable)) {
            outAdj[rel.fromTable].push(rel.toTable);
            inDeg[rel.toTable]++;
        }
    });

    // Kahn's BFS with longest-path level assignment
    const levels = {};
    tableKeys.forEach(k => { levels[k] = 0; });

    const inDegCopy = { ...inDeg };
    const queue = tableKeys.filter(k => inDegCopy[k] === 0);
    let head = 0;

    while (head < queue.length) {
        const k = queue[head++];
        outAdj[k].forEach(next => {
            levels[next] = Math.max(levels[next], levels[k] + 1);
            inDegCopy[next]--;
            if (inDegCopy[next] === 0) queue.push(next);
        });
    }

    // Tables in cycles (never dequeued) remain at level 0 — acceptable fallback
    return levels;
}

/** Compute bounding box of tables in a DB (world coords). */
function dbBounds(dbKey) {
    const db = S.databases[dbKey];
    let minX = Infinity; let minY = Infinity; let maxX = -Infinity; let maxY = -Infinity;
    db.tables.forEach(k => {
        const t = S.tables[k];
        minX = Math.min(minX, t.x);
        minY = Math.min(minY, t.y);
        maxX = Math.max(maxX, t.x + t.w);
        maxY = Math.max(maxY, t.y + t.h);
    });
    return {
        x: minX - L.DB_PAD_X,
        y: minY - L.DB_HDR_H - L.DB_PAD_Y,
        w: maxX - minX + L.DB_PAD_X * 2,
        h: maxY - minY + L.DB_HDR_H + L.DB_PAD_Y * 2,
    };
}

/** Compute bounding box of databases in an instance (world coords). */
function instBounds(instName) {
    const inst = S.instances[instName];
    let minX = Infinity; let minY = Infinity; let maxX = -Infinity; let maxY = -Infinity;
    inst.databases.forEach(dbKey => {
        const b = dbBounds(dbKey);
        minX = Math.min(minX, b.x);
        minY = Math.min(minY, b.y);
        maxX = Math.max(maxX, b.x + b.w);
        maxY = Math.max(maxY, b.y + b.h);
    });
    return {
        x: minX - L.INST_PAD_X,
        y: minY - L.INST_HDR_H - L.INST_PAD_Y,
        w: maxX - minX + L.INST_PAD_X * 2,
        h: maxY - minY + L.INST_HDR_H + L.INST_PAD_Y * 2,
    };
}

function centerView() {
    if (!Object.keys(S.instances).length) return;
    let minX = Infinity; let minY = Infinity; let maxX = -Infinity; let maxY = -Infinity;
    Object.keys(S.instances).forEach(name => {
        const b = instBounds(name);
        minX = Math.min(minX, b.x);
        minY = Math.min(minY, b.y);
        maxX = Math.max(maxX, b.x + b.w);
        maxY = Math.max(maxY, b.y + b.h);
    });
    const totalW = maxX - minX;
    const totalH = maxY - minY;
    const padding = 24;
    S.zoom = Math.max(0.1, Math.min(
        (S.vw - padding * 2) / totalW,
        (S.vh - padding * 2) / totalH,
    ));
    S.panX = (S.vw - totalW * S.zoom) / 2 - minX * S.zoom;
    S.panY = (S.vh - totalH * S.zoom) / 2 - minY * S.zoom;
    updateZoomLabel();
}

// ═══════════════════════════════════════════════════════════════════
// RENDER LOOP
// ═══════════════════════════════════════════════════════════════════

function scheduleRender() {
    if (!S.animating) requestAnimationFrame(renderFrame);
}

function startAnimation() {
    if (S.animating) return;
    S.animating = true;
    requestAnimationFrame(renderFrame);
}

function renderFrame(ts) {
    S.pulseT = (ts || 0) / 1000;

    // Throttle pulse redraws — only redraw when pulse visually changed (>0.5% delta)
    const pulse = Math.sin(S.pulseT * 2.5) * 0.5 + 0.5;
    const needAnim = S.ripples.length > 0 || S.selected;
    if (needAnim && Math.abs(pulse - S._lastPulse) < 0.005 && !S.ripples.length) {
        requestAnimationFrame(renderFrame);
        return;
    }
    S._lastPulse = pulse;

    render();

    if (needAnim) {
        requestAnimationFrame(renderFrame);
    } else {
        S.animating = false;
    }
}

// Convert screen rect to world coords for culling
function screenToWorldRect() {
    const x = -S.panX / S.zoom;
    const y = -S.panY / S.zoom;
    const w = S.vw / S.zoom;
    const h = S.vh / S.zoom;
    return {
        x,
        y,
        w,
        h,
    };
}

function isRectVisible(rx, ry, rw, rh, vp) {
    return rx < vp.x + vp.w && rx + rw > vp.x
           && ry < vp.y + vp.h && ry + rh > vp.y;
}

function render() {
    ctx.clearRect(0, 0, S.vw, S.vh);

    // Background
    ctx.fillStyle = C.bg;
    ctx.fillRect(0, 0, S.vw, S.vh);

    drawGrid();

    ctx.save();
    ctx.translate(S.panX, S.panY);
    ctx.scale(S.zoom, S.zoom);

    const vp = screenToWorldRect();

    // Layer order: instances → databases → tables → relations → ripples
    Object.keys(S.instances).forEach(name => {
        const b = instBounds(name);
        if (isRectVisible(b.x, b.y, b.w, b.h, vp)) drawInstanceBox(name);
    });
    Object.keys(S.databases).forEach(key => {
        const b = dbBounds(key);
        if (isRectVisible(b.x, b.y, b.w, b.h, vp)) drawDatabaseBox(key);
    });
    Object.values(S.tables).forEach(t => {
        if (isRectVisible(t.x, t.y, t.w, t.h, vp)) drawTable(t);
    });
    drawRelations(vp);
    drawRipples();

    ctx.restore();
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: GRID
// ═══════════════════════════════════════════════════════════════════

function drawGrid() {
    const gs = L.GRID_SIZE * S.zoom;
    const offX = ((S.panX % gs) + gs) % gs;
    const offY = ((S.panY % gs) + gs) % gs;

    ctx.save();
    ctx.strokeStyle = C.grid;
    ctx.lineWidth = 0.5;
    ctx.beginPath();
    for (let x = offX; x < S.vw; x += gs) { ctx.moveTo(x, 0); ctx.lineTo(x, S.vh); }
    for (let y = offY; y < S.vh; y += gs) { ctx.moveTo(0, y); ctx.lineTo(S.vw, y); }
    ctx.stroke();

    // Dot at each intersection — single batched path
    ctx.fillStyle = C.gridDot;
    ctx.beginPath();
    for (let x = offX; x < S.vw; x += gs) {
        for (let y = offY; y < S.vh; y += gs) {
            ctx.moveTo(x + 0.7, y);
            ctx.arc(x, y, 0.7, 0, Math.PI * 2);
        }
    }
    ctx.fill();
    ctx.restore();
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: INSTANCE BOX
// ═══════════════════════════════════════════════════════════════════

function drawInstanceBox(name) {
    const b = instBounds(name);
    const r = L.INST_R;

    ctx.save();

    ctx.shadowBlur = 0;

    // Fill
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, b.h, r); ctx.clip();
    ctx.fillStyle = C.instBg;
    ctx.fillRect(b.x, b.y, b.w, b.h);

    // Subtle noise pattern (simulated with tiny alpha rects — skip for perf, use CSS-style gradient instead)
    const bgGrad = ctx.createLinearGradient(b.x, b.y, b.x + b.w, b.y + b.h);
    bgGrad.addColorStop(0, cssRgba('--am-blue-47', 0.06));
    bgGrad.addColorStop(1, cssRgba('--am-cyan-43', 0.04));
    ctx.fillStyle = bgGrad;
    ctx.fillRect(b.x, b.y, b.w, b.h);

    ctx.restore();
    ctx.shadowBlur = 0;

    // Header band
    const hdrH = L.INST_HDR_H;
    ctx.save();
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, hdrH, [r, r, 0, 0]);
    ctx.clip();
    const hdrGrad = ctx.createLinearGradient(b.x, b.y, b.x + b.w, b.y);
    hdrGrad.addColorStop(0, C.instHeader1);
    hdrGrad.addColorStop(1, C.instHeader2);
    ctx.fillStyle = hdrGrad;
    ctx.fillRect(b.x, b.y, b.w, hdrH);
    // Shine strip
    ctx.fillStyle = cssRgba('--am-slate-100', 0.04);
    ctx.fillRect(b.x, b.y, b.w, 1);
    ctx.restore();

    // Border (drawn after header so it renders on top with no seam)
    ctx.strokeStyle = C.instBorder;
    ctx.lineWidth = 1;
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, b.h, r); ctx.stroke();

    // Server icon
    drawServerIcon(b.x + 14, b.y + 12, 28, 28);

    // Instance name
    ctx.fillStyle = C.instName;
    ctx.font = 'bold 14px "JetBrains Mono", monospace';
    ctx.textBaseline = 'middle';
    ctx.fillText(name.toUpperCase(), b.x + 50, b.y + hdrH / 2);

    // Instance badge
    ctx.font = '9px "JetBrains Mono", monospace';
    const label = 'INSTANCE';
    const lw = ctx.measureText(label).width + 14;
    ctx.fillStyle = C.instBadgeBg;
    roundRectFill(ctx, b.x + b.w - lw - 10, b.y + hdrH / 2 - 9, lw, 18, 9);
    ctx.fillStyle = C.instBadgeText;
    ctx.fillText(label, b.x + b.w - lw - 3, b.y + hdrH / 2);

    ctx.textBaseline = 'alphabetic';
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: DATABASE BOX
// ═══════════════════════════════════════════════════════════════════

function drawDatabaseBox(dbKey) {
    const b = dbBounds(dbKey);
    const db = S.databases[dbKey];
    const r = L.DB_R;

    ctx.save();
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, b.h, r); ctx.clip();
    ctx.fillStyle = C.dbBg;
    ctx.fillRect(b.x, b.y, b.w, b.h);
    ctx.restore();

    // Header
    const hdrH = L.DB_HDR_H;
    ctx.save();
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, hdrH, [r, r, 0, 0]);
    ctx.clip();
    const hdrGrad = ctx.createLinearGradient(b.x, b.y, b.x + b.w, b.y);
    hdrGrad.addColorStop(0, C.dbHeader1);
    hdrGrad.addColorStop(1, C.dbHeader2);
    ctx.fillStyle = hdrGrad;
    ctx.fillRect(b.x, b.y, b.w, hdrH);
    ctx.restore();

    // Border drawn after header so it sits on top with no seam
    ctx.strokeStyle = C.dbBorder;
    ctx.lineWidth = 1;
    ctx.beginPath(); roundRect(ctx, b.x, b.y, b.w, b.h, r); ctx.stroke();

    // DB icon
    drawDBIcon(b.x + 12, b.y + 8, 26, 26);

    // DB name
    ctx.fillStyle = C.dbName;
    ctx.font = 'bold 12px "JetBrains Mono", monospace';
    ctx.textBaseline = 'middle';
    ctx.fillText(db.name, b.x + 44, b.y + hdrH / 2);

    // DB label
    ctx.font = '9px "JetBrains Mono", monospace';
    ctx.fillStyle = C.textMuted;
    const dbLabel = 'DATABASE';
    ctx.fillText(dbLabel, b.x + b.w - ctx.measureText(dbLabel).width - 10, b.y + hdrH / 2);

    ctx.textBaseline = 'alphabetic';
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: TABLE
// ═══════════════════════════════════════════════════════════════════

function drawTable(t) {
    const { x, y, w, h, coll, columns, key } = t;
    const isSel = S.selected === key;
    const isHov = S.hovTable === key;
    const pulse = Math.sin(S.pulseT * 3) * 0.5 + 0.5;
    const r = L.TABLE_R;

    // Drop shadow (outside clipping)
    ctx.save();
    // Selected : a glow of the accent which breathes ; with flat colours the shadow of the others, which lifts it.
    const glows = isSel && !FLAT;
    ctx.shadowColor = glows ? ac(1, 0.4) : C.tableShadow;
    ctx.shadowBlur = glows ? 24 + pulse * 12 : 12;
    ctx.shadowOffsetY = 4;
    ctx.beginPath(); roundRect(ctx, x, y, w, h, r);
    ctx.fillStyle = 'transparent'; ctx.fill();
    ctx.restore();

    // ── All fills share one clip so the border is never covered ───────
    ctx.save();
    ctx.beginPath(); roundRect(ctx, x, y, w, h, r); ctx.clip();

    // Background
    ctx.fillStyle = isSel ? C.tableBgSel : isHov ? C.tableBgHov : C.tableBg;
    ctx.fillRect(x, y, w, h);

    // Gradients: cached per table key; recreate only when position/state/zoom/theme changes
    const gradCacheKey = key;
    let gc = S._gradCache.get(gradCacheKey);
    const gcState = `${x},${y},${w},${h},${isSel ? 1 : 0},${S._layoutVersion},${C === LIGHT_C ? 1 : 0}`;
    if (!gc || gc.state !== gcState) {
        const bgOverlay = ctx.createLinearGradient(x, y, x, y + h);
        bgOverlay.addColorStop(0, cssRgba('--am-slate-100', 0.025));
        bgOverlay.addColorStop(1, cssRgba('--am-slate-00', 0));
        // Selected : the brand gradient of a primary button, diagonal (135deg) over the header. Others : the slate
        // base (vertical) under the brand tint (horizontal) of a card header.
        let hGrad;
        let hTint = null;
        if (isSel) {
            hGrad = ctx.createLinearGradient(x, y, x + w, y + L.TABLE_HDR_H);
            for (const [at, colour] of C.tableHeaderSel) hGrad.addColorStop(at, colour);
        } else {
            hGrad = ctx.createLinearGradient(x, y, x, y + L.TABLE_HDR_H);
            hGrad.addColorStop(0, C.tableHeader1);
            hGrad.addColorStop(1, C.tableHeader2);
            hTint = ctx.createLinearGradient(x, y, x + w, y);
            for (const [at, colour] of C.tableHeaderTint) hTint.addColorStop(at, colour);
        }
        const accentGrad = ctx.createLinearGradient(x, y, x + w, y);
        accentGrad.addColorStop(0, isSel ? C.tableAccentSel : C.tableAccent);
        accentGrad.addColorStop(1, isSel ? C.tableAccentSel2 : ac(0.63));
        gc = {
            state: gcState,
            bgOverlay,
            hGrad,
            hTint,
            accentGrad,
        };
        S._gradCache.set(gradCacheKey, gc);
    }

    ctx.fillStyle = gc.bgOverlay;
    ctx.fillRect(x, y, w, h);

    // Header gradient
    ctx.fillStyle = gc.hGrad;
    ctx.fillRect(x, y, w, L.TABLE_HDR_H);
    if (gc.hTint) {
        ctx.fillStyle = gc.hTint;
        ctx.fillRect(x, y, w, L.TABLE_HDR_H);
    }

    // Top accent bar
    ctx.fillStyle = gc.accentGrad;
    ctx.fillRect(x, y, w, 2);

    ctx.restore(); // end shared clip

    // Table name
    ctx.fillStyle = isSel ? C.tableNameSel : C.tableName;
    ctx.font = 'bold 13px "JetBrains Mono", monospace';
    ctx.textBaseline = 'middle';
    ctx.fillText(coll, x + L.TABLE_PAD_X, y + L.TABLE_HDR_H / 2 + 1);

    // Column count chip
    const badge = String(columns.length);
    ctx.font = '10px "JetBrains Mono", monospace';
    const badgeW = ctx.measureText(badge).width + 10;
    const bx = x + w - badgeW - 8;
    const by = y + L.TABLE_HDR_H / 2 - 9;
    ctx.fillStyle = isSel ? C.chipBgSel : C.chipBg;
    roundRectFill(ctx, bx, by, badgeW, 18, 9);
    ctx.fillStyle = isSel ? C.chipTextSel : C.chipText;
    ctx.fillText(badge, bx + 5, by + 9);
    ctx.textBaseline = 'alphabetic';

    // Header / body divider
    ctx.strokeStyle = C.tableHdrLine;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x + 1, y + L.TABLE_HDR_H);
    ctx.lineTo(x + w - 1, y + L.TABLE_HDR_H);
    ctx.stroke();

    // Columns
    columns.forEach((col, i) => drawColumn(t, col, i));

    // Border drawn LAST — always on top of all fills, uniform width everywhere
    const bAlpha = isSel ? (0.6 + 0.4 * pulse) : isHov ? 0.4 : 1;
    ctx.strokeStyle = isSel
        ? ac(1.44, bAlpha)
        : isHov ? C.tableBorderHov : C.tableBorder;
    ctx.lineWidth = isSel ? 2 : 1;
    ctx.beginPath(); roundRect(ctx, x, y, w, h, r); ctx.stroke();
}

function drawColumn(t, col, i) {
    const { x, y, w, key } = t;
    const cy = y + L.TABLE_HDR_H + L.TABLE_FOOT_PAD / 2 + i * L.TABLE_ROW_H;
    const ch = L.TABLE_ROW_H;
    const isHov = S.hovTable === key && S.hovRow === i;
    const isSel = S.selected === key;

    // Row background tint
    if (col.isGroupHeader) {
        ctx.fillStyle = cssRgba('--am-slate-58b', 0.05);
        ctx.fillRect(x + 1, cy, w - 2, ch);
    } else if (col.isVirtual) {
        ctx.fillStyle = cssRgba('--am-amber-52', 0.07);
        ctx.fillRect(x + 1, cy, w - 2, ch);
    }

    // Row hover highlight
    if (isHov) {
        ctx.fillStyle = cssRgba('--am-blue-68', 0.07);
        ctx.fillRect(x + 1, cy, w - 2, ch);
    }

    // Left indicator bar (PK/FK/Virtual) — not for group headers
    if (col.isGroupHeader) {
        // draw subtle left indent line for visual grouping
        ctx.fillStyle = cssRgba('--am-slate-58b', 0.2);
        ctx.fillRect(x + 1, cy + 2, 2, ch - 4);
    } else if (col.isPK) {
        ctx.fillStyle = C.pk;
        ctx.fillRect(x + 1, cy + 5, 3, ch - 10);
    } else if (col.isVirtual) {
        ctx.fillStyle = C.virtual;
        ctx.fillRect(x + 1, cy + 5, 3, ch - 10);
    } else if (col.isFK) {
        ctx.fillStyle = C.fk;
        ctx.fillRect(x + 1, cy + 5, 3, ch - 10);
    }

    // Column name — show only the leaf segment, indented by depth
    const indent = (col.depth || 0) * 10;
    const leafName = col.name.includes('.') ? col.name.split('.').pop() : col.name;
    const displayName = col.isGroupHeader ? leafName + (col.isArray ? ' []' : ' {}') : leafName + (col.isArray ? ' []' : '');

    ctx.font = col.isPK
        ? 'bold 11px "JetBrains Mono", monospace'
        : col.isGroupHeader
            ? 'bold 10px "JetBrains Mono", monospace'
            : '11px "JetBrains Mono", monospace';
    ctx.textBaseline = 'middle';

    if (col.isGroupHeader) ctx.fillStyle = C.textMuted;
    else if (col.isVirtual) ctx.fillStyle = C.virtual;
    else if (col.isFK) ctx.fillStyle = C.fk;
    else if (col.isPK) ctx.fillStyle = C.pk;
    else ctx.fillStyle = C.text;

    ctx.fillText(displayName, x + L.TABLE_PAD_X + 2 + indent, cy + ch / 2);
    ctx.textBaseline = 'alphabetic';

    // Right-side icons/badges (right → left)
    let iconX = x + w - 6;

    // Group headers get no badges/icons
    if (col.isGroupHeader) return;

    // Type badge
    const typeColor = C.types[col.type] || C.typeOther;
    const typeStr = col.type || '?';
    ctx.font = '9px "JetBrains Mono", monospace';
    const typeW = ctx.measureText(typeStr).width + 10;
    iconX -= typeW;
    roundRectFill(ctx, iconX, cy + (ch - 16) / 2, typeW, 16, 8, typeColor + '22');
    ctx.strokeStyle = typeColor + '55';
    ctx.lineWidth = 0.8;
    ctx.beginPath(); roundRect(ctx, iconX, cy + (ch - 16) / 2, typeW, 16, 8); ctx.stroke();
    ctx.fillStyle = typeColor;
    ctx.textBaseline = 'middle';
    ctx.fillText(typeStr, iconX + 5, cy + ch / 2);
    ctx.textBaseline = 'alphabetic';
    iconX -= 4;

    // Validation icons
    const v = col.validations;
    const cv = col.conversions;

    if (col.isVirtual) {
        iconX -= 14;
        ctx.fillStyle = C.marks.virtual;
        ctx.font = 'bold 9px "JetBrains Mono", monospace';
        ctx.textBaseline = 'middle';
        ctx.fillText('V', iconX + 2, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
    if (v.required) {
        iconX -= 12;
        // Red required dot
        ctx.fillStyle = C.required;
        ctx.beginPath(); ctx.arc(iconX + 5, cy + ch / 2, 3.5, 0, Math.PI * 2); ctx.fill();
    }
    if (v.unique) {
        iconX -= 14;
        drawUniqueIcon(iconX, cy + (ch - 12) / 2, 12, 12);
    }
    if (v.email) {
        iconX -= 14;
        ctx.fillStyle = C.marks.email;
        ctx.font = 'bold 10px sans-serif';
        ctx.textBaseline = 'middle';
        ctx.fillText('@', iconX + 1, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
    if (v.enum) {
        iconX -= 14;
        ctx.fillStyle = C.marks.enum;
        ctx.font = '10px sans-serif';
        ctx.textBaseline = 'middle';
        ctx.fillText('≡', iconX + 1, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
    if (cv.encryption) {
        iconX -= 14;
        drawLockIcon(iconX, cy + (ch - 12) / 2, 10, 12);
    }
    if (cv.hashing) {
        iconX -= 14;
        ctx.fillStyle = C.marks.hash;
        ctx.font = 'bold 10px "JetBrains Mono", monospace';
        ctx.textBaseline = 'middle';
        ctx.fillText('#', iconX + 2, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
    if (cv.defaults?.defaultFun || cv.defaults?.defaultValue) {
        iconX -= 14;
        ctx.fillStyle = C.marks.def;
        ctx.font = 'bold 9px "JetBrains Mono", monospace';
        ctx.textBaseline = 'middle';
        ctx.fillText('D', iconX + 2, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
    if (col.isAutoIncDB || col.isAutoIncAM) {
        iconX -= 14;
        ctx.fillStyle = C.marks.autoInc;
        ctx.font = '9px "JetBrains Mono", monospace';
        ctx.textBaseline = 'middle';
        ctx.fillText('AI', iconX, cy + ch / 2);
        ctx.textBaseline = 'alphabetic';
    }
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: RELATIONS
// ═══════════════════════════════════════════════════════════════════

/**
 * Return bounding rects for every DB-box header and instance-box header.
 * These are visually solid bars that connector lines must not pass through.
 */
function getHeaderObstacles() {
    if (S._headerObsCache) return S._headerObsCache;
    const rects = [];
    Object.keys(S.databases).forEach(dbKey => {
        const b = dbBounds(dbKey);
        rects.push({
            x: b.x,
            y: b.y,
            w: b.w,
            h: L.DB_HDR_H,
        });
    });
    Object.keys(S.instances).forEach(name => {
        const b = instBounds(name);
        rects.push({
            x: b.x,
            y: b.y,
            w: b.w,
            h: L.INST_HDR_H,
        });
    });
    S._headerObsCache = rects;
    return rects;
}

/**
 * Find the best point along a waypoint path to place a connector label.
 *
 * Strategy (three-pass):
 *  Pass 1 — scan every segment at SCAN_STEP intervals; find the longest
 *            contiguous run of positions that are clear of tables, headers,
 *            AND all previously placed labels.  Place label at run centre.
 *  Pass 2 — same scan but ignore placed-label collisions (find a position
 *            clear of tables/headers only).  Guarantees no table overlap.
 *  Pass 3 — absolute fallback: centre of the longest non-stub segment.
 *
 * @param {Array}  wpts       - waypoints
 * @param {number} halfLW     - half the width of the label pill
 * @param {Array}  avoidBoxes - bounding boxes of already-placed labels
 */
function findLabelPos(wpts, halfLW = 80, avoidBoxes = []) {
    const PILL_H = 26; // pill height + padding (18+8)
    const STEP = 10; // sample every 10px along each segment
    const MIN_SEG = RT.STUB * 1.5; // skip stub-length segments
    const headerObs = getHeaderObstacles();
    const tables = Object.values(S.tables);

    function hitsTable(mx, my) {
        return tables.some(t =>
            mx + halfLW > t.x && mx - halfLW < t.x + t.w
            && my > t.y - 12 && my < t.y + t.h + 12);
    }
    function hitsHeader(mx, my) {
        return headerObs.some(r =>
            mx + halfLW > r.x && mx - halfLW < r.x + r.w
            && my > r.y - 8 && my < r.y + r.h + 8);
    }
    function hitsLabel(mx, my) {
        return avoidBoxes.some(b =>
            mx + halfLW > b.x && mx - halfLW < b.x + b.w
            && my + PILL_H / 2 > b.y && my - PILL_H / 2 < b.y + b.h);
    }

    /**
     * Scan all segments, collect every sample point that passes `okFn`.
     * Track the longest contiguous run within each segment; return the
     * centre of the globally longest run.
     */
    function scanPath(okFn) {
        let bestRun = 0;
        let bestMid = null;

        for (let i = 0; i < wpts.length - 1; i++) {
            const a = wpts[i]; const b = wpts[i + 1];
            const segLen = Math.hypot(b.x - a.x, b.y - a.y);
            if (segLen < MIN_SEG) continue;

            const steps = Math.max(2, Math.ceil(segLen / STEP));
            let runStart = -1;
            let runLen = 0;

            for (let s = 0; s <= steps; s++) {
                const t = s / steps;
                const mx = a.x + (b.x - a.x) * t;
                const my = a.y + (b.y - a.y) * t;

                if (okFn(mx, my)) {
                    if (runStart < 0) runStart = s;
                    runLen++;
                } else {
                    if (runLen > bestRun) {
                        bestRun = runLen;
                        const midT = (runStart + runLen / 2) / steps;
                        bestMid = {
                            x: a.x + (b.x - a.x) * midT,
                            y: a.y + (b.y - a.y) * midT,
                        };
                    }
                    runStart = -1;
                    runLen = 0;
                }
            }
            // flush trailing run
            if (runLen > bestRun) {
                bestRun = runLen;
                const midT = (runStart + runLen / 2) / steps;
                bestMid = {
                    x: a.x + (b.x - a.x) * Math.min(1, midT),
                    y: a.y + (b.y - a.y) * Math.min(1, midT),
                };
            }
        }
        return bestMid;
    }

    // Pass 1: clear of tables, headers, AND existing labels
    const p1 = scanPath((mx, my) => !hitsTable(mx, my) && !hitsHeader(mx, my) && !hitsLabel(mx, my));
    if (p1) return p1;

    // Pass 2: clear of tables and headers only (label overlap accepted as last resort)
    const p2 = scanPath((mx, my) => !hitsTable(mx, my) && !hitsHeader(mx, my));
    if (p2) return p2;

    // Pass 3: absolute fallback — centre of the longest non-stub segment
    let fallback = wpts[Math.floor(wpts.length / 2)];
    let fallbackLen = -1;
    for (let i = 0; i < wpts.length - 1; i++) {
        const a = wpts[i]; const b = wpts[i + 1];
        const len = Math.hypot(b.x - a.x, b.y - a.y);
        if (len >= MIN_SEG && len > fallbackLen) {
            fallbackLen = len;
            fallback = {
                x: (a.x + b.x) / 2,
                y: (a.y + b.y) / 2,
            };
        }
    }
    return fallback;
}

// ── Parallel-line spread ──────────────────────────────────────────────

/**
 * After waypoints are computed, find groups of connectors whose middle
 * bypass segment runs co-linear (same Y for horizontal, same X for
 * vertical) within a small threshold and with overlapping extent.
 * Redistribute each group so the lines are evenly spaced LINE_GAP px apart.
 *
 * Only the MIDDLE segment of each path is shifted (index floor((n-1)/2)).
 * Because it is sandwiched between two orthogonal segments whose other
 * endpoints are the fixed table stubs, shifting its single axis maintains
 * full orthogonality everywhere.
 */
function spreadOverlappingLines() {
    const OVERLAP_D = 4; // lines ≤ 4 px apart are "co-linear"
    const LINE_GAP = 12; // desired gap between spread lines (px)
    const SAFE_MARGIN = RT.GAP + 6; // clearance from table/header edges when validating

    const rels = S.relations.filter(r => r._wpts && !r._pinWpts && r._wpts.length >= 6);
    if (rels.length < 2) return;

    // Obstacle lists used to validate spread positions
    const headerObs = getHeaderObstacles();
    const tableObs = Object.values(S.tables);

    /**
     * Resolve a candidate Y so it doesn't intersect any table or header whose
     * X-footprint overlaps [ax, bx].  Pushes to the nearest clear edge; iterates
     * to handle cascading cases (e.g. pushed below one obstacle into another).
     */
    function resolveY(rawY, ax, bx) {
        const xLo = Math.min(ax, bx) - 8;
        const xHi = Math.max(ax, bx) + 8;
        let y = rawY;
        for (let pass = 0; pass < 10; pass++) {
            let moved = false;
            for (const obs of [tableObs, headerObs]) {
                for (const r of obs) {
                    if (r.x >= xHi || r.x + r.w <= xLo) continue; // no X overlap
                    if (y > r.y - SAFE_MARGIN && y < r.y + r.h + SAFE_MARGIN) {
                        const above = r.y - SAFE_MARGIN;
                        const below = r.y + r.h + SAFE_MARGIN;
                        y = Math.abs(rawY - above) <= Math.abs(rawY - below) ? above : below;
                        moved = true;
                    }
                }
            }
            if (!moved) break;
        }
        return y;
    }

    /**
     * Same as resolveY but resolves X for vertical segments.
     */
    function resolveX(rawX, ay, by) {
        const yLo = Math.min(ay, by) - 8;
        const yHi = Math.max(ay, by) + 8;
        let x = rawX;
        for (let pass = 0; pass < 10; pass++) {
            let moved = false;
            for (const obs of [tableObs, headerObs]) {
                for (const r of obs) {
                    if (r.y >= yHi || r.y + r.h <= yLo) continue; // no Y overlap
                    if (x > r.x - SAFE_MARGIN && x < r.x + r.w + SAFE_MARGIN) {
                        const left = r.x - SAFE_MARGIN;
                        const right = r.x + r.w + SAFE_MARGIN;
                        x = Math.abs(rawX - left) <= Math.abs(rawX - right) ? left : right;
                        moved = true;
                    }
                }
            }
            if (!moved) break;
        }
        return x;
    }

    // Build middle-segment descriptor for each relation
    const segs = rels.map(rel => {
        const wpts = rel._wpts;
        const si = Math.floor((wpts.length - 1) / 2);
        const a = wpts[si];
        const b = wpts[si + 1];
        return {
            a,
            b,
            horiz: Math.abs(a.y - b.y) < 1,
            vert: Math.abs(a.x - b.x) < 1,
        };
    });

    /**
     * Union-find grouping: two segments belong to the same group when
     * they are co-linear on `axisKey` (within OVERLAP_D) and their
     * ranges on `rangeKey` overlap.
     */
    function buildGroups(items, axisKey, rangeKey) {
        const parent = items.map((_, i) => i);
        function find(i) {
            return parent[i] === i ? i : (parent[i] = find(parent[i]));
        }
        for (let i = 0; i < items.length; i++) {
            for (let j = i + 1; j < items.length; j++) {
                const a = items[i]; const b = items[j];
                if (Math.abs(a.a[axisKey] - b.a[axisKey]) >= OVERLAP_D) continue;
                const loA = Math.min(a.a[rangeKey], a.b[rangeKey]);
                const hiA = Math.max(a.a[rangeKey], a.b[rangeKey]);
                const loB = Math.min(b.a[rangeKey], b.b[rangeKey]);
                const hiB = Math.max(b.a[rangeKey], b.b[rangeKey]);
                if (loA < hiB && loB < hiA) parent[find(i)] = find(j); // ranges overlap
            }
        }
        const map = new Map();
        items.forEach((item, i) => {
            const root = find(i);
            if (!map.has(root)) map.set(root, []);
            map.get(root).push(item);
        });
        return [...map.values()].filter(g => g.length > 1);
    }

    // Spread horizontal co-linear groups: redistribute Y, then validate each position
    for (const group of buildGroups(segs.filter(s => s.horiz), 'y', 'x')) {
        const centerY = group.reduce((s, g) => s + g.a.y, 0) / group.length;
        group.forEach((seg, k) => {
            const rawY = centerY + (k - (group.length - 1) / 2) * LINE_GAP;
            const newY = resolveY(rawY, seg.a.x, seg.b.x);
            const dy = newY - seg.a.y;
            seg.a.y += dy;
            seg.b.y += dy;
        });
    }

    // Spread vertical co-linear groups: redistribute X, then validate each position
    for (const group of buildGroups(segs.filter(s => s.vert), 'x', 'y')) {
        const centerX = group.reduce((s, g) => s + g.a.x, 0) / group.length;
        group.forEach((seg, k) => {
            const rawX = centerX + (k - (group.length - 1) / 2) * LINE_GAP;
            const newX = resolveX(rawX, seg.a.y, seg.b.y);
            const dx = newX - seg.a.x;
            seg.a.x += dx;
            seg.b.x += dx;
        });
    }
}

// ── Connector hit-testing & drag utilities ────────────────────────────

/** Perpendicular distance from point (px,py) to segment (ax,ay)-(bx,by). */
function distToSeg(px, py, ax, ay, bx, by) {
    const dx = bx - ax; const dy = by - ay;
    const len2 = dx * dx + dy * dy;
    if (len2 < 0.0001) return Math.hypot(px - ax, py - ay);
    const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / len2));
    return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
}

/**
 * Returns {rel, segIdx} if (wx,wy) is near a draggable connector handle,
 * or null.  Only interior non-stub segments (indices 2 … n-4) qualify.
 */
function hitConnHandle(wx, wy) {
    const HIT_R = 10 / S.zoom;
    for (const rel of S.relations) {
        const wpts = rel._wpts;
        if (!wpts || wpts.length < 6) continue;
        for (let i = 2; i <= wpts.length - 4; i++) {
            const a = wpts[i]; const b = wpts[i + 1];
            if (Math.hypot(b.x - a.x, b.y - a.y) < 30) continue;
            const mx = (a.x + b.x) / 2; const my = (a.y + b.y) / 2;
            if (Math.hypot(wx - mx, wy - my) <= HIT_R) {
                return {
                    rel,
                    segIdx: i,
                };
            }
        }
    }
    return null;
}

/** Returns the relation whose line passes within ~6px of (wx,wy), or null. */
function hitConnSeg(wx, wy) {
    const HIT_D = 6 / S.zoom;
    for (const rel of S.relations) {
        const wpts = rel._wpts;
        if (!wpts) continue;
        for (let i = 0; i < wpts.length - 1; i++) {
            const a = wpts[i]; const b = wpts[i + 1];
            if (distToSeg(wx, wy, a.x, a.y, b.x, b.y) <= HIT_D) return rel;
        }
    }
    return null;
}

function drawRelations(vp) {
    const LABEL_PAD = 6; // extra clearance around label pills

    // Precompute once: DB/instance header bars are obstacles for every line
    const headerObs = getHeaderObstacles();

    // ── Pass 1: compute waypoints — only when layout changed ─────────────
    S.relations.forEach(rel => {
        rel._labelMid = null; // reset cached label position each frame
        const from = S.tables[rel.fromTable];
        const to = S.tables[rel.toTable];
        if (!from || !to || rel.fromTable === rel.toTable) { rel._wpts = null; return; }
        if (rel._pinWpts) { rel._wpts = rel._pinWpts; return; }
        // Only recompute if layout changed since last computation
        if (rel._wpts && rel._wptVersion === S._layoutVersion) return;
        const { p1, s1, p2, s2 } = connPoints(from, to, rel.fromCol, rel.toCol);
        rel._wpts = computeWaypoints(p1, s1, p2, s2, from.key, to.key, headerObs);
        rel._wptVersion = S._layoutVersion;
    });

    // ── Spread parallel lines that share the same bypass band ────────
    spreadOverlappingLines();

    // ── Collect label pill bboxes for active connectors (label pos only, no re-routing) ──
    ctx.font = '9px "JetBrains Mono", monospace';
    const labelBoxes = [];
    S.relations.forEach(rel => {
        if (!(S.selected === rel.fromTable || S.selected === rel.toTable)) return;
        if (!rel._wpts) return;
        const tw = ctx.measureText(`${rel.fromCol} → ${rel.toCol}`).width + 12;
        const mid = findLabelPos(rel._wpts, tw / 2, labelBoxes);
        rel._labelMid = mid;
        labelBoxes.push({
            x: mid.x - tw / 2 - LABEL_PAD,
            y: mid.y - 10 - LABEL_PAD,
            w: tw + LABEL_PAD * 2,
            h: 18 + LABEL_PAD * 2,
        });
    });

    // ── Draw: lines first, then all labels on top ─────────────────────
    // Cull relations whose both endpoints are off-screen (active ones always drawn)
    const visibleRels = vp
        ? S.relations.filter(rel => {
            const isActive = S.selected === rel.fromTable || S.selected === rel.toTable;
            if (isActive) return true;
            const from = S.tables[rel.fromTable];
            const to = S.tables[rel.toTable];
            if (!from || !to) return false;
            return isRectVisible(from.x, from.y, from.w, from.h, vp)
               || isRectVisible(to.x, to.y, to.w, to.h, vp);
        })
        : S.relations;
    visibleRels.forEach(rel => drawRelation(rel, false));
    visibleRels.forEach(rel => drawRelation(rel, true));
}

function drawRelation(rel, labelsOnly) {
    const from = S.tables[rel.fromTable];
    const to = S.tables[rel.toTable];
    if (!from || !to) return;

    const isActive = S.selected === rel.fromTable || S.selected === rel.toTable;
    const pulse = Math.sin(S.pulseT * 2.5) * 0.5 + 0.5;
    const lw = isActive ? (1.8 + pulse * 0.8) : 1.4;

    ctx.save();
    ctx.globalAlpha = isActive ? 1 : 0.22;

    // Self-referencing table: draw a side-loop without going through connPoints
    if (rel.fromTable === rel.toTable) {
        const p1 = {
            x: from.x + from.w,
            y: colRowY(from, rel.fromCol),
        };
        const p2 = {
            x: to.x + to.w,
            y: colRowY(to, rel.toCol),
        };
        if (!labelsOnly) {
            drawSelfLoop(p1, p2, rel.color[0], rel.color[1], lw, isActive);
        }
        if (labelsOnly && isActive) {
            const label = `${rel.fromCol} → ${rel.toCol}`;
            ctx.font = '9px "JetBrains Mono", monospace';
            const lw2 = ctx.measureText(label).width + 12;
            const mx = from.x + from.w + 48;
            const my = (p1.y + p2.y) / 2;
            roundRectFill(ctx, mx - lw2 / 2, my - 10, lw2, 18, 9, C.relLabelBg);
            ctx.strokeStyle = rel.color[0] + '66';
            ctx.lineWidth = 0.8;
            ctx.beginPath(); roundRect(ctx, mx - lw2 / 2, my - 10, lw2, 18, 9); ctx.stroke();
            ctx.fillStyle = rel.color[0];
            ctx.textBaseline = 'middle';
            ctx.fillText(label, mx - lw2 / 2 + 6, my);
            ctx.textBaseline = 'alphabetic';
        }
        ctx.restore();
        return;
    }

    // Normal relation: use waypoints pre-computed by drawRelations() two-pass
    const wpts = rel._wpts;
    if (!wpts) { ctx.restore(); return; }

    if (!labelsOnly) {
        drawRoutedPath(wpts, rel.color[0], rel.color[1], lw, isActive);
        drawArrowHead(wpts, rel.color[1]);
        drawSourceDot(wpts[0], rel.color[0]);

        // Drag handles on interior non-stub segments (shown when hovered or active)
        if ((S.hovConn?.rel === rel || isActive) && wpts.length >= 6) {
            for (let i = 2; i <= wpts.length - 4; i++) {
                const a = wpts[i]; const b = wpts[i + 1];
                if (Math.hypot(b.x - a.x, b.y - a.y) < 30) continue;
                const mx = (a.x + b.x) / 2; const my = (a.y + b.y) / 2;
                const isHover = S.hovConn?.rel === rel && S.hovConn?.segIdx === i;
                ctx.save();
                ctx.globalAlpha = 1;
                ctx.beginPath();
                ctx.arc(mx, my, isHover ? 6 : 4, 0, Math.PI * 2);
                ctx.fillStyle = isHover ? css('--am-slate-100') : cssRgba('--am-slate-100', 0.75);
                ctx.fill();
                ctx.strokeStyle = rel.color[0];
                ctx.lineWidth = 1.5 / S.zoom;
                ctx.stroke();
                ctx.restore();
            }
        }
    }

    // Label on the longest clear segment — drawn in the labels-only pass
    if (labelsOnly && isActive) {
        const label = `${rel.fromCol} → ${rel.toCol}`;
        ctx.font = '9px "JetBrains Mono", monospace';
        const lw2 = ctx.measureText(label).width + 12;
        const mid = rel._labelMid || findLabelPos(wpts, lw2 / 2);
        roundRectFill(ctx, mid.x - lw2 / 2, mid.y - 10, lw2, 18, 9, C.relLabelBg);
        ctx.strokeStyle = rel.color[0] + '66';
        ctx.lineWidth = 0.8;
        ctx.beginPath(); roundRect(ctx, mid.x - lw2 / 2, mid.y - 10, lw2, 18, 9); ctx.stroke();
        ctx.fillStyle = rel.color[0];
        ctx.textBaseline = 'middle';
        ctx.fillText(label, mid.x - lw2 / 2 + 6, mid.y);
        ctx.textBaseline = 'alphabetic';
    }

    ctx.restore();
}

/**
 * Return the exact vertical centre of a column row — must match
 * drawColumn which starts rows at TABLE_HDR_H + TABLE_FOOT_PAD/2.
 */
function colRowY(table, colName) {
    if (!colName) return table.y + table.h / 2;
    const idx = table.columns.findIndex(c => c.name === colName);
    if (idx < 0) return table.y + table.h / 2;
    // cy in drawColumn = y + TABLE_HDR_H + TABLE_FOOT_PAD/2 + idx * TABLE_ROW_H
    return table.y + L.TABLE_HDR_H + L.TABLE_FOOT_PAD / 2 + idx * L.TABLE_ROW_H + L.TABLE_ROW_H / 2;
}

/**
 * Compute connection attachment points for a relation.
 * Uses column-specific Y positions so lines start/end at the exact row.
 * Side selection is based on actual table positions, not just centres.
 */
function connPoints(from, to, fromCol, toCol) {
    const fromY = colRowY(from, fromCol);
    const toY = colRowY(to, toCol);
    const fcx = from.x + from.w / 2;
    const tcx = to.x + to.w / 2;

    let p1, s1, p2, s2;

    const hSep = to.x - (from.x + from.w); // > 0 → to is right of from
    const hSepRev = from.x - (to.x + to.w); // > 0 → from is right of to

    if (hSep >= -4) {
        // to is to the right (allow tiny overlap tolerance)
        p1 = {
            x: from.x + from.w,
            y: fromY,
        }; s1 = 'r';
        p2 = {
            x: to.x,
            y: toY,
        }; s2 = 'l';
    } else if (hSepRev >= -4) {
        // to is to the left
        p1 = {
            x: from.x,
            y: fromY,
        }; s1 = 'l';
        p2 = {
            x: to.x + to.w,
            y: toY,
        }; s2 = 'r';
    } else {
        // Horizontally overlapping → connect via top / bottom edges
        const dy = (to.y + to.h / 2) - (from.y + from.h / 2);
        if (dy >= 0) {
            p1 = {
                x: fcx,
                y: from.y + from.h,
            }; s1 = 'd';
            p2 = {
                x: tcx,
                y: to.y,
            }; s2 = 'u';
        } else {
            p1 = {
                x: fcx,
                y: from.y,
            }; s1 = 'u';
            p2 = {
                x: tcx,
                y: to.y + to.h,
            }; s2 = 'd';
        }
    }

    return {
        p1,
        s1,
        p2,
        s2,
    };
}

// ═══════════════════════════════════════════════════════════════════
// ORTHOGONAL ROUTING ENGINE
// Tables are avoided by routing around them with horizontal/vertical
// segments (Manhattan routing) and smooth rounded-corner rendering.
// ═══════════════════════════════════════════════════════════════════

const RT = {
    STUB: 36, // minimum exit distance from a table edge
    GAP: 22, // clearance padding around obstacle tables
    CORNER_R: 9, // corner-rounding radius for path rendering
    SELF_W: 56, // horizontal extent of self-referencing loop
};

/** Move a point dist units in direction dir ('r'|'l'|'u'|'d'). */
function addDir(pt, dir, dist) {
    return {
        x: pt.x + (dir === 'r' ? dist : dir === 'l' ? -dist : 0),
        y: pt.y + (dir === 'd' ? dist : dir === 'u' ? -dist : 0),
    };
}

/**
 * True if the orthogonal segment (x1,y1)→(x2,y2) passes through
 * table t (expanded by gap on all sides).
 */
function segHitsTable(x1, y1, x2, y2, t, gap) {
    const rx = t.x - gap; const ry = t.y - gap;
    const rr = t.x + t.w + gap; const rb = t.y + t.h + gap;
    if (x1 === x2) {
        const mn = Math.min(y1, y2); const mx = Math.max(y1, y2);
        return x1 > rx && x1 < rr && mx > ry && mn < rb;
    }
    const mn = Math.min(x1, x2); const mx = Math.max(x1, x2);
    return y1 > ry && y1 < rb && mx > rx && mn < rr;
}

/** True if any consecutive segment in pts[] hits any obstacle. */
function pathHitsObs(pts, obs) {
    for (let i = 0; i < pts.length - 1; i++) {
        const a = pts[i]; const b = pts[i + 1];
        for (const t of obs) {
            if (segHitsTable(a.x, a.y, b.x, b.y, t, RT.GAP)) return true;
        }
    }
    return false;
}

/**
 * Find a Y value (horizontal band) that is clear of all obstacles
 * whose X range overlaps [xMin, xMax].  Uses closest-gap logic —
 * generates candidates above and below each individual obstacle,
 * then picks the clear candidate nearest to the path midpoint.
 * Falls back to below-all only if no gap is clear.
 */
function findClearHBand(e1, e2, obs) {
    const xMin = Math.min(e1.x, e2.x) - RT.GAP;
    const xMax = Math.max(e1.x, e2.x) + RT.GAP;
    const blocking = obs.filter(t => t.x < xMax && t.x + t.w > xMin);
    if (!blocking.length) return (e1.y + e2.y) / 2;
    const mid = (e1.y + e2.y) / 2;
    const MARGIN = RT.GAP + 8;
    const candidates = [];
    for (const t of blocking) {
        candidates.push(t.y - MARGIN);
        candidates.push(t.y + t.h + MARGIN);
    }
    const clear = candidates.filter(cy =>
        !blocking.some(t => cy > t.y - MARGIN && cy < t.y + t.h + MARGIN),
    );
    if (clear.length > 0) {
        return clear.reduce((best, cy) =>
            Math.abs(cy - mid) < Math.abs(best - mid) ? cy : best);
    }
    // All gaps are blocked — go below everything
    return Math.max(...blocking.map(t => t.y + t.h)) + MARGIN;
}

/**
 * Like findClearHBand but for a vertical band (returns X).
 * Uses closest-gap logic — picks the clear X nearest to path midpoint.
 */
function findClearVBand(e1, e2, obs) {
    const yMin = Math.min(e1.y, e2.y) - RT.GAP;
    const yMax = Math.max(e1.y, e2.y) + RT.GAP;
    const blocking = obs.filter(t => t.y < yMax && t.y + t.h > yMin);
    if (!blocking.length) return (e1.x + e2.x) / 2;
    const mid = (e1.x + e2.x) / 2;
    const MARGIN = RT.GAP + 8;
    const candidates = [];
    for (const t of blocking) {
        candidates.push(t.x - MARGIN);
        candidates.push(t.x + t.w + MARGIN);
    }
    const clear = candidates.filter(cx =>
        !blocking.some(t => cx > t.x - MARGIN && cx < t.x + t.w + MARGIN),
    );
    if (clear.length > 0) {
        return clear.reduce((best, cx) =>
            Math.abs(cx - mid) < Math.abs(best - mid) ? cx : best);
    }
    // All gaps are blocked — go right of everything
    return Math.max(...blocking.map(t => t.x + t.w)) + MARGIN;
}

// ── Route: both exits are horizontal (l/r) ───────────────────────────
function routeHH(p1, e1, e2, p2, obs) {
    const midX = (e1.x + e2.x) / 2;

    // Try several midX positions for the connecting vertical segment
    const candidates = [
        midX,
        e1.x + RT.STUB,
        e2.x - RT.STUB,
        e1.x + (e2.x - e1.x) * 0.35,
        e1.x + (e2.x - e1.x) * 0.65,
    ];
    for (const mx of candidates) {
        const path = [p1, e1, {
            x: mx,
            y: e1.y,
        }, {
            x: mx,
            y: e2.y,
        }, e2, p2];
        if (!pathHitsObs(path, obs)) return path;
    }

    // No clear vertical channel → bypass via a horizontal band.
    // Try multiple cy candidates (closest-gap results may still have
    // vertical stub segments hitting other obstacles — test each one).
    const xMin = Math.min(e1.x, e2.x) - RT.GAP;
    const xMax = Math.max(e1.x, e2.x) + RT.GAP;
    const blocking = obs.filter(t => t.x < xMax && t.x + t.w > xMin);
    const MARGIN = RT.GAP + 8;
    const cyCandidates = [];
    for (const t of blocking) {
        cyCandidates.push(t.y - MARGIN);
        cyCandidates.push(t.y + t.h + MARGIN);
    }
    // Sort by closeness to midpoint
    const midY = (e1.y + e2.y) / 2;
    cyCandidates.sort((a, b) => Math.abs(a - midY) - Math.abs(b - midY));
    for (const cy of cyCandidates) {
        const path = [p1, e1, {
            x: e1.x,
            y: cy,
        }, {
            x: e2.x,
            y: cy,
        }, e2, p2];
        if (!pathHitsObs(path, obs)) return path;
    }
    // Last resort: use findClearHBand result unconditionally
    const cy = cyCandidates.length ? cyCandidates[0] : findClearHBand(e1, e2, obs);
    return [p1, e1, {
        x: e1.x,
        y: cy,
    }, {
        x: e2.x,
        y: cy,
    }, e2, p2];
}

// ── Route: both exits are vertical (u/d) ────────────────────────────
function routeVV(p1, e1, e2, p2, obs) {
    const midY = (e1.y + e2.y) / 2;
    const candidates = [midY, e1.y + RT.STUB, e2.y - RT.STUB];
    for (const my of candidates) {
        const path = [p1, e1, {
            x: e1.x,
            y: my,
        }, {
            x: e2.x,
            y: my,
        }, e2, p2];
        if (!pathHitsObs(path, obs)) return path;
    }
    const yMin = Math.min(e1.y, e2.y) - RT.GAP;
    const yMax = Math.max(e1.y, e2.y) + RT.GAP;
    const blocking = obs.filter(t => t.y < yMax && t.y + t.h > yMin);
    const MARGIN = RT.GAP + 8;
    const cxCandidates = [];
    for (const t of blocking) {
        cxCandidates.push(t.x - MARGIN);
        cxCandidates.push(t.x + t.w + MARGIN);
    }
    const midX = (e1.x + e2.x) / 2;
    cxCandidates.sort((a, b) => Math.abs(a - midX) - Math.abs(b - midX));
    for (const cx of cxCandidates) {
        const path = [p1, e1, {
            x: cx,
            y: e1.y,
        }, {
            x: cx,
            y: e2.y,
        }, e2, p2];
        if (!pathHitsObs(path, obs)) return path;
    }
    const cx = cxCandidates.length ? cxCandidates[0] : findClearVBand(e1, e2, obs);
    return [p1, e1, {
        x: cx,
        y: e1.y,
    }, {
        x: cx,
        y: e2.y,
    }, e2, p2];
}

// ── Route: one exit horizontal, one vertical (L-shape) ───────────────
function routeL(p1, e1, e2, p2, obs) {
    const c1 = {
        x: e1.x,
        y: e2.y,
    };
    const c2 = {
        x: e2.x,
        y: e1.y,
    };
    const path1 = [p1, e1, c1, e2, p2];
    if (!pathHitsObs(path1, obs)) return path1;
    const path2 = [p1, e1, c2, e2, p2];
    if (!pathHitsObs(path2, obs)) return path2;
    // Fallback: add an extra jog point
    const cx = findClearVBand(e1, e2, obs);
    return [p1, e1, {
        x: cx,
        y: e1.y,
    }, {
        x: cx,
        y: e2.y,
    }, e2, p2];
}

/**
 * Main routing entry point.
 * Returns an array of {x,y} waypoints forming an obstacle-free
 * orthogonal path from p1 (exiting in direction s1) to p2 (entering
 * in direction s2), avoiding all tables except fromKey/toKey plus any
 * extraObs rects (e.g. active connector label bounding boxes).
 */
function computeWaypoints(p1, s1, p2, s2, fromKey, toKey, extraObs = []) {
    // Exclude only the endpoint tables — their 36px stubs already keep the
    // entry/exit segments clear.  Adding shrunk endpoint obstacles caused
    // findClearHBand to pick cy values inside the table header area.
    const tableObs = Object.values(S.tables).filter(t => t.key !== fromKey && t.key !== toKey);
    const obs = extraObs.length ? [...tableObs, ...extraObs] : tableObs;
    const e1 = addDir(p1, s1, RT.STUB);
    const e2 = addDir(p2, s2, RT.STUB);

    const hExit1 = s1 === 'r' || s1 === 'l';
    const hExit2 = s2 === 'r' || s2 === 'l';

    if (hExit1 && hExit2) return routeHH(p1, e1, e2, p2, obs);
    if (!hExit1 && !hExit2) return routeVV(p1, e1, e2, p2, obs);
    return routeL(p1, e1, e2, p2, obs);
}

// ── Rendering: smooth rounded-corner polyline ────────────────────────

/**
 * Draw the waypoint path as a smooth polyline with rounded corners,
 * gradient colouring, and a gradient shadow glow when active.
 */
function drawRoutedPath(waypoints, c1, c2, lineW, glow) {
    if (waypoints.length < 2) return;

    const first = waypoints[0];
    const last = waypoints[waypoints.length - 1];

    // Gradient across the full bounding diagonal
    const grad = ctx.createLinearGradient(first.x, first.y, last.x, last.y);
    grad.addColorStop(0, c1);
    grad.addColorStop(1, c2);

    if (glow && !FLAT) { ctx.shadowColor = c1 + 'aa'; ctx.shadowBlur = 10; }

    ctx.strokeStyle = grad;
    ctx.lineWidth = lineW;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';

    ctx.beginPath();
    ctx.moveTo(first.x, first.y);

    for (let i = 1; i < waypoints.length - 1; i++) {
        const prev = waypoints[i - 1];
        const curr = waypoints[i];
        const next = waypoints[i + 1];

        const d1 = Math.hypot(curr.x - prev.x, curr.y - prev.y);
        const d2 = Math.hypot(next.x - curr.x, next.y - curr.y);
        if (d1 < 0.5 || d2 < 0.5) { ctx.lineTo(curr.x, curr.y); continue; }

        const r = Math.min(RT.CORNER_R, d1 / 2, d2 / 2);

        // Tangent point entering corner
        const t1x = curr.x - r * (curr.x - prev.x) / d1;
        const t1y = curr.y - r * (curr.y - prev.y) / d1;
        // Tangent point leaving corner
        const t2x = curr.x + r * (next.x - curr.x) / d2;
        const t2y = curr.y + r * (next.y - curr.y) / d2;

        ctx.lineTo(t1x, t1y);
        ctx.quadraticCurveTo(curr.x, curr.y, t2x, t2y);
    }

    ctx.lineTo(last.x, last.y);
    ctx.stroke();

    ctx.shadowBlur = 0;
}

/** Draw arrowhead at the tip of a routed path. */
function drawArrowHead(waypoints, color) {
    const n = waypoints.length;
    if (n < 2) return;
    const prev = waypoints[n - 2];
    const tip = waypoints[n - 1];
    const angle = Math.atan2(tip.y - prev.y, tip.x - prev.x);
    const al = 10;
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.moveTo(tip.x, tip.y);
    ctx.lineTo(tip.x - al * Math.cos(angle - 0.42), tip.y - al * Math.sin(angle - 0.42));
    ctx.lineTo(tip.x - al * Math.cos(angle + 0.42), tip.y - al * Math.sin(angle + 0.42));
    ctx.closePath();
    ctx.fill();
}

/** Draw source-dot indicator at the start of a routed path. */
function drawSourceDot(pt, color) {
    ctx.fillStyle = color;
    ctx.beginPath();
    ctx.arc(pt.x, pt.y, 3.5, 0, Math.PI * 2);
    ctx.fill();
}

/**
 * Draw a self-referencing loop (table references itself).
 * Exits from the right edge at the FK row, loops right, re-enters
 * at the right edge at the PK row.
 */
function drawSelfLoop(p1, p2, c1, c2, lineW, glow) {
    const ex = p1.x + RT.SELF_W;
    const waypoints = [
        p1,
        {
            x: ex,
            y: p1.y,
        },
        {
            x: ex,
            y: p2.y,
        },
        p2,
    ];
    drawRoutedPath(waypoints, c1, c2, lineW, glow);
    drawArrowHead(waypoints, c2);
    drawSourceDot(p1, c1);
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: RIPPLES
// ═══════════════════════════════════════════════════════════════════

function drawRipples() {
    S.ripples = S.ripples.filter(r => r.a > 0.015);
    S.ripples.forEach(r => {
        ctx.strokeStyle = cssRgba('--am-blue-68', r.a);
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(r.x, r.y, r.r, 0, Math.PI * 2);
        ctx.stroke();
        r.r += 5;
        r.a *= 0.88;
    });
}

// ═══════════════════════════════════════════════════════════════════
// DRAW: ICONS
// ═══════════════════════════════════════════════════════════════════

function drawServerIcon(x, y, w, h) {
    ctx.save();
    ctx.strokeStyle = C.serverStroke;
    ctx.lineWidth = 1.2;
    const rh = (h - 4) / 3;
    for (let i = 0; i < 3; i++) {
        const ry = y + i * (rh + 2);
        ctx.fillStyle = C.serverFill;
        ctx.beginPath(); roundRect(ctx, x, ry, w, rh, 2); ctx.fill(); ctx.stroke();
        // LED
        ctx.fillStyle = i === 0 ? css('--am-green-52') : i === 1 ? css('--am-amber-56') : C.serverLedOff;
        ctx.beginPath(); ctx.arc(x + w - 5, ry + rh / 2, 2, 0, Math.PI * 2); ctx.fill();
    }
    ctx.restore();
}

function drawDBIcon(x, y, w, h) {
    ctx.save();
    ctx.strokeStyle = C.dbIconStroke;
    ctx.lineWidth = 1;
    const ew = w; const eh = h * 0.28;
    const cx = x + ew / 2;
    // Top ellipse
    ctx.fillStyle = C.dbIconFill;
    ctx.beginPath(); ctx.ellipse(cx, y + eh / 2, ew / 2, eh / 2, 0, 0, Math.PI * 2);
    ctx.fill(); ctx.stroke();
    // Sides
    ctx.beginPath();
    ctx.moveTo(x, y + eh / 2);
    ctx.lineTo(x, y + h - eh / 2);
    ctx.moveTo(x + ew, y + eh / 2);
    ctx.lineTo(x + ew, y + h - eh / 2);
    ctx.stroke();
    // Bottom ellipse
    ctx.fillStyle = C.dbIconFillLow;
    ctx.beginPath(); ctx.ellipse(cx, y + h - eh / 2, ew / 2, eh / 2, 0, 0, Math.PI * 2);
    ctx.fill(); ctx.stroke();
    // Middle rings
    [0.42, 0.65].forEach(t => {
        ctx.beginPath();
        ctx.ellipse(cx, y + h * t, ew / 2, eh / 2, 0, Math.PI, Math.PI * 2);
        ctx.stroke();
    });
    ctx.restore();
}

function drawUniqueIcon(x, y, w, h) {
    ctx.save();
    ctx.strokeStyle = C.marks.unique;
    ctx.lineWidth = 1.2;
    // U shape
    ctx.beginPath();
    ctx.moveTo(x + 2, y);
    ctx.lineTo(x + 2, y + h * 0.6);
    ctx.quadraticCurveTo(x + 2, y + h, x + w / 2, y + h);
    ctx.quadraticCurveTo(x + w - 2, y + h, x + w - 2, y + h * 0.6);
    ctx.lineTo(x + w - 2, y);
    ctx.stroke();
    ctx.restore();
}

function drawLockIcon(x, y, w, h) {
    ctx.save();
    ctx.strokeStyle = C.marks.lock;
    ctx.lineWidth = 1;
    // Shackle arc
    ctx.beginPath();
    ctx.arc(x + w / 2, y + h * 0.38, w * 0.32, Math.PI, 0);
    ctx.stroke();
    // Body
    ctx.fillStyle = C.marks.lock + '1f';
    roundRectFill(ctx, x + w * 0.12, y + h * 0.46, w * 0.76, h * 0.54, 2);
    ctx.beginPath(); roundRect(ctx, x + w * 0.12, y + h * 0.46, w * 0.76, h * 0.54, 2);
    ctx.stroke();
    ctx.restore();
}

// ═══════════════════════════════════════════════════════════════════
// HIT TESTING
// ═══════════════════════════════════════════════════════════════════

function toWorld(cx, cy) {
    return {
        x: (cx - S.panX) / S.zoom,
        y: (cy - S.panY) / S.zoom,
    };
}

function hitTable(wx, wy) {
    // Iterate in reverse so top-rendered tables get priority
    const keys = Object.keys(S.tables);
    for (let i = keys.length - 1; i >= 0; i--) {
        const t = S.tables[keys[i]];
        if (wx >= t.x && wx <= t.x + t.w && wy >= t.y && wy <= t.y + t.h) return keys[i];
    }
    return null;
}

function hitRow(wx, wy, tableKey) {
    const t = S.tables[tableKey]; if (!t) return -1;
    const relY = wy - t.y - L.TABLE_HDR_H - L.TABLE_FOOT_PAD / 2;
    if (relY < 0) return -1;
    const row = Math.floor(relY / L.TABLE_ROW_H);
    return (row >= 0 && row < t.columns.length) ? row : -1;
}

// ═══════════════════════════════════════════════════════════════════
// MOUSE INTERACTION
// ═══════════════════════════════════════════════════════════════════

canvas.addEventListener('mousedown', e => {
    e.preventDefault();
    const { x: wx, y: wy } = toWorld(e.clientX, e.clientY - 40);

    // Connector drag handle takes priority over table / canvas pan
    const connHit = hitConnHandle(wx, wy);
    if (connHit) {
        const { rel, segIdx } = connHit;
        const wpts = rel._wpts;
        const isHoriz = Math.abs(wpts[segIdx].y - wpts[segIdx + 1].y) < 1;
        S.connDrag = {
            rel,
            segIdx,
            isHoriz,
            startWx: wx,
            startWy: wy,
            origPts: wpts.map(p => ({
                x: p.x,
                y: p.y,
            })),
        };
        S.mouseDown = true;
        S.mouseStartX = e.clientX;
        S.mouseStartY = e.clientY;
        S.mouseMoved = false;
        S.mouseTarget = null;
        canvas.style.cursor = isHoriz ? 'ns-resize' : 'ew-resize';
        return;
    }

    const tableKey = hitTable(wx, wy);
    S.mouseDown = true;
    S.mouseStartX = e.clientX;
    S.mouseStartY = e.clientY;
    S.mouseMoved = false;
    S.mouseTarget = tableKey;

    if (tableKey) {
        const t = S.tables[tableKey];
        S.dragging = {
            type: 'table',
            key: tableKey,
            ox: t.x,
            oy: t.y,
            sx: e.clientX,
            sy: e.clientY,
        };
        canvas.style.cursor = 'grabbing';
    } else {
        S.dragging = {
            type: 'canvas',
            opx: S.panX,
            opy: S.panY,
            sx: e.clientX,
            sy: e.clientY,
        };
        canvas.style.cursor = 'grabbing';
    }
});

canvas.addEventListener('mousemove', e => {
    const { x: wx, y: wy } = toWorld(e.clientX, e.clientY - 40);

    if (!S.mouseDown) {
        // Hover state — tables take priority, then connector handles
        const tk = hitTable(wx, wy);
        const row = tk ? hitRow(wx, wy, tk) : -1;
        const changed = tk !== S.hovTable || row !== S.hovRow;
        S.hovTable = tk;
        S.hovRow = row;

        const connHit = tk ? null : hitConnHandle(wx, wy);
        const prevHovConn = S.hovConn;
        S.hovConn = connHit || null;
        const connChanged = S.hovConn?.rel !== prevHovConn?.rel
            || S.hovConn?.segIdx !== prevHovConn?.segIdx;

        if (changed || connChanged) scheduleRender();

        if (tk) {
            canvas.style.cursor = 'pointer';
        } else if (connHit) {
            const wpts = connHit.rel._wpts;
            const segIsHoriz = Math.abs(wpts[connHit.segIdx].y - wpts[connHit.segIdx + 1].y) < 1;
            canvas.style.cursor = segIsHoriz ? 'ns-resize' : 'ew-resize';
        } else {
            canvas.style.cursor = 'default';
        }
        updateTooltip(e, tk, wx, wy);
        return;
    }

    const dx = e.clientX - S.mouseStartX;
    const dy = e.clientY - S.mouseStartY;
    if (!S.mouseMoved && (Math.abs(dx) > 3 || Math.abs(dy) > 3)) S.mouseMoved = true;
    if (!S.mouseMoved) return;

    if (S.connDrag) {
        // Connector segment drag — move segment perpendicular to its orientation
        const { rel, segIdx, isHoriz, startWx, startWy, origPts } = S.connDrag;
        const newPts = origPts.map(p => ({
            x: p.x,
            y: p.y,
        }));
        if (isHoriz) {
            const newY = origPts[segIdx].y + (wy - startWy);
            newPts[segIdx].y = newY;
            newPts[segIdx + 1].y = newY;
        } else {
            const newX = origPts[segIdx].x + (wx - startWx);
            newPts[segIdx].x = newX;
            newPts[segIdx + 1].x = newX;
        }
        rel._pinWpts = newPts;
        rel._wpts = newPts;
        scheduleRender();
    } else if (S.dragging?.type === 'table') {
        const d = S.dragging;
        S.tables[d.key].x = d.ox + (e.clientX - d.sx) / S.zoom;
        S.tables[d.key].y = d.oy + (e.clientY - d.sy) / S.zoom;
        // Clear pinned connector paths for relations attached to the moved table
        S.relations.forEach(rel => {
            if (rel.fromTable === d.key || rel.toTable === d.key) rel._pinWpts = null;
        });
        invalidateLayout();
        scheduleRender();
    } else if (S.dragging?.type === 'canvas') {
        const d = S.dragging;
        S.panX = d.opx + (e.clientX - d.sx);
        S.panY = d.opy + (e.clientY - d.sy);
        scheduleRender();
    }
});

canvas.addEventListener('mouseup', e => {
    if (S.connDrag) {
        S.connDrag = null;
        S.mouseDown = false;
        canvas.style.cursor = S.hovConn
            ? (S.hovConn.rel._wpts
            && Math.abs(S.hovConn.rel._wpts[S.hovConn.segIdx]?.y
                     - S.hovConn.rel._wpts[S.hovConn.segIdx + 1]?.y) < 1
                ? 'ns-resize'
                : 'ew-resize')
            : (S.hovTable ? 'pointer' : 'default');
        return;
    }

    if (!S.mouseMoved && S.mouseTarget) {
        const key = S.mouseTarget;
        const prev = S.selected;
        S.selected = (prev === key) ? null : key;
        S._gradCache.clear(); // selection state changed — invalidate gradient cache

        if (S.selected) {
            const t = S.tables[key];
            const cx = t.x + t.w / 2;
            const cy = t.y + t.h / 2;
            // Staggered ripples
            for (let i = 0; i < 4; i++) {
                setTimeout(() => {
                    S.ripples.push({
                        x: cx,
                        y: cy,
                        r: 8 + i * 22,
                        a: 0.9 - i * 0.18,
                    });
                }, i * 90);
            }
        }
        startAnimation();
    }

    S.mouseDown = false;
    S.dragging = null;
    canvas.style.cursor = S.hovTable ? 'pointer' : 'default';
});

canvas.addEventListener('mouseleave', () => {
    S.hovTable = null;
    S.hovRow = -1;
    S.hovConn = null;
    S.connDrag = null;
    document.getElementById('tooltip').style.display = 'none';
    scheduleRender();
});

// Double-click on a connector resets its pinned path back to auto-routing
canvas.addEventListener('dblclick', e => {
    const { x: wx, y: wy } = toWorld(e.clientX, e.clientY - 40);
    const rel = hitConnSeg(wx, wy);
    if (rel) {
        rel._pinWpts = null;
        scheduleRender();
    }
});

canvas.addEventListener('wheel', e => {
    e.preventDefault();
    if (e.metaKey || e.ctrlKey) {
        const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1;
        const newZoom = Math.max(0.1, Math.min(10, S.zoom * factor));
        const mouseX = e.clientX;
        const mouseY = e.clientY - 40;
        S.panX = mouseX - (mouseX - S.panX) * (newZoom / S.zoom);
        S.panY = mouseY - (mouseY - S.panY) * (newZoom / S.zoom);
        S.zoom = newZoom;
        updateZoomLabel();
        scheduleRender();
    } else {
        S.panX -= e.deltaX;
        S.panY -= e.deltaY;
        scheduleRender();
    }
}, { passive: false });

document.addEventListener('keydown', e => {
    if (e.key === 'Escape') {
        S.selected = null;
        scheduleRender();
    }
    if ((e.metaKey || e.ctrlKey) && e.key === '=') { e.preventDefault(); zoomBy(1.2); }
    if ((e.metaKey || e.ctrlKey) && e.key === '-') { e.preventDefault(); zoomBy(1 / 1.2); }
    if ((e.metaKey || e.ctrlKey) && e.key === '0') { e.preventDefault(); centerView(); scheduleRender(); }
});

function zoomBy(factor) {
    S.zoom = Math.max(0.1, Math.min(10, S.zoom * factor));
    updateZoomLabel();
    scheduleRender();
}

// ═══════════════════════════════════════════════════════════════════
// TOOLTIP
// ═══════════════════════════════════════════════════════════════════

function updateTooltip(e, tableKey, wx, wy) {
    const el = document.getElementById('tooltip');
    if (!tableKey) { el.style.display = 'none'; return; }

    const t = S.tables[tableKey];
    const row = hitRow(wx, wy, tableKey);
    if (row < 0) { el.style.display = 'none'; return; }

    const col = t.columns[row]; if (!col) { el.style.display = 'none'; return; }
    const v = col.validations;
    const cv = col.conversions;

    let html = `<div class="tt-name">${col.name}</div>`;
    html += `<div class="tt-type">${col.type}${col.isPK ? ' · 🔑 Primary Key' : ''}${col.isFK ? ' · 🔗 Foreign Key' : ''}${col.isVirtual ? ' · <span class="tt-virtual">V Virtual</span>' : ''}</div>`;

    const vb = [];
    if (v.required) vb.push('<span class="tt-badge req">required</span>');
    if (v.unique) vb.push('<span class="tt-badge uniq">unique</span>');
    if (v.email) vb.push('<span class="tt-badge email">email</span>');
    if (v.min !== undefined) vb.push(`<span class="tt-badge">min: ${v.min}</span>`);
    if (v.max !== undefined) vb.push(`<span class="tt-badge">max: ${v.max}</span>`);
    if (v.minLength !== undefined) vb.push(`<span class="tt-badge">minLen: ${v.minLength}</span>`);
    if (v.maxLength !== undefined) vb.push(`<span class="tt-badge">maxLen: ${v.maxLength}</span>`);
    if (v.enum) vb.push(`<span class="tt-badge enum">[${v.enum.join(', ')}]</span>`);
    if (vb.length) html += `<div class="tt-section"><strong>Validations</strong><br>${vb.join('')}</div>`;

    const cb = [];
    if (cv.trim) cb.push('<span class="tt-badge">trim</span>');
    if (cv.trimStart) cb.push('<span class="tt-badge">trimStart</span>');
    if (cv.trimEnd) cb.push('<span class="tt-badge">trimEnd</span>');
    if (cv.toLowerCase) cb.push('<span class="tt-badge">toLowerCase</span>');
    if (cv.toUpperCase) cb.push('<span class="tt-badge">toUpperCase</span>');
    if (cv.encryption) cb.push('<span class="tt-badge enc">encrypted</span>');
    if (cv.hashing) cb.push('<span class="tt-badge hash">hashed</span>');
    if (cv.defaults?.defaultFun) cb.push('<span class="tt-badge def">defaultFun</span>');
    if (cv.defaults?.defaultValue) cb.push(`<span class="tt-badge def">default: ${JSON.stringify(cv.defaults.defaultValue)}</span>`);
    if (cb.length) html += `<div class="tt-section"><strong>Conversions</strong><br>${cb.join('')}</div>`;

    if (col.isFK && col.targetColl) {
        const ref = [col.targetInst, col.targetDb, col.targetColl].filter(Boolean).join('.');
        html += `<div class="tt-section tt-fk">→ ${ref}${col.targetCol ? '.' + col.targetCol : ''}</div>`;
    }

    el.innerHTML = html;
    el.style.display = 'block';

    // Position tooltip — keep within viewport. Its size is measured at the top left corner, where it has the whole
    // width : near the right edge the browser narrows it to the room left there, and moved to the left by that narrow
    // width it would cover the pointer.
    const pad = 8;
    el.style.left = '0px'; el.style.top = '0px';
    const { width, height } = el.getBoundingClientRect();
    let tx = e.clientX + 18;
    let ty = e.clientY - 10;
    if (tx + width > window.innerWidth - pad) tx = e.clientX - 10 - width;
    if (ty + height > window.innerHeight - pad) ty = e.clientY - height;
    el.style.left = Math.max(pad, tx) + 'px'; el.style.top = Math.max(pad, ty) + 'px';
}

// ═══════════════════════════════════════════════════════════════════
// EXPORT
// ═══════════════════════════════════════════════════════════════════

function exportPNG() {
    // Render full diagram to an offscreen canvas at 2× resolution
    const dpr = 2;
    const padding = 60;
    let minX = Infinity; let minY = Infinity; let maxX = -Infinity; let maxY = -Infinity;
    Object.keys(S.instances).forEach(n => {
        const b = instBounds(n);
        minX = Math.min(minX, b.x); minY = Math.min(minY, b.y);
        maxX = Math.max(maxX, b.x + b.w); maxY = Math.max(maxY, b.y + b.h);
    });
    const diagramW = maxX - minX + padding * 2;
    const diagramH = maxY - minY + padding * 2;

    const off = document.createElement('canvas');
    off.width = diagramW * dpr;
    off.height = diagramH * dpr;
    const offCtx = off.getContext('2d');
    offCtx.setTransform(dpr, 0, 0, dpr, 0, 0);

    // Temporarily override the global ctx for rendering
    const savedCtx = ctx;
    // We can't easily swap ctx since it's const, so we'll use the on-screen canvas
    // and then copy. Instead, save camera, reset to full view, render, then export.
    const savedPanX = S.panX; const savedPanY = S.panY; const savedZoom = S.zoom;
    S.panX = padding - minX;
    S.panY = padding - minY;
    S.zoom = 1;

    // Resize canvas temporarily
    canvas.width = diagramW * dpr;
    canvas.height = diagramH * dpr;
    canvas.style.width = diagramW + 'px';
    canvas.style.height = diagramH + 'px';
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    S.vw = diagramW; S.vh = diagramH;
    render();

    const link = document.createElement('a');
    link.download = 'entity-diagram.png';
    link.href = canvas.toDataURL('image/png');
    link.click();

    // Restore
    S.panX = savedPanX; S.panY = savedPanY; S.zoom = savedZoom;
    resize();
    scheduleRender();
}

function exportSVG() {
    const padding = 60;
    let minX = Infinity; let minY = Infinity; let maxX = -Infinity; let maxY = -Infinity;
    Object.keys(S.instances).forEach(n => {
        const b = instBounds(n);
        minX = Math.min(minX, b.x); minY = Math.min(minY, b.y);
        maxX = Math.max(maxX, b.x + b.w); maxY = Math.max(maxY, b.y + b.h);
    });
    const W = maxX - minX + padding * 2;
    const H = maxY - minY + padding * 2;
    const ox = padding - minX;
    const oy = padding - minY;

    // The colours of the theme on screen
    const P = C.svg;
    const lines = [];
    lines.push(`<svg xmlns="http://www.w3.org/2000/svg" width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">`);
    lines.push(`<style>text{font-family:'JetBrains Mono',monospace;}</style>`);
    lines.push(`<rect width="${W}" height="${H}" fill="${C.bg}"/>`);

    // Grid dots
    const gs = L.GRID_SIZE;
    for (let x = gs; x < W; x += gs) {
        for (let y = gs; y < H; y += gs) { lines.push(`<circle cx="${x}" cy="${y}" r="0.7" fill="${C.gridDot}"/>`); }
    }

    // Instance boxes
    Object.keys(S.instances).forEach(name => {
        const b = instBounds(name);
        const x = b.x + ox; const y = b.y + oy;
        lines.push(`<rect x="${x}" y="${y}" width="${b.w}" height="${b.h}" rx="${L.INST_R}" fill="${P.instBg}" stroke="${P.instBorder}" stroke-width="1.5" opacity="0.95"/>`);
        lines.push(`<rect x="${x}" y="${y}" width="${b.w}" height="${L.INST_HDR_H}" rx="${L.INST_R}" fill="${P.instHeader}"/>`);
        lines.push(`<text x="${x + 14}" y="${y + L.INST_HDR_H / 2 + 5}" fill="${P.instName}" font-weight="bold" font-size="13">${name.toUpperCase()}</text>`);
    });

    // DB boxes
    Object.keys(S.databases).forEach(dbKey => {
        const b = dbBounds(dbKey);
        const db = S.databases[dbKey];
        const x = b.x + ox; const y = b.y + oy;
        lines.push(`<rect x="${x}" y="${y}" width="${b.w}" height="${b.h}" rx="${L.DB_R}" fill="${P.dbBg}" stroke="${P.dbBorder}"/>`);
        lines.push(`<rect x="${x}" y="${y}" width="${b.w}" height="${L.DB_HDR_H}" rx="${L.DB_R}" fill="${P.dbHeader}"/>`);
        lines.push(`<text x="${x + 14}" y="${y + L.DB_HDR_H / 2 + 5}" fill="${P.dbName}" font-weight="bold" font-size="11">${db.name}</text>`);
    });

    // Relations
    S.relations.forEach(rel => {
        const from = S.tables[rel.fromTable];
        const to = S.tables[rel.toTable];
        if (!from || !to) return;
        const { p1, p2 } = connPoints(from, to, rel.fromCol, rel.toCol);
        const id = `g_${rel.idx}`;
        lines.push(`<defs><linearGradient id="${id}" x1="0%" y1="0%" x2="100%" y2="0%"><stop offset="0%" stop-color="${rel.color[0]}"/><stop offset="100%" stop-color="${rel.color[1]}"/></linearGradient></defs>`);
        lines.push(`<circle cx="${p1.x + ox}" cy="${p1.y + oy}" r="3.5" fill="${rel.color[0]}" opacity="0.6"/>`);
        lines.push(`<path d="M${p1.x + ox} ${p1.y + oy} L${p2.x + ox} ${p2.y + oy}" stroke="url(#${id})" stroke-width="1.5" fill="none" opacity="0.6"/>`);
    });

    // Tables
    Object.values(S.tables).forEach(t => {
        const x = t.x + ox; const y = t.y + oy;
        lines.push(`<rect x="${x}" y="${y}" width="${t.w}" height="${t.h}" rx="${L.TABLE_R}" fill="${P.tableBg}" stroke="${P.tableBorder}"/>`);
        lines.push(`<rect x="${x}" y="${y}" width="${t.w}" height="${L.TABLE_HDR_H}" rx="${L.TABLE_R}" fill="${P.tableHeader}"/>`);
        lines.push(`<rect x="${x + L.TABLE_R}" y="${y}" width="${t.w - L.TABLE_R * 2}" height="2" fill="${P.tableAccent}"/>`);
        lines.push(`<text x="${x + 12}" y="${y + 26}" fill="${P.tableName}" font-weight="bold" font-size="12">${esc(t.coll)}</text>`);
        lines.push(`<line x1="${x}" y1="${y + L.TABLE_HDR_H}" x2="${x + t.w}" y2="${y + L.TABLE_HDR_H}" stroke="${P.tableHdrLine}"/>`);
        t.columns.forEach((col, i) => {
            const cy = y + L.TABLE_HDR_H + i * L.TABLE_ROW_H + L.TABLE_ROW_H / 2 + 4;
            const svgIndent = (col.depth || 0) * 10;
            const svgLeaf = col.name.includes('.') ? col.name.split('.').pop() : col.name;
            const svgDisplay = col.isGroupHeader ? svgLeaf + (col.isArray ? ' []' : ' {}') : svgLeaf + (col.isArray ? ' []' : '');
            const fc = col.isGroupHeader ? P.groupText : col.isPK ? C.pk : col.isFK ? C.fk : col.isVirtual ? C.virtual : P.colText;
            lines.push(`<text x="${x + 14 + svgIndent}" y="${cy}" fill="${fc}" font-size="${col.isGroupHeader ? 9 : 10}">${esc(svgDisplay)}</text>`);
            if (!col.isGroupHeader) {
                const tc = C.types[col.type] || C.typeOther;
                lines.push(`<text x="${x + t.w - 8}" y="${cy}" fill="${tc}" font-size="9" text-anchor="end">${esc(col.type || '?')}</text>`);
                if (col.isVirtual) lines.push(`<text x="${x + t.w - 8 - (col.type || '?').length * 6 - 10}" y="${cy}" fill="${C.marks.virtual}" font-size="9" text-anchor="end" font-weight="bold">V</text>`);
            }
        });
    });

    lines.push('</svg>');

    const blob = new Blob([lines.join('\n')], { type: 'image/svg+xml' });
    const link = document.createElement('a');
    link.download = 'entity-diagram.svg';
    link.href = URL.createObjectURL(blob);
    link.click();
}

function exportJSON() {
    const layout = {};
    Object.entries(S.tables).forEach(([k, t]) => {
        layout[k] = {
            x: t.x,
            y: t.y,
            w: t.w,
            h: t.h,
        };
    });
    const out = {
        entities: S.rawData,
        relations: S.relations.map(r => ({
            from: `${r.fromTable} . ${r.fromCol}`,
            to: `${r.toTable}   . ${r.toCol}`,
        })),
        layout,
        camera: {
            panX: S.panX,
            panY: S.panY,
            zoom: S.zoom,
        },
    };
    const blob = new Blob([JSON.stringify(out, null, 2)], { type: 'application/json' });
    const link = document.createElement('a');
    link.download = 'entity-diagram.json';
    link.href = URL.createObjectURL(blob);
    link.click();
}

function esc(str) {
    return String(str).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

// ═══════════════════════════════════════════════════════════════════
// CANVAS HELPERS
// ═══════════════════════════════════════════════════════════════════

/**
 * Adds a rounded-rect path to ctx (does NOT call beginPath — caller must).
 * @param {CanvasRenderingContext2D} ctx
 * @param {number} x @param {number} y @param {number} w @param {number} h
 * @param {number|number[]} r  single radius or [tl, tr, br, bl]
 */
function roundRect(ctx, x, y, w, h, r) {
    const [tl, tr, br, bl] = Array.isArray(r) ? r : [r, r, r, r];
    ctx.beginPath();
    ctx.moveTo(x + tl, y);
    ctx.arcTo(x + w, y, x + w, y + h, tr);
    ctx.arcTo(x + w, y + h, x, y + h, br);
    ctx.arcTo(x, y + h, x, y, bl);
    ctx.arcTo(x, y, x + w, y, tl);
    ctx.closePath();
}

/** Fill a rounded rect with optional fillStyle. */
function roundRectFill(ctx, x, y, w, h, r, color) {
    if (color !== undefined) ctx.fillStyle = color;
    roundRect(ctx, x, y, w, h, r);
    ctx.fill();
}

// ═══════════════════════════════════════════════════════════════════
// TOOLBAR
// ═══════════════════════════════════════════════════════════════════

function updateZoomLabel() {
    document.getElementById('zoom-display').textContent = Math.round(S.zoom * 100) + '%';
}

document.getElementById('btn-fit').addEventListener('click', () => { centerView(); scheduleRender(); });
document.getElementById('btn-zoom-in').addEventListener('click', () => { zoomBy(1.2); });
document.getElementById('btn-zoom-out').addEventListener('click', () => { zoomBy(1 / 1.2); });
document.getElementById('btn-deselect').addEventListener('click', () => { S.selected = null; scheduleRender(); });
document.getElementById('btn-arrange').addEventListener('click', () => { autoArrange(); invalidateLayout(); scheduleRender(); });
document.getElementById('btn-png').addEventListener('click', () => { exportPNG(); document.getElementById('export-menu').classList.remove('open'); });
document.getElementById('btn-svg').addEventListener('click', () => { exportSVG(); document.getElementById('export-menu').classList.remove('open'); });
// document.getElementById('btn-json').addEventListener('click', exportJSON);

// ═══════════════════════════════════════════════════════════════════
// INIT
// ═══════════════════════════════════════════════════════════════════

function loadDiagramData(data) {
    window.DIAGRAM_DATA = data;
    parseData(data);
    scheduleRender();
    const loader = document.getElementById('loader');
    if (loader) {
        loader.classList.add('hidden');
        setTimeout(() => loader.remove(), 500);
    }
    window.onDiagramLoaded?.();
}

// Expose globally so callers can reload from the stored global variable at any time.
window.loadFromGlobal = function() {
    if (window.DIAGRAM_DATA) loadDiagramData(window.DIAGRAM_DATA);
};

/** The corners of the boxes of the canvas as they come, before the person's corners multiply them. */
const BASE_CORNERS = { TABLE_R: L.TABLE_R, DB_R: L.DB_R, INST_R: L.INST_R };

/**
 * The corners the person picked on the Appearance page of the panel (`--am-radius-scale` on this page) : the boxes of
 * the canvas take them as every box of the panel does, smaller in proportion, a large one larger by 8 px at most.
 */
function applyCorners() {
    const said = parseFloat(document.documentElement.style.getPropertyValue('--am-radius-scale'));
    const scale = isNaN(said) ? 1 : said;
    for (const [name, radius] of Object.entries(BASE_CORNERS)) {
        L[name] = radius * Math.min(scale, 1) + Math.min(radius, 8) * Math.max(scale - 1, 0);
    }
}

async function init() {
    resize();
    applyCorners();

    // Listen for schema data sent from the parent Angular app via postMessage.
    window.addEventListener('message', function(event) {
        if (event.data && event.data.type === 'LOAD_DIAGRAM_DATA') {
            loadDiagramData(event.data.schemas);
        }
        if (event.data && event.data.type === 'SET_THEME') {
            applyDiagramTheme(event.data.payload && event.data.payload.theme === 'LIGHT');
        }
        // The panel drew another appearance (Appearance page) into this page : the canvas takes the colours again.
        if (event.data && event.data.type === 'AM_APPEARANCE') {
            FLAT = document.documentElement.classList.contains('am-flat');
            S._gradCache.clear();
            applyCorners();
            ACCENT = css('--am-blue-35-rgb').split(',').map(Number);
            Object.assign(DARK_C, darkColours());
            Object.assign(LIGHT_C, lightColours(DARK_C));
            applyDiagramTheme(document.documentElement.classList.contains('light'));
        }
    });

    // Apply the persisted app theme on load (shared localStorage, same origin).
    try { applyDiagramTheme(localStorage.getItem('THEME') === 'LIGHT'); } catch (e) {}

    // When running inside an iframe, notify the parent that we are ready.
    if (window.parent && window.parent !== window) {
        window.parent.postMessage({ type: 'DIAGRAM_READY' }, '*');
        // Hide the loader immediately — diagram starts blank until the user loads data.
        const loader = document.getElementById('loader');
        if (loader) loader.remove();
        return; // Data will arrive via postMessage from the parent.
    }

    // Standalone mode: load from data.json (useful for local dev / preview).
    try {
        const res = await fetch('./data.json');
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const data = await res.json();
        loadDiagramData(data);
    } catch (err) {
        console.error('Failed to load data.json:', err);
        document.querySelector('.loader-text').textContent = `Error: ${err.message}`;
    }
}

init();
