'use strict';
/*
 * The JavaScript of the engine of an SSR website (`crates/am-ssr/src/engine.rs`, `notes/ssr.md`).
 *
 * It is evaluated once in every engine, before the modules of the website : it gives them `require`, what their
 * compiled JSX calls (`__amj`), the module `am-ssr`, and the steps of a render. What depends on the request is handed
 * to `render` and never kept here : a module of the website is shared by every request its engine renders.
 *
 * The server hands it, before it runs :
 * - `__amHost` : functions of the server (`escape`, `log`, `uuid`, `random`, `mapStack`).
 * - `__amBoot` : what the website is, as JSON (its name, title, settings, the hashes of its public files).
 * Both are taken away from the global object at once.
 */
(function () {
    const host = globalThis.__amHost;
    const boot = JSON.parse(globalThis.__amBoot);
    delete globalThis.__amHost;
    delete globalThis.__amBoot;

    const escape = host.escape;
    const hasOwn = (object, key) => Object.prototype.hasOwnProperty.call(object, key);
    const site = Object.freeze(boot.site || {});
    const assets = boot.assets || {};

    // ---- Values -------------------------------------------------------------------------------------------------

    /** HTML which is written as it is : an element, or what `raw()` was given. */
    class Html {
        constructor(html) {
            this.h = html;
        }
        toString() {
            return this.h;
        }
        toJSON() {
            return this.h;
        }
    }

    /** An address : of the website (`b`, the base path goes in front of it when the answer leaves) or not. */
    class Url {
        constructor(path, based) {
            this.p = path;
            this.b = based;
        }
        toString() {
            return (this.b ? '\0B' : '') + this.p;
        }
        toJSON() {
            return this.toString();
        }
    }

    const isOfSite = (text) => text.charCodeAt(0) === 47 && text.charCodeAt(1) !== 47 && text.charCodeAt(1) !== 92;
    const raw = (html) => (html instanceof Html ? html : new Html(html == null ? '' : String(html)));
    const url = (path) => {
        const text = String(path);
        return new Url(text, isOfSite(text));
    };
    const withoutBase = (path) => new Url(String(path), false);
    const asset = (path) => {
        const text = String(path);
        const hash = assets[text.split('?')[0]];
        return url(hash ? text + (text.includes('?') ? '&' : '?') + 'v=' + hash : text);
    };

    /** Whether an address runs script when it is followed : as a browser reads its scheme. */
    function runsScript(text) {
        let scheme = '';
        for (let index = 0; index < text.length && scheme.length < 11; index++) {
            const code = text.charCodeAt(index);
            if (code <= 32 || code === 127) continue;
            scheme += text[index].toLowerCase();
        }
        return scheme.startsWith('javascript:') || scheme.startsWith('vbscript:');
    }

    const warned = new Set();
    function warnOnce(text) {
        if (warned.has(text)) return;
        warned.add(text);
        host.log('warn', text);
    }

    // ---- What compiled JSX calls (`am_tsc::ssr`) ---------------------------------------------------------------

    /** A child : a text, a number, nothing, HTML, a list of those, or a promise of one. Gives a text or a promise. */
    function c(value) {
        if (typeof value === 'string') return escape(value);
        if (value == null || value === false || value === true) return '';
        if (typeof value === 'number' || typeof value === 'bigint') return '' + value;
        if (value instanceof Html) return value.h;
        if (Array.isArray(value)) {
            let out = '';
            for (let index = 0; index < value.length; index++) {
                const item = c(value[index]);
                if (typeof item !== 'string') return listLater(value, index, out, item);
                out += item;
            }
            return out;
        }
        if (typeof value.then === 'function') return Promise.resolve(value).then(c);
        if (value instanceof Url) return (value.b ? '\0B' : '') + escape(value.p);
        if (value instanceof Date) return escape(value.toISOString());
        return escape(String(value));
    }

    function listLater(list, from, done, first) {
        const rest = [first];
        for (let index = from + 1; index < list.length; index++) rest.push(c(list[index]));
        return Promise.all(rest).then((items) => done + items.join(''));
    }

    /** The texts of a template with its values in the holes : HTML, or a promise of it when a value is one. */
    function t(texts, values) {
        let out = texts[0];
        for (let index = 0; index < values.length; index++) {
            const value = values[index];
            if (typeof value !== 'string') return tLater(texts, values);
            out += value + texts[index + 1];
        }
        return new Html(out);
    }

    function tLater(texts, values) {
        return Promise.all(values).then((written) => {
            let out = texts[0];
            for (let index = 0; index < written.length; index++) out += written[index] + texts[index + 1];
            return new Html(out);
        });
    }

    const attribute = (name, text) => ' ' + name + '="' + escape(text) + '"';

    /** An attribute. */
    function a(name, value) {
        if (value == null || value === false) return '';
        if (value === true) return ' ' + name;
        switch (typeof value) {
            case 'string':
                return ' ' + name + '="' + escape(value) + '"';
            case 'number':
            case 'bigint':
                return ' ' + name + '="' + value + '"';
            case 'function':
            case 'symbol':
                return '';
        }
        if (name === 'class') {
            const text = classes(value);
            return text ? attribute(name, text) : '';
        }
        if (name === 'style') {
            const text = styles(value);
            return text ? attribute(name, text) : '';
        }
        if (value instanceof Url) return ' ' + name + '="' + (value.b ? '\0B' : '') + escape(value.p) + '"';
        if (value instanceof Html) return attribute(name, value.h);
        if (value instanceof Date) return attribute(name, value.toISOString());
        // An object is written as its JSON : `x-data={{ open: false }}`, `data-item={item}`.
        return attribute(name, JSON.stringify(value));
    }

    /** An attribute which is an address : the base path in front of an address of the website, no script. */
    function u(name, value) {
        if (value == null || value === false) return '';
        if (value === true) return ' ' + name;
        if (value instanceof Url) return ' ' + name + '="' + (value.b ? '\0B' : '') + escape(value.p) + '"';
        if (typeof value === 'function' || typeof value === 'symbol') return '';
        let text = typeof value === 'string' ? value : String(value);
        if (runsScript(text)) {
            warnOnce('A `javascript:` address was written in `' + name + '` : it is refused (#unsafe-url).');
            text = '#unsafe-url';
        }
        return ' ' + name + '="' + (isOfSite(text) ? '\0B' : '') + escape(text) + '"';
    }

    /** The content of `<script>` and `<style>` : not escaped, and it can not end its element. */
    function r(value, tag) {
        if (value == null || value === false || value === true) return '';
        const text = value instanceof Html ? value.h : String(value);
        return tag === 'script'
            ? text.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--')
            : text.replace(/<\/(style)/gi, '<\\/$1');
    }

    /** A component, or a tag held in a variable. */
    function k(type, props) {
        if (typeof type === 'function') return type(props);
        if (typeof type === 'string') return e(type, props, props.children);
        throw new TypeError(
            'A JSX element is a tag or a component (a function) : this one is ' +
                (type === null ? 'null' : typeof type) +
                '. Is the name of its import right ?',
        );
    }

    const TAG = /^[a-zA-Z][a-zA-Z0-9-]*(:[a-zA-Z][a-zA-Z0-9-]*)?$/;
    const NAME = /^[^\s"'>\/=\0-\x1f\x7f]+$/;
    const NAMES = {
        className: 'class',
        htmlFor: 'for',
        defaultValue: 'value',
        defaultChecked: 'checked',
        acceptCharset: 'accept-charset',
        httpEquiv: 'http-equiv',
    };
    const ADDRESSES = new Set([
        'href', 'src', 'action', 'formaction', 'poster', 'data', 'xlink:href',
        'hx-get', 'hx-post', 'hx-put', 'hx-patch', 'hx-delete',
    ]);
    const VOID = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);

    /** An element whose attributes are an object : `<div {...props}>`, `<Tag>` of a tag. */
    function e(tag, props, children) {
        if (typeof tag !== 'string' || !TAG.test(tag)) throw new TypeError('"' + tag + '" is no name of an element.');
        let open = '<' + tag;
        let inner;
        let method;
        let action;
        let nonce = false;
        for (const key in props) {
            if (!hasOwn(props, key)) continue;
            const value = props[key];
            if (key === 'children' || key === 'key' || key === 'ref') continue;
            if (key === 'dangerouslySetInnerHTML') {
                inner = value && typeof value.__html === 'string' ? value.__html : '';
                continue;
            }
            if (tag === 'textarea' && (key === 'value' || key === 'defaultValue')) {
                children = value;
                continue;
            }
            const name = NAMES[key] || key;
            if (!NAME.test(name)) continue;
            if (name === 'nonce') nonce = true;
            if (name === 'method') method = value;
            if (name === 'action') action = value;
            open += ADDRESSES.has(name) ? u(name, value) : a(name, value);
        }
        if (tag === 'script' && !nonce) open += ' nonce="\0N"';
        open += '>';
        if (VOID.has(tag)) return new Html(open);
        if (tag === 'form') open += f(method, action);
        const body =
            inner !== undefined ? inner : tag === 'script' || tag === 'style' ? r(children, tag) : c(children);
        if (typeof body !== 'string') return body.then((text) => new Html(open + text + '</' + tag + '>'));
        return new Html(open + body + '</' + tag + '>');
    }

    /** The CSRF field of a form whose method or address is a value : a form which posts to the website. */
    function f(method, action) {
        if (method == null || String(method).toLowerCase() !== 'post') return '';
        if (action != null && action !== false) {
            const text = (action instanceof Url ? action.p : String(action)).trim();
            if (text.startsWith('//') || text.includes('://')) return '';
        }
        return '<input type="hidden" name="_csrf" value="\0C">';
    }

    const J = Object.freeze({
        h: (html) => new Html(html),
        t,
        c,
        a,
        u,
        r,
        k,
        e,
        i: (given) => new Html(given && typeof given.__html === 'string' ? given.__html : ''),
        f,
    });

    // ---- class and style --------------------------------------------------------------------------------------

    function classes(value) {
        if (value == null || value === false || value === true) return '';
        if (typeof value === 'string') return value;
        if (Array.isArray(value)) return value.map(classes).filter(Boolean).join(' ');
        if (typeof value === 'object') return Object.keys(value).filter((key) => value[key]).join(' ');
        return String(value);
    }

    const UNITLESS = new Set([
        'opacity', 'zIndex', 'flex', 'flexGrow', 'flexShrink', 'fontWeight', 'lineHeight', 'order', 'zoom', 'orphans',
        'widows', 'columnCount', 'gridRow', 'gridColumn', 'tabSize', 'fillOpacity', 'strokeOpacity', 'scale',
        'aspectRatio', 'animationIterationCount',
    ]);

    function styles(value) {
        if (value == null || value === false) return '';
        if (typeof value !== 'object') return String(value);
        let out = '';
        for (const key of Object.keys(value)) {
            const item = value[key];
            if (item == null || item === false || item === '') continue;
            const name = key.startsWith('--')
                ? key
                : key.replace(/[A-Z]/g, (letter) => '-' + letter.toLowerCase()).replace(/^ms-/, '-ms-');
            const text = typeof item === 'number' && item !== 0 && !UNITLESS.has(key) ? item + 'px' : String(item);
            out += (out ? ';' : '') + name + ':' + text;
        }
        return out;
    }

    // ---- Answers and what stops a render ------------------------------------------------------------------------

    /** An answer an endpoint, an action or a middleware gives : a body, its status and headers. */
    class Response {
        constructor(body, init) {
            init = init || {};
            this.body = body;
            this.status = init.status || 200;
            this.type = init.type;
            this.headers = headerList(init.headers);
        }
    }

    function headerList(headers) {
        if (!headers) return [];
        if (Array.isArray(headers)) return headers.map((pair) => [String(pair[0]), String(pair[1])]);
        return Object.keys(headers).map((name) => [name, String(headers[name])]);
    }

    /** What `redirect()` throws : the render stops and the browser goes to another address. */
    class Redirect {
        constructor(location, status, options) {
            this.location = location instanceof Url ? location.toString() : String(location);
            this.status = status || 302;
            // Another host is taken only when the code says so : `?next=https://evil.example` goes nowhere else.
            this.external = !!(options && options.external);
        }
    }

    /** What `notFound()`, `forbidden()` and `error()` throw : the render stops with this status. */
    class HttpError extends Error {
        constructor(status, message, errors) {
            super(message || REASONS[status] || 'Error');
            this.status = status;
            this.errors = errors;
        }
    }
    Object.defineProperty(HttpError.prototype, 'name', { value: 'HttpError' });

    const REASONS = {
        400: 'Bad request',
        401: 'Please sign in',
        403: 'Forbidden',
        404: 'Not found',
        405: 'Method not allowed',
        409: 'Conflict',
        413: 'Too large',
        422: 'Unprocessable',
        429: 'Too many requests',
        500: 'Server error',
        503: 'Unavailable',
    };

    const isAnswer = (value) => value instanceof Response || value instanceof Redirect;

    // ---- Modules ------------------------------------------------------------------------------------------------

    const factories = Object.create(null);
    const modules = Object.create(null);
    const EXTENSIONS = ['', '.tsx', '.ts', '.jsx', '.js', '.json', '/index.tsx', '/index.ts', '/index.jsx', '/index.js'];

    /** Keeps the function a module of the website is wrapped in, under its path. */
    function define(path, factory) {
        factories[path] = factory;
    }

    function normalize(path) {
        const parts = [];
        for (const part of path.split('/')) {
            if (part === '' || part === '.') continue;
            if (part === '..') {
                if (parts.length === 0) return null;
                parts.pop();
                continue;
            }
            parts.push(part);
        }
        return parts.join('/');
    }

    function resolve(from, specifier) {
        let base;
        if (specifier.startsWith('./') || specifier.startsWith('../')) {
            base = normalize(from.slice(0, from.lastIndexOf('/') + 1) + specifier);
        } else if (specifier.startsWith('@/')) {
            base = normalize(specifier.slice(2));
        } else if (specifier.startsWith('/')) {
            base = normalize(specifier.slice(1));
        } else {
            return null;
        }
        if (base == null) return null;
        for (const extension of EXTENSIONS) if (factories[base + extension]) return base + extension;
        return null;
    }

    function requireFrom(from) {
        return function require(specifier) {
            specifier = String(specifier);
            if (specifier === 'am-ssr') return API;
            if (factories['#' + specifier]) return load('#' + specifier);
            const path = resolve(from, specifier);
            if (path == null) {
                throw new Error(
                    "Cannot find module '" + specifier + "' from '" + from + "'. A file of the website imports the " +
                        "files of the website ('./x', '../x', '@/x'), 'am-ssr' and 'types'.",
                );
            }
            return load(path);
        };
    }

    function load(path) {
        const known = modules[path];
        if (known) return known.exports;
        const factory = factories[path];
        if (!factory) {
            throw new Error("Cannot find module '" + path + "' : the website has no such file, or it does not compile (the problems of the website say why).");
        }
        const module = { id: path, exports: {} };
        modules[path] = module;
        try {
            factory.call(undefined, module.exports, requireFrom(path), module, J);
        } catch (error) {
            delete modules[path];
            throw error;
        }
        return module.exports;
    }

    // ---- Helpers of the module `am-ssr` -----------------------------------------------------------------------

    /** JSON for a `<script>` of the page : it can not end the element. */
    const serialize = (value) =>
        JSON.stringify(value === undefined ? null : value)
            .replace(/</g, '\\u003c')
            .replace(/>/g, '\\u003e')
            .replace(/&/g, '\\u0026')
            .replace(/\u2028/g, '\\u2028')
            .replace(/\u2029/g, '\\u2029');

    const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
    const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
    const pad = (number, size) => String(number).padStart(size || 2, '0');

    function toDate(value) {
        if (value instanceof Date) return value;
        if (value && typeof value === 'object' && value.$date !== undefined) return toDate(value.$date);
        if (typeof value === 'number' || typeof value === 'string') return new Date(value);
        return new Date(NaN);
    }

    /**
     * A date as a pattern writes it : `YYYY-MM-DD`, `D MMM YYYY`, `dddd, MMMM D`, `HH:mm`, `h:mm A`. Text between
     * brackets is written as it is (`[at] HH:mm`). In UTC, unless `{ utc: false }` asks for the time of the server or
     * `{ offsetMinutes }` names another zone.
     */
    function formatDate(value, pattern, options) {
        const date = toDate(value);
        if (isNaN(date.getTime())) return '';
        options = options || {};
        const utc = options.utc !== false;
        const shifted = new Date(date.getTime() + (options.offsetMinutes || 0) * 60000);
        const part = (name) => shifted[(utc ? 'getUTC' : 'get') + name]();
        const year = part('FullYear');
        const month = part('Month');
        const day = part('Date');
        const weekday = part('Day');
        const hours = part('Hours');
        const minutes = part('Minutes');
        const seconds = part('Seconds');
        const millis = part('Milliseconds');
        const tokens = /\[([^\]]*)]|YYYY|YY|MMMM|MMM|MM|M|DD|D|dddd|ddd|HH|H|hh|h|mm|m|ss|s|SSS|A|a/g;
        return String(pattern || 'YYYY-MM-DD').replace(tokens, (token, literal) => {
            if (literal !== undefined) return literal;
            switch (token) {
                case 'YYYY': return String(year);
                case 'YY': return pad(year % 100);
                case 'MMMM': return MONTHS[month];
                case 'MMM': return MONTHS[month].slice(0, 3);
                case 'MM': return pad(month + 1);
                case 'M': return String(month + 1);
                case 'DD': return pad(day);
                case 'D': return String(day);
                case 'dddd': return DAYS[weekday];
                case 'ddd': return DAYS[weekday].slice(0, 3);
                case 'HH': return pad(hours);
                case 'H': return String(hours);
                case 'hh': return pad(hours % 12 || 12);
                case 'h': return String(hours % 12 || 12);
                case 'mm': return pad(minutes);
                case 'm': return String(minutes);
                case 'ss': return pad(seconds);
                case 's': return String(seconds);
                case 'SSS': return pad(millis, 3);
                case 'A': return hours < 12 ? 'AM' : 'PM';
                case 'a': return hours < 12 ? 'am' : 'pm';
            }
            return token;
        });
    }

    /** A number with its thousands apart : `formatNumber(1234.5, { decimals: 2 })` is `1,234.50`. */
    function formatNumber(value, options) {
        const number = Number(value);
        if (!isFinite(number)) return '';
        options = options || {};
        const decimals = options.decimals != null ? options.decimals : Number.isInteger(number) ? 0 : 2;
        const fixed = Math.abs(number).toFixed(decimals);
        const [whole, fraction] = fixed.split('.');
        const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, options.thousands != null ? options.thousands : ',');
        const sign = number < 0 && Number(fixed) !== 0 ? '-' : '';
        return sign + grouped + (fraction ? (options.decimal != null ? options.decimal : '.') + fraction : '');
    }

    const CURRENCIES = {
        USD: ['$', 2], EUR: ['€', 2], GBP: ['£', 2], INR: ['₹', 2], JPY: ['¥', 0], CNY: ['¥', 2], AUD: ['A$', 2],
        CAD: ['CA$', 2], CHF: ['CHF ', 2], BRL: ['R$', 2], MXN: ['MX$', 2], KRW: ['₩', 0], RUB: ['₽', 2],
        SGD: ['S$', 2], HKD: ['HK$', 2], NZD: ['NZ$', 2], SEK: ['kr ', 2], ZAR: ['R ', 2], AED: ['AED ', 2],
        SAR: ['SAR ', 2], TRY: ['₺', 2], PLN: ['zł ', 2], THB: ['฿', 2], IDR: ['Rp ', 0], NGN: ['₦', 2],
    };

    /** An amount of money : `formatCurrency(1234.5, 'USD')` is `$1,234.50`. */
    function formatCurrency(value, currency, options) {
        options = options || {};
        const code = String(currency || 'USD').toUpperCase();
        const known = CURRENCIES[code];
        const symbol = options.symbol != null ? options.symbol : known ? known[0] : code + ' ';
        const decimals = options.decimals != null ? options.decimals : known ? known[1] : 2;
        const number = Number(value);
        if (!isFinite(number)) return '';
        const text = formatNumber(Math.abs(number), Object.assign({}, options, { decimals }));
        return (number < 0 ? '-' : '') + symbol + text;
    }

    /** How long ago a date was, or how far ahead it is : `5 minutes ago`, `in 2 days`, `just now`. */
    function timeAgo(value, now) {
        const date = toDate(value);
        if (isNaN(date.getTime())) return '';
        const seconds = Math.round(((now != null ? toDate(now).getTime() : Date.now()) - date.getTime()) / 1000);
        const ahead = seconds < 0;
        const span = Math.abs(seconds);
        if (span < 45) return 'just now';
        const units = [['year', 31536000], ['month', 2592000], ['week', 604800], ['day', 86400], ['hour', 3600], ['minute', 60]];
        for (const [name, size] of units) {
            const count = Math.round(span / size);
            if (count >= 1 && span >= size * 0.75) {
                const said = count + ' ' + name + (count === 1 ? '' : 's');
                return ahead ? 'in ' + said : said + ' ago';
            }
        }
        return 'just now';
    }

    /** A text as a part of an address : `Hello, World !` is `hello-world`. */
    const slugify = (text) =>
        String(text == null ? '' : text)
            .normalize('NFD')
            .replace(/[̀-ͯ]/g, '')
            .toLowerCase()
            .replace(/[^a-z0-9]+/g, '-')
            .replace(/^-+|-+$/g, '');

    /** A text cut to a length, with `…` where it was cut. */
    const truncate = (text, length, more) => {
        const value = String(text == null ? '' : text);
        const end = more == null ? '…' : String(more);
        return value.length <= length ? value : value.slice(0, Math.max(0, length - end.length)).trimEnd() + end;
    };

    /**
     * The pages of a list : `paginate({ page: 3, perPage: 20, total: 412 })` gives `skip` and `limit` for the query, the
     * page before and after, and the numbers to show (`items` : `[1, '…', 2, 3, 4, '…', 21]`).
     */
    function paginate(options) {
        const perPage = Math.max(1, Math.floor(Number(options.perPage) || 20));
        const total = Math.max(0, Math.floor(Number(options.total) || 0));
        const pages = Math.max(1, Math.ceil(total / perPage));
        const page = Math.min(pages, Math.max(1, Math.floor(Number(options.page) || 1)));
        const around = options.window != null ? options.window : 1;
        const items = [];
        for (let number = 1; number <= pages; number++) {
            if (number === 1 || number === pages || Math.abs(number - page) <= around) items.push(number);
            else if (items[items.length - 1] !== '…') items.push('…');
        }
        return {
            page, perPage, total, pages, items,
            skip: (page - 1) * perPage,
            limit: perPage,
            hasPrevious: page > 1,
            hasNext: page < pages,
            previous: page > 1 ? page - 1 : null,
            next: page < pages ? page + 1 : null,
        };
    }

    // ---- What QuickJS lacks of the web --------------------------------------------------------------------------

    const encodeForm = (text) =>
        encodeURIComponent(text).replace(/%20/g, '+').replace(/[!'()~]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase());
    const decodeForm = (text) => {
        try {
            return decodeURIComponent(text.replace(/\+/g, ' '));
        } catch {
            return text;
        }
    };

    class URLSearchParams {
        constructor(init) {
            this._list = [];
            if (init == null) return;
            if (typeof init === 'string') {
                for (const part of (init.startsWith('?') ? init.slice(1) : init).split('&')) {
                    if (!part) continue;
                    const at = part.indexOf('=');
                    this._list.push(at < 0 ? [decodeForm(part), ''] : [decodeForm(part.slice(0, at)), decodeForm(part.slice(at + 1))]);
                }
            } else if (init instanceof URLSearchParams) {
                this._list = init._list.map((pair) => pair.slice());
            } else if (typeof init[Symbol.iterator] === 'function') {
                for (const [name, value] of init) this.append(name, value);
            } else if (typeof init === 'object') {
                for (const name of Object.keys(init)) {
                    const value = init[name];
                    if (Array.isArray(value)) for (const item of value) this.append(name, item);
                    else if (value !== undefined) this.append(name, value);
                }
            }
        }
        append(name, value) { this._list.push([String(name), String(value)]); }
        delete(name) { this._list = this._list.filter((pair) => pair[0] !== name); }
        get(name) { const found = this._list.find((pair) => pair[0] === name); return found ? found[1] : null; }
        getAll(name) { return this._list.filter((pair) => pair[0] === name).map((pair) => pair[1]); }
        has(name) { return this._list.some((pair) => pair[0] === name); }
        set(name, value) {
            const at = this._list.findIndex((pair) => pair[0] === name);
            if (at < 0) return this.append(name, value);
            this._list[at][1] = String(value);
            this._list = this._list.filter((pair, index) => index <= at || pair[0] !== name);
        }
        sort() { this._list.sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0)); }
        forEach(callback, self) { for (const [name, value] of this._list) callback.call(self, value, name, this); }
        keys() { return this._list.map((pair) => pair[0])[Symbol.iterator](); }
        values() { return this._list.map((pair) => pair[1])[Symbol.iterator](); }
        entries() { return this._list.map((pair) => pair.slice())[Symbol.iterator](); }
        [Symbol.iterator]() { return this.entries(); }
        get size() { return this._list.length; }
        toString() { return this._list.map(([name, value]) => encodeForm(name) + '=' + encodeForm(value)).join('&'); }
    }

    const URL_PARTS = /^([a-zA-Z][a-zA-Z0-9+.-]*:)(?:\/\/(?:([^:@\/?#]*)(?::([^@\/?#]*))?@)?(\[[^\]]*\]|[^:\/?#]*)(?::(\d*))?)?([^?#]*)(\?[^#]*)?(#.*)?$/;
    const DEFAULT_PORTS = { 'http:': '80', 'https:': '443', 'ws:': '80', 'wss:': '443', 'ftp:': '21' };

    class URL {
        constructor(input, base) {
            let text = String(input).trim();
            let parts = URL_PARTS.exec(text);
            if (!parts || (!parts[4] && DEFAULT_PORTS[parts[1].toLowerCase()] !== undefined)) {
                if (base === undefined) throw new TypeError('Invalid URL: ' + text);
                const from = base instanceof URL ? base : new URL(base);
                if (text.startsWith('//')) text = from.protocol + text;
                else if (text.startsWith('/')) text = from.origin + text;
                else if (text.startsWith('?')) text = from.origin + from.pathname + text;
                else if (text.startsWith('#')) text = from.origin + from.pathname + from.search + text;
                else if (text === '') text = from.origin + from.pathname + from.search;
                else text = from.origin + from.pathname.slice(0, from.pathname.lastIndexOf('/') + 1) + text;
                parts = URL_PARTS.exec(text);
                if (!parts) throw new TypeError('Invalid URL: ' + input);
            }
            this.protocol = parts[1].toLowerCase();
            this.username = parts[2] || '';
            this.password = parts[3] || '';
            this.hostname = (parts[4] || '').toLowerCase();
            const port = parts[5] || '';
            this.port = DEFAULT_PORTS[this.protocol] === port ? '' : port;
            let path = parts[6] || '';
            if (this.hostname && !path.startsWith('/')) path = '/' + path;
            const segments = [];
            for (const segment of path.split('/').slice(1)) {
                if (segment === '..') segments.pop();
                else if (segment !== '.') segments.push(segment);
            }
            this.pathname = this.hostname ? '/' + segments.join('/') : path;
            this.searchParams = new URLSearchParams(parts[7] || '');
            this.hash = parts[8] && parts[8] !== '#' ? parts[8] : '';
        }
        get host() { return this.hostname + (this.port ? ':' + this.port : ''); }
        get origin() { return this.hostname ? this.protocol + '//' + this.host : 'null'; }
        get search() { const text = this.searchParams.toString(); return text ? '?' + text : ''; }
        set search(value) { this.searchParams = new URLSearchParams(String(value)); }
        get href() {
            const credentials = this.username ? this.username + (this.password ? ':' + this.password : '') + '@' : '';
            return this.protocol + (this.hostname ? '//' + credentials + this.host : '') + this.pathname + this.search + this.hash;
        }
        toString() { return this.href; }
        toJSON() { return this.href; }
    }

    const BASE64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';

    function btoa(text) {
        text = String(text);
        let out = '';
        for (let index = 0; index < text.length; index += 3) {
            const codes = [text.charCodeAt(index), text.charCodeAt(index + 1), text.charCodeAt(index + 2)];
            for (const code of codes) if (code > 255) throw new Error('btoa : a character is outside of Latin1.');
            const [first, second, third] = codes;
            out += BASE64[first >> 2] + BASE64[((first & 3) << 4) | (second >> 4 || 0)];
            out += isNaN(second) ? '=' : BASE64[((second & 15) << 2) | (third >> 6 || 0)];
            out += isNaN(third) ? '=' : BASE64[third & 63];
        }
        return out;
    }

    function atob(text) {
        text = String(text).replace(/[\t\n\f\r ]/g, '').replace(/=+$/, '');
        let out = '';
        let bits = 0;
        let count = 0;
        for (const letter of text) {
            const value = BASE64.indexOf(letter);
            if (value < 0) throw new Error('atob : the text is no Base64.');
            bits = (bits << 6) | value;
            count += 6;
            if (count >= 8) {
                count -= 8;
                out += String.fromCharCode((bits >> count) & 255);
            }
        }
        return out;
    }

    class TextEncoder {
        get encoding() { return 'utf-8'; }
        encode(text) {
            const bytes = [];
            for (const letter of String(text === undefined ? '' : text)) {
                const code = letter.codePointAt(0);
                if (code < 0x80) bytes.push(code);
                else if (code < 0x800) bytes.push(0xc0 | (code >> 6), 0x80 | (code & 63));
                else if (code < 0x10000) bytes.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
                else bytes.push(0xf0 | (code >> 18), 0x80 | ((code >> 12) & 63), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
            }
            return new Uint8Array(bytes);
        }
    }

    class TextDecoder {
        get encoding() { return 'utf-8'; }
        decode(bytes) {
            if (!bytes) return '';
            const view = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes.buffer || bytes);
            let out = '';
            for (let index = 0; index < view.length; ) {
                const first = view[index++];
                let code = first;
                if (first >= 0xf0) code = ((first & 7) << 18) | ((view[index++] & 63) << 12) | ((view[index++] & 63) << 6) | (view[index++] & 63);
                else if (first >= 0xe0) code = ((first & 15) << 12) | ((view[index++] & 63) << 6) | (view[index++] & 63);
                else if (first >= 0xc0) code = ((first & 31) << 6) | (view[index++] & 63);
                out += String.fromCodePoint(code);
            }
            return out;
        }
    }

    const crypto = Object.freeze({
        randomUUID: () => host.uuid(),
        getRandomValues(array) {
            const bytes = host.random(array.byteLength);
            new Uint8Array(array.buffer, array.byteOffset, array.byteLength).set(bytes);
            return array;
        },
    });

    function said(values) {
        return values
            .map((value) => {
                if (typeof value === 'string') return value;
                if (value instanceof Error) return value.stack ? host.mapStack(String(value.stack)) : String(value);
                try {
                    return JSON.stringify(value);
                } catch {
                    return String(value);
                }
            })
            .join(' ');
    }

    const console = Object.freeze({
        log: (...values) => host.log('info', said(values)),
        info: (...values) => host.log('info', said(values)),
        debug: (...values) => host.log('debug', said(values)),
        warn: (...values) => host.log('warn', said(values)),
        error: (...values) => host.log('error', said(values)),
    });

    const globals = {
        URL,
        URLSearchParams,
        TextEncoder,
        TextDecoder,
        atob,
        btoa,
        crypto,
        console,
        structuredClone: (value) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value))),
        queueMicrotask: (callback) => {
            Promise.resolve().then(callback);
        },
    };
    for (const name of Object.keys(globals)) {
        Object.defineProperty(globalThis, name, { value: globals[name], writable: true, configurable: true, enumerable: false });
    }

    // ---- The module `am-ssr` -------------------------------------------------------------------------------------

    const API = {
        raw,
        url,
        withoutBase,
        asset,
        serialize,
        escape: (text) => escape(String(text == null ? '' : text)),
        classNames: (...values) => classes(values),
        formatDate,
        formatNumber,
        formatCurrency,
        timeAgo,
        slugify,
        truncate,
        paginate,
        Fragment: (props) => props.children,
        Html,
        Url,
        Response,
        Redirect,
        HttpError,
        json: (data, init) => new Response(data, Object.assign({}, init, { type: 'json' })),
        text: (body, init) => new Response(String(body), Object.assign({}, init, { type: 'text' })),
        redirect: (location, status, options) => {
            throw new Redirect(location, status, options);
        },
        notFound: (message) => {
            throw new HttpError(404, message);
        },
        forbidden: (message) => {
            throw new HttpError(403, message);
        },
        error: (status, message) => {
            throw new HttpError(status, message);
        },
        definePage: (config) => config,
        defineSite: (config) => config,
        site,
    };
    API.default = API;
    Object.freeze(API);

    // ---- The context of a render (`ctx`) ------------------------------------------------------------------------

    const DATA_METHODS = [
        'getAll', 'getById', 'query', 'count', 'distinct', 'distinctQuery', 'aggregate', 'saveSingleOrMultiple',
        'masterSave', 'arrayOperations', 'updateById', 'updateMany', 'replaceById', 'removeById', 'removeByQuery',
    ];

    function dataApi(prefix, invoke) {
        const api = {};
        for (const name of DATA_METHODS) api[name] = (...args) => invoke(prefix + '.' + name, args);
        const generated = {};
        for (const name of DATA_METHODS) generated[name + 'Gen'] = (...args) => invoke(prefix + '.gen.' + name + 'Gen', args);
        api.gen = Object.freeze(generated);
        return Object.freeze(api);
    }

    /** `g.sys` as a chain of names : `ctx.sys.system.getToken(...)` calls `sys.system.getToken`. */
    function sysOf(invoke, path) {
        return new Proxy(function () {}, {
            get(_, key) {
                if (typeof key !== 'string' || key === 'then') return undefined;
                return sysOf(invoke, path ? path + '.' + key : key);
            },
            apply(_, __, args) {
                return invoke('sys.' + path, args);
            },
        });
    }

    /** What the server answered a call with : JSON, or the error it refused it with. */
    function answered(text) {
        return text === '' || text === undefined ? undefined : JSON.parse(text);
    }

    function refused(text) {
        let error;
        try {
            error = JSON.parse(text);
        } catch {
            error = { status: 500, message: String(text) };
        }
        const thrown = new HttpError(error.status || 500, error.message || 'The server refused the call.', error.errors);
        thrown.code = error.code;
        throw thrown;
    }

    function contextOf(req, call, state) {
        const invoke = (operation, args) => call(operation, JSON.stringify(args === undefined ? [] : args)).then(answered, refused);
        // What differs from one visitor to the next : a page which reads it is not kept for everyone.
        const personal = (value) => {
            state.personal = true;
            return value;
        };
        const headers = Object.freeze(Object.assign({}, req.headers || {}));
        const cookies = Object.freeze({
            get: (name) => personal(hasOwn(req.cookies, name) ? req.cookies[name] : undefined),
            all: () => personal(Object.assign({}, req.cookies)),
            set: (name, value, options) => {
                state.cookies.push(Object.assign({}, options || {}, { name: String(name), value: String(value) }));
            },
            delete: (name, options) => {
                state.cookies.push(Object.assign({}, options || {}, { name: String(name), value: '', maxAge: 0 }));
            },
        });
        const cache = Object.freeze({
            get: (key) => invoke('cache.get', [String(key)]),
            set: (key, value, seconds) => invoke('cache.set', [String(key), value, seconds]),
            remove: (key) => invoke('cache.remove', [String(key)]),
            async getOrSet(key, seconds, make) {
                // What is made while the key is set or removed can be what was there before : `written` says which writing of
                // the key it was begun after, and the server keeps it only when no other one came since.
                const [known, written] = (await invoke('cache.find', [String(key)])) || [];
                if (known !== undefined && known !== null) return known;
                const made = await make();
                await invoke('cache.keep', [String(key), made, seconds, written]);
                return made;
            },
        });
        const auth = Object.freeze({
            get user() {
                return state.user;
            },
            get isLoggedIn() {
                return state.user != null;
            },
            get groups() {
                return (state.user && state.user.groups) || [];
            },
            hasGroup: (...names) => names.some((name) => auth.groups.includes(name)),
            login: (options) =>
                invoke('auth.login', [options]).then((user) => {
                    state.user = user || null;
                    return state.user;
                }),
            logout: () =>
                invoke('auth.logout', []).then(() => {
                    state.user = null;
                }),
            setToken: (kind, token) =>
                invoke('auth.setToken', [{ kind, token }]).then((user) => {
                    state.user = user || null;
                    return state.user;
                }),
        });
        const ctx = {
            method: req.method,
            url: req.url,
            path: req.path,
            params: req.params || {},
            query: req.query || {},
            get headers() {
                return personal(headers);
            },
            body: req.body,
            form: req.body && typeof req.body === 'object' && !Array.isArray(req.body) ? req.body : {},
            files: req.files || [],
            get ip() {
                return personal(req.ip);
            },
            get locale() {
                return personal(req.locale);
            },
            get csrf() {
                return personal(req.csrf);
            },
            dev: !!req.dev,
            site: Object.freeze({ name: site.name, title: site.title, base: req.base, origin: req.origin }),
            get user() {
                return state.user;
            },
            auth,
            cookies,
            cache,
            flashes: req.flash || [],
            flash(type, text) {
                if (text === undefined) {
                    text = type;
                    type = 'info';
                }
                state.flash.push({ type: String(type), text: String(text) });
            },
            status(code) {
                state.status = code;
                return ctx;
            },
            setHeader(name, value) {
                state.headers.push([String(name), String(value)]);
                return ctx;
            },
            redirect(location, status, options) {
                throw new Redirect(location, status, options);
            },
            notFound(message) {
                throw new HttpError(404, message);
            },
            forbidden(message) {
                throw new HttpError(403, message);
            },
            unauthorized(message) {
                throw new HttpError(401, message);
            },
            error(status, message) {
                throw new HttpError(status, message);
            },
            json: (data, status) => new Response(data, { status, type: 'json' }),
            text: (body, status) => new Response(String(body), { status, type: 'text' }),
            html: (body, status) => new Response(raw(body), { status, type: 'html' }),
            link: url,
            asset,
            withoutBase,
            db: dataApi('db', invoke),
            api: Object.freeze({
                db: dataApi('api.db', invoke),
                customApi: (path, options) => invoke('api.custom', [String(path), options || {}]),
            }),
            sys: sysOf(invoke, ''),
            fetch: (address, options) => invoke('fetch', [String(address), options || {}]),
            revalidate: (...tags) => invoke('pages.revalidate', [tags.flat().map(String)]),
            log: (...values) => host.log('info', said(values)),
        };
        return Object.freeze(ctx);
    }

    // ---- A render -------------------------------------------------------------------------------------------------

    /**
     * Renders what `request` asks (the JSON the server wrote : `engine.rs`). `call` asks the server (`ctx.db`,
     * `ctx.auth`...) : a function of this render alone. Gives `[meta, body]` : the JSON of what the answer is, and its
     * body.
     */
    async function render(request, call) {
        const req = JSON.parse(request);
        const state = { status: 200, headers: [], cookies: [], head: '', flash: [], user: req.user || null, error: null, personal: false };
        const ctx = contextOf(req, call, state);
        let out;
        try {
            out = await run(req, ctx, state);
        } catch (error) {
            out = await failed(req, ctx, state, error);
        }
        return finish(req, state, out);
    }

    async function run(req, ctx, state) {
        // The server refused the request before the code (who may open the page, its CSRF token) : the page of the
        // error answers, in its layouts.
        if (req.kind === 'error') throw new HttpError(req.status || 500, req.message);
        for (const path of req.middlewares || []) {
            const module = load(path);
            const middleware = typeof module.middleware === 'function' ? module.middleware : module.default;
            if (typeof middleware !== 'function') continue;
            const result = await middleware(ctx);
            if (result != null) return result;
        }
        for (const path of req.checks || []) {
            const config = load(path).config;
            const check = config && config.access && config.access.check;
            if (typeof check === 'function' && !(await check(ctx))) {
                // Nobody knows right now who the visitor is (the database of its users is away).
                if (req.unread) throw new HttpError(503, req.unread);
                throw state.user == null
                    ? new HttpError(401, 'Please sign in to open this page.')
                    : new HttpError(403, 'This page is not open to you.');
            }
        }
        if (req.kind === 'endpoint') return endpoint(req, ctx);
        if (req.kind === 'notFound') throw new HttpError(404, 'This page does not exist.');
        return page(req, ctx, state);
    }

    const HTTP_METHODS = ['GET', 'HEAD', 'POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS'];

    async function endpoint(req, ctx) {
        const module = load(req.file);
        let handler = module[req.method];
        if (typeof handler !== 'function' && req.method === 'HEAD') handler = module.GET;
        if (typeof handler !== 'function') handler = module.ALL;
        if (typeof handler !== 'function') {
            const allowed = HTTP_METHODS.filter((method) => typeof module[method] === 'function');
            const error = new HttpError(405, 'This endpoint answers ' + (allowed.join(', ') || 'no method') + ', not ' + req.method + '.');
            error.headers = [['allow', allowed.join(', ')]];
            throw error;
        }
        return handler(ctx);
    }

    async function page(req, ctx, state) {
        const module = load(req.file);
        let actionData;
        if (req.method !== 'GET' && req.method !== 'HEAD') {
            if (typeof module.action !== 'function') {
                throw new HttpError(405, 'This page takes no form : a page which takes one exports an `action`.');
            }
            const result = await module.action(ctx);
            if (isAnswer(result)) return result;
            actionData = result;
        }
        return renderPage(req.file, req.layouts || [], ctx, state, { params: ctx.params, actionData }, false);
    }

    /** A page in its layouts : the loaders all at once, the head, the page, then each layout around it. */
    async function renderPage(file, layoutFiles, ctx, state, props, forError) {
        const module = load(file);
        const layouts = layoutFiles.map(load);
        const loaders = layouts.map((layout) => layout.loader);
        if (!forError) loaders.push(module.loader);
        const datas = await Promise.all(
            loaders.map((loader) => {
                if (typeof loader !== 'function') return undefined;
                // The page of an error renders without what its layouts failed to load.
                return forError ? Promise.resolve().then(() => loader(ctx)).catch(() => undefined) : loader(ctx);
            }),
        );
        for (const data of datas) if (isAnswer(data)) return data;
        const data = forError ? undefined : datas[datas.length - 1];
        state.head = await headOf(ctx, layouts.concat([module]), datas.concat(forError ? [undefined] : []), props);
        const Page = module.default;
        if (typeof Page !== 'function') {
            throw new Error(file + ' exports no component : a page is `export default function Page(props) { return <main>…</main>; }`.');
        }
        let html = await toHtml(Page(Object.assign({ data, ctx }, props)));
        for (let index = layouts.length - 1; index >= 0; index--) {
            const Layout = layouts[index].default;
            if (typeof Layout !== 'function') continue;
            html = await toHtml(Layout({ children: new Html(html), data: datas[index], ctx, error: props.error }));
        }
        return new Html(html);
    }

    async function toHtml(value) {
        const written = c(await value);
        return typeof written === 'string' ? written : await written;
    }

    /** The head of a page, from the settings and the `head` of its layouts and of itself : the page wins. */
    async function headOf(ctx, modules, datas, props) {
        let title;
        let description;
        let image;
        let robots = site.noIndex ? 'noindex' : undefined;
        let canonical;
        let extra = '';
        const meta = [];
        const links = [];
        for (let index = 0; index < modules.length; index++) {
            const module = modules[index];
            const data = datas[index];
            const config = module.config || {};
            const value = (given) => (typeof given === 'function' ? given(data, ctx) : given);
            if (config.title != null) title = value(config.title);
            if (config.description != null) description = value(config.description);
            if (config.image != null) image = value(config.image);
            if (config.index === false) robots = 'noindex';
            if (config.canonical != null) canonical = value(config.canonical);
            if (typeof module.head === 'function') {
                const head = await module.head(Object.assign({ data, ctx }, props));
                if (head instanceof Html) extra += head.h;
                else if (head && typeof head === 'object') {
                    if (head.title != null) title = head.title;
                    if (head.description != null) description = head.description;
                    if (head.image != null) image = head.image;
                    if (head.canonical != null) canonical = head.canonical;
                    if (head.index === false) robots = 'noindex';
                    for (const item of head.meta || []) meta.push(item);
                    for (const item of head.links || []) links.push(item);
                }
            }
        }
        if (props && props.error && title == null) title = props.error.status + ' · ' + (REASONS[props.error.status] || 'Error');
        let out = '';
        const shown = title != null ? (site.titleTemplate ? String(site.titleTemplate).replace('%s', title) : String(title)) : site.title;
        if (shown) out += '<title>' + escape(String(shown)) + '</title>';
        if (description) out += '<meta name="description" content="' + escape(String(description)) + '">';
        if (robots) out += '<meta name="robots" content="' + robots + '">';
        if (shown) out += '<meta property="og:title" content="' + escape(String(title != null ? title : shown)) + '">';
        if (description) out += '<meta property="og:description" content="' + escape(String(description)) + '">';
        if (image) {
            const address = image instanceof Url ? image : url(image);
            const absolute = address.b ? ctx.site.origin + '\0B' + escape(address.p) : escape(address.p);
            out += '<meta property="og:image" content="' + absolute + '"><meta name="twitter:card" content="summary_large_image">';
        }
        if (canonical) {
            const address = canonical instanceof Url ? canonical : url(canonical);
            out += '<link rel="canonical" href="' + (address.b ? ctx.site.origin + '\0B' : '') + escape(address.p) + '">';
        }
        for (const item of meta) {
            let tag = '<meta';
            for (const name of Object.keys(item)) tag += a(name, item[name]);
            out += tag + '>';
        }
        for (const item of links) {
            let tag = '<link';
            for (const name of Object.keys(item)) tag += ADDRESSES.has(name) ? u(name, item[name]) : a(name, item[name]);
            out += tag + '>';
        }
        return out + extra;
    }

    const statusOf = (error) => {
        const status = error && typeof error.status === 'number' ? error.status : 500;
        return status >= 400 && status < 600 ? status : 500;
    };

    /** What a render which failed answers : a redirect, the page of the error of its folder, or the page of last resort. */
    async function failed(req, ctx, state, error) {
        if (isAnswer(error)) return error;
        const status = statusOf(error);
        const message = error && error.message ? String(error.message) : String(error);
        const stack = error && error.stack ? host.mapStack(String(error.stack)) : '';
        if (status >= 500) state.error = { message, stack };
        const signIn = site.loginPath && req.kind !== 'endpoint' && (req.method === 'GET' || req.method === 'HEAD');
        if (status === 401 && signIn && req.path !== site.loginPath) {
            return new Redirect(site.loginPath + '?next=' + encodeURIComponent(req.url), 302);
        }
        state.status = status;
        state.headers = state.headers.filter((pair) => pair[0].toLowerCase() !== 'cache-control');
        if (error && error.headers) for (const pair of headerList(error.headers)) state.headers.push(pair);
        const shown = status >= 500 && !req.dev ? 'Something went wrong. It is written in the logs of the website.' : message;
        const info = { status, message: shown, stack: req.dev ? stack : undefined, errors: error && error.errors };
        const accept = String((req.headers && req.headers.accept) || '');
        if (req.kind === 'endpoint' || (accept.includes('application/json') && !accept.includes('text/html'))) {
            const body = { success: false, status, message: shown };
            if (info.errors) body.errors = info.errors;
            if (req.dev && stack) body.stack = stack;
            return new Response(body, { status, type: 'json' });
        }
        const file = status === 404 ? req.notFoundPage : req.errorPage;
        const layouts = (status === 404 ? req.notFoundLayouts : req.errorLayouts) || [];
        if (file) {
            try {
                return await renderPage(file, layouts, ctx, state, { error: info }, true);
            } catch (again) {
                if (!state.error) {
                    state.error = { message: String((again && again.message) || again), stack: again && again.stack ? host.mapStack(String(again.stack)) : '' };
                }
            }
        }
        return new Html(lastResort(status, shown, req.dev ? stack : ''));
    }

    function lastResort(status, message, stack) {
        const reason = REASONS[status] || 'Error';
        return (
            '<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">' +
            '<title>' + status + ' · ' + escape(reason) + '</title><style>' +
            'body{margin:0;min-height:100vh;display:grid;place-items:center;font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:#f8fafc;color:#0f172a}' +
            'main{max-width:46rem;padding:2rem}h1{margin:0;font-size:4.5rem;letter-spacing:-.04em;color:#4f46e5}p{font-size:1.15rem;line-height:1.6}' +
            'pre{background:#0f172a;color:#e2e8f0;padding:1rem;border-radius:.6rem;overflow:auto;font-size:.8rem;line-height:1.5}' +
            '@media (prefers-color-scheme:dark){body{background:#0b1020;color:#e2e8f0}}</style></head><body><main><h1>' + status + '</h1><p>' +
            escape(message) + '</p>' + (stack ? '<pre>' + escape(stack) + '</pre>' : '') + '</main></body></html>'
        );
    }

    function finish(req, state, out) {
        let body = '';
        let type = req.kind === 'endpoint' ? 'empty' : 'html';
        let status = state.status;
        let location;
        let external = false;
        if (out instanceof Redirect) {
            status = out.status;
            location = out.location;
            external = out.external;
            type = 'redirect';
        } else {
            let value = out;
            if (out instanceof Response) {
                status = out.status;
                for (const pair of out.headers) state.headers.push(pair);
                value = out.body;
                if (out.type) type = out.type;
            }
            if (type === 'json' && !(value instanceof Html)) {
                body = JSON.stringify(value === undefined ? null : value);
            } else if (value instanceof Html) {
                body = value.h;
                if (type === 'empty' || type === 'text') type = 'html';
            } else if (value === undefined || value === null) {
                body = '';
                if (req.kind === 'endpoint' && status === 200) status = 204;
            } else if (typeof value === 'string') {
                body = value;
                if (req.kind === 'endpoint' && type === 'empty') type = 'text';
            } else {
                body = JSON.stringify(value);
                type = 'json';
            }
        }
        const meta = {
            status,
            type,
            location,
            external,
            headers: state.headers,
            cookies: state.cookies,
            head: state.head,
            flash: state.flash,
            error: state.error,
            personal: state.personal,
        };
        return [JSON.stringify(meta), body];
    }

    // ---- Nothing of the engine is changed by a page -------------------------------------------------------------

    /**
     * The objects of JavaScript itself are frozen : a page can not change them for the pages after it (a polluted
     * `Object.prototype` would be every visitor's). A property of a frozen prototype can still be given to an object
     * of its own (`error.name = 'MyError'`, `obj.toString = …`) : those which code gives its objects are accessors
     * which do that.
     */
    function harden() {
        const overridable = (prototype, names) => {
            for (const name of names) {
                const descriptor = Object.getOwnPropertyDescriptor(prototype, name);
                if (!descriptor || !('value' in descriptor) || !descriptor.writable) continue;
                const value = descriptor.value;
                Object.defineProperty(prototype, name, {
                    get() {
                        return value;
                    },
                    set(given) {
                        if (this === prototype) {
                            throw new TypeError('The objects of JavaScript are shared by every page : ' + name + ' of a prototype can not be changed.');
                        }
                        Object.defineProperty(this, name, { value: given, writable: true, enumerable: true, configurable: true });
                    },
                    enumerable: descriptor.enumerable,
                    configurable: false,
                });
            }
        };
        const errors = [Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError];
        if (typeof AggregateError === 'function') errors.push(AggregateError);
        overridable(Object.prototype, ['constructor', 'toString', 'toLocaleString', 'valueOf', 'hasOwnProperty', 'isPrototypeOf', 'propertyIsEnumerable']);
        for (const kind of errors) overridable(kind.prototype, ['constructor', 'name', 'message', 'toString']);
        overridable(Function.prototype, ['constructor', 'toString']);
        overridable(Array.prototype, ['constructor', 'toString', 'toLocaleString']);
        for (const kind of [Date, RegExp, Map, Set, Promise, Number, String, Boolean, Symbol]) overridable(kind.prototype, ['constructor', 'toString']);
        const roots = [
            Object, Function, Array, String, Number, Boolean, Symbol, Date, RegExp, Map, Set, WeakMap, WeakSet, Promise,
            Proxy, Reflect, JSON, Math, ArrayBuffer, DataView, Int8Array, Uint8Array, Uint8ClampedArray, Int16Array,
            Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array, Html, Url, Response, Redirect, HttpError,
            URL, URLSearchParams, TextEncoder, TextDecoder,
        ].concat(errors);
        for (const name of ['BigInt', 'BigInt64Array', 'BigUint64Array', 'WeakRef', 'FinalizationRegistry', 'Iterator', 'SharedArrayBuffer', 'Atomics']) {
            if (globalThis[name] !== undefined) roots.push(globalThis[name]);
        }
        const freeze = (thing) => {
            if (thing == null || (typeof thing !== 'object' && typeof thing !== 'function')) return;
            Object.freeze(thing);
            if (thing.prototype) Object.freeze(thing.prototype);
        };
        roots.forEach(freeze);
        freeze(Object.getPrototypeOf(Int8Array));
        freeze(Object.getPrototypeOf(function* () {}));
        freeze(Object.getPrototypeOf(Object.getPrototypeOf(function* () {}())));
        freeze(Object.getPrototypeOf(async function () {}));
        freeze(Object.getPrototypeOf(async function* () {}));
        freeze(Object.getPrototypeOf([][Symbol.iterator]()));
        freeze(Object.getPrototypeOf(Object.getPrototypeOf([][Symbol.iterator]())));
        freeze(Object.getPrototypeOf(new Map()[Symbol.iterator]()));
        freeze(Object.getPrototypeOf(new Set()[Symbol.iterator]()));
        freeze(Object.getPrototypeOf(''[Symbol.iterator]()));
    }

    harden();
    Object.defineProperty(globalThis, '__am', {
        value: Object.freeze({ define, render, load }),
        writable: false,
        configurable: false,
        enumerable: false,
    });
})();
