/* eslint-disable */
// Loads a TypeScript file of the panel as CommonJS : its relative imports loaded the same way, `@angular/core` and the
// rest given by `stand` (or nothing). Type-only imports vanish in the transpile.
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');

function transpiled(file) {
    return ts.transpileModule(fs.readFileSync(file, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: file,
    }).outputText;
}

class EventEmitter {
    constructor() { this.sent = []; this.handlers = []; }
    emit(value) { this.sent.push(value); this.handlers.forEach(handler => handler(value)); }
    subscribe(handler) { this.handlers.push(handler); }
}

const decorator = () => target => target;
const ANGULAR = { Component: decorator, Pipe: decorator, NgModule: decorator, Injectable: decorator, Input: () => () => undefined, Output: () => () => undefined, ViewChild: () => () => undefined, HostListener: () => () => undefined, EventEmitter };

function load(relative, stand = {}) {
    const cache = new Map();
    const one = (file) => {
        const resolved = file.endsWith('.ts') ? file : `${file}.ts`;
        if (cache.has(resolved)) return cache.get(resolved);
        const module = { exports: {} };
        cache.set(resolved, module.exports);
        const ask = (id) => {
            if (id === '@angular/core') return ANGULAR;
            if (stand[id]) return stand[id];
            if (id === 'lodash') return require('lodash');
            if (id.startsWith('.')) {
                const next = path.join(path.dirname(resolved), id);
                if (fs.existsSync(`${next}.ts`) || fs.existsSync(next)) return one(next);
            }
            return {};
        };
        new Function('module', 'exports', 'require', transpiled(resolved))(module, module.exports, ask);
        cache.set(resolved, module.exports);
        return module.exports;
    };
    return one(path.join(ROOT, relative));
}

module.exports = { load, ROOT, EventEmitter };
