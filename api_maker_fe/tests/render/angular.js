/* eslint-disable */
// Renders real components of the panel in node : jsdom is the page, the JIT compiler of Angular reads the templates,
// and the modules of PrimeNG are the real ones. A component's TypeScript is transpiled here with its template inlined
// (its styles left out : jsdom lays nothing out) ; the services it asks for are the stand-ins a test gives.
//
// A template which throws while it is drawn (a pipe given what it does not take, a field read on nothing) throws here
// too : the drawing stops where Angular stops it in the browser, so what was left blank is blank here as well.
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');

let started = null;

/** jsdom as the page, then zone.js and Angular with its test bed : once for every test of a file. */
function angular() {
    if (started) return started;
    started = (async () => {
        const { JSDOM, VirtualConsole } = require('jsdom');
        // jsdom reads no `@layer` of CSS (the styles PrimeNG adds) : said once a component, it is not news.
        const virtualConsole = new VirtualConsole();
        virtualConsole.on('jsdomError', (error) => {
            if (!/Could not parse CSS stylesheet/.test(error.message)) console.error(error);
        });
        const dom = new JSDOM('<!doctype html><html class="DARK"><head></head><body></body></html>', { pretendToBeVisual: true, url: 'http://localhost/', virtualConsole });
        const page = dom.window;
        // The global of node is the window : zone.js patches it (its timers, its promises, the EventTarget of jsdom),
        // and what reads `window.x` or `x` finds the same thing. The classes of the page (Node, HTMLElement, Event…)
        // and what the window has (innerWidth, localStorage…) come from jsdom.
        // The events of the page are jsdom's, not the ones node has of its own : an element takes only its own.
        const ofThePage = ['Event', 'EventTarget', 'CustomEvent', 'DOMException'];
        for (const name of Object.getOwnPropertyNames(page)) {
            if ((name in global && !ofThePage.includes(name)) || ['window', 'self', 'top', 'parent', 'frames', 'globalThis'].includes(name)) continue;
            try {
                const value = page[name];
                global[name] = typeof value === 'function' && !/^[A-Z]/.test(name) ? value.bind(page) : value;
            } catch (e) { /* a getter of jsdom which refuses */ }
        }
        const globals = {
            window: global, self: global, document: page.document, navigator: page.navigator, location: page.location,
            getComputedStyle: page.getComputedStyle.bind(page),
            requestAnimationFrame: (done) => setTimeout(() => done(Date.now()), 0),
            cancelAnimationFrame: (id) => clearTimeout(id),
            matchMedia: () => ({ matches: false, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} }),
            scrollTo: () => {},
        };
        // Node has a `navigator` of its own, a getter only.
        for (const [name, value] of Object.entries(globals)) {
            Object.defineProperty(global, name, { value, configurable: true, writable: true });
        }
        const window = global;
        require('reflect-metadata');
        require('zone.js');
        await import('@angular/compiler');
        const core = await import('@angular/core');
        const common = await import('@angular/common');
        const forms = await import('@angular/forms');
        const testing = await import('@angular/core/testing');
        const dynamic = await import('@angular/platform-browser-dynamic/testing');
        testing.TestBed.initTestEnvironment(dynamic.BrowserDynamicTestingModule, dynamic.platformBrowserDynamicTesting(), {
            teardown: { destroyAfterEach: true },
            // An error of a template fails the test, as it breaks the page.
            errorOnUnknownElements: true,
            errorOnUnknownProperties: true,
        });
        return { core, common, forms, testing, window };
    })();
    return started;
}

/** The modules of Angular and PrimeNG a file imports, by their ids : `{ '@angular/core': …, 'primeng/table': … }`. */
async function modules(...ids) {
    const { core, common, forms } = await angular();
    const found = { '@angular/core': core, '@angular/common': common, '@angular/forms': forms };
    for (const id of ids) found[id] = await import(id);
    return found;
}

/** The TypeScript of a component with its template written in it (`templateUrl` → `template`), its styles left out. */
function inlined(file) {
    let source = fs.readFileSync(file, 'utf8');
    source = source.replace(/templateUrl:\s*['"]([^'"]+)['"]/, (_, url) => {
        const html = fs.readFileSync(path.join(path.dirname(file), url), 'utf8');
        return `template: ${JSON.stringify(html)}`;
    });
    source = source.replace(/styleUrls:\s*\[[^\]]*\]/, 'styles: []');
    return ts.transpileModule(source, {
        compilerOptions: {
            module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true,
            emitDecoratorMetadata: true, useDefineForClassFields: false,
        },
        fileName: file,
    }).outputText;
}

/**
 * Loads a file of the panel with the real Angular : `@angular/*` and `primeng/*` are the modules already imported
 * (`modules`), the files it names relatively are loaded the same way, and `stand` gives what a test puts in the place
 * of a file (a service, by the id the file imports it with). Files loaded with the same `cache` share what they load :
 * a part a page finds by its class is then the very class the test declares.
 */
function load(relative, modules, stand = {}, cache = new Map()) {
    const one = (file) => {
        const resolved = file.endsWith('.ts') ? file : `${file}.ts`;
        if (cache.has(resolved)) return cache.get(resolved);
        const module = { exports: {} };
        cache.set(resolved, module.exports);
        const ask = (id) => {
            if (stand[id]) return stand[id];
            if (modules[id]) return modules[id];
            if (id === 'lodash') return require('lodash');
            // Prism and its languages are scripts of their own : the real ones, they set the global Prism.
            if (id === 'prismjs' || id.startsWith('prismjs/')) return require(id);
            if (id.startsWith('.')) {
                const next = path.join(path.dirname(resolved), id);
                if (fs.existsSync(`${next}.ts`) || fs.existsSync(next)) return one(next);
            }
            if (id.startsWith('common/') || id.startsWith('src/')) {
                const next = path.join(ROOT, id);
                if (fs.existsSync(`${next}.ts`)) return one(next);
            }
            return {};
        };
        new Function('module', 'exports', 'require', inlined(resolved))(module, module.exports, ask);
        cache.set(resolved, module.exports);
        return module.exports;
    };
    return one(path.join(ROOT, relative));
}

/** Waits for the timers and the promises of the page : what an answer of a stand-in starts is drawn after it. */
async function settle(fixture, rounds = 3) {
    for (let round = 0; round < rounds; round++) {
        await new Promise((resolve) => setTimeout(resolve, 0));
        fixture.detectChanges();
        await fixture.whenStable();
    }
}

/** The text of an element, its spaces made one. */
function text(element) {
    return (element?.textContent || '').replace(/\s+/g, ' ').trim();
}

/**
 * The words of an element as a person reads them : a space between the texts of its parts. Angular drops the spaces
 * between two elements of a template (the page spaces them with its styles), so `textContent` glues them.
 */
function words(element) {
    if (!element) return '';
    const walker = element.ownerDocument.createTreeWalker(element, 4 /* NodeFilter.SHOW_TEXT */);
    const parts = [];
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const part = node.nodeValue.replace(/\s+/g, ' ').trim();
        if (part) parts.push(part);
    }
    return parts.join(' ');
}

module.exports = { angular, modules, load, settle, text, words, ROOT };
