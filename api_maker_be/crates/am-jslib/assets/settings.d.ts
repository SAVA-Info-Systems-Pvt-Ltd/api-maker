// What the settings of an account find when the server runs them : the declarations the code editors of settings are
// given (`POST /api/sites/types/:adminUserId/settings-types`), so that they offer what is here, and nothing else.
//
// Settings are the TypeScript which describes something to the server and runs once, when it is saved : the Basic Info
// of a custom API or of a token generator, the settings of the APIs of a table or of a system API, a schema, the texts
// of an account, a secret. The server runs them itself, in no sandbox (`host.js` and `settings.js` of this folder) :
// they find JavaScript itself, the module `types`, the utility classes of their account which are written in
// TypeScript or JavaScript, and the few things of Node.js declared below. The packages of npm, the other modules of
// Node.js, files and the network are not there : an editor which is given this file knows none of them, and marks
// the code which names one.
//
// Every name declared here is there when settings run, and the modules declared here hold nothing more : a test of
// this crate runs settings which look at each of them (`settings::tests::settings_find_what_their_editors_are_told`).
// A name added to `host.js` is declared here, and the other way.

// ───────────────────────────────────────── bytes ─────────────────────────────────────────

declare module 'buffer' {
    /** How bytes are written as a text, and read from one. */
    export type BufferEncoding = 'utf8' | 'utf-8' | 'hex' | 'base64' | 'base64url' | 'latin1' | 'binary' | 'ascii';

    /** Bytes, with their texts : the `Buffer` of Node.js, as far as settings need it. */
    export interface Buffer extends Uint8Array {
        /** The bytes as a text : UTF-8 unless an encoding is named. */
        toString(encoding?: BufferEncoding, start?: number, end?: number): string;
        /** Whether these are the same bytes. */
        equals(other: Uint8Array): boolean;
        /** What JSON keeps of the bytes : `{ type: 'Buffer', data: [104, 105] }`. */
        toJSON(): { type: 'Buffer'; data: number[] };
    }

    export interface BufferConstructor extends Function {
        readonly prototype: Buffer;
        /** The bytes of a text : UTF-8 unless an encoding is named (`Buffer.from('aGk=', 'base64')`). */
        from(text: string, encoding?: BufferEncoding): Buffer;
        /** A copy of bytes. */
        from(bytes: ArrayBuffer | ArrayBufferView | ArrayLike<number>): Buffer;
        /** `size` bytes, each of them `fill` : 0 when none is given. */
        alloc(size: number, fill?: number | string): Buffer;
        /** Whether a value is a `Buffer`. */
        isBuffer(value: any): value is Buffer;
        /** How many bytes a text is in an encoding (UTF-8 unless one is named), or how many bytes there are. */
        byteLength(value: string | ArrayBuffer | ArrayBufferView, encoding?: BufferEncoding): number;
        /** The bytes of all of them, one after the other. */
        concat(list: Iterable<ArrayLike<number>>): Buffer;
    }

    export const Buffer: BufferConstructor;
}

declare module 'node:buffer' {
    export * from 'buffer';
}

/** Bytes, with their texts : `Buffer.from('hi').toString('base64')`. */
declare const Buffer: import('buffer').BufferConstructor;
type Buffer = import('buffer').Buffer;
type BufferEncoding = import('buffer').BufferEncoding;

// ───────────────────────────────────────── random values and hashes ─────────────────────────────────────────

declare module 'crypto' {
    import { Buffer, BufferEncoding } from 'buffer';

    /** The hashes which are here. */
    export type HashName = 'md5' | 'sha1' | 'sha256' | 'sha384' | 'sha512';

    /** The typed arrays of whole numbers : what random values are written into. */
    export type Integers = Int8Array | Uint8Array | Uint8ClampedArray | Int16Array | Uint16Array | Int32Array | Uint32Array | BigInt64Array | BigUint64Array;

    /** A hash being made : `createHash('sha256').update('a text').digest('hex')`. */
    export interface Hash {
        /** More of what is hashed : a text (UTF-8 unless an encoding is named), or bytes. */
        update(text: string, encoding?: BufferEncoding): this;
        update(bytes: ArrayBufferView | ArrayLike<number>): this;
        /** The hash : its bytes, or their text in the encoding named. */
        digest(): Buffer;
        digest(encoding: 'buffer'): Buffer;
        digest(encoding: BufferEncoding): string;
    }

    /** A hash of what it is given next. */
    export function createHash(algorithm: HashName): Hash;
    /** A hash keyed with `key` (HMAC) of what it is given next. */
    export function createHmac(algorithm: HashName, key: string | ArrayBufferView | ArrayLike<number>): Hash;
    /** `size` random bytes of the system. */
    export function randomBytes(size: number): Buffer;
    /** A random UUID (version 4) : `'1b9d6bcd-bbfd-4b2d-9b5d-ab8dfbbd4bed'`. */
    export function randomUUID(): string;
    /** A random whole number from 0 (or from `min`) up to `max`, which it never is. */
    export function randomInt(max: number): number;
    export function randomInt(min: number, max: number): number;
    /** Fills a typed array of whole numbers with random values, and gives it back. */
    export function getRandomValues<T extends Integers>(array: T): T;
    /** What `crypto` is without `require`. */
    export const webcrypto: {
        /** Fills a typed array of whole numbers with random values, and gives it back. */
        getRandomValues<T extends Integers>(array: T): T;
        /** A random UUID (version 4). */
        randomUUID(): string;
    };
}

declare module 'node:crypto' {
    export * from 'crypto';
}

/** Random values of the system : `crypto.randomUUID()`. The hashes are in the module : `import { createHash } from 'crypto'`. */
declare const crypto: typeof import('crypto').webcrypto;

// ───────────────────────────────────────── texts ─────────────────────────────────────────

declare module 'util' {
    /** A text as bytes of UTF-8. */
    export class TextEncoder {
        readonly encoding: string;
        encode(text?: string): Uint8Array;
    }

    /** Bytes of UTF-8 as a text. */
    export class TextDecoder {
        readonly encoding: string;
        decode(bytes?: ArrayBuffer | ArrayBufferView): string;
    }

    /** A text made of values : the marks `%s`, `%d`, `%i`, `%f`, `%j`, `%o` and `%O` of a first text take the values which follow it. */
    export function format(...values: any[]): string;
    /** A value as a person reads it, the way `console.log` shows it. */
    export function inspect(value: any): string;
}

declare module 'node:util' {
    export * from 'util';
}

/** A text as bytes of UTF-8 : `new TextEncoder().encode('hi')`. */
declare const TextEncoder: typeof import('util').TextEncoder;
type TextEncoder = import('util').TextEncoder;
/** Bytes of UTF-8 as a text. */
declare const TextDecoder: typeof import('util').TextDecoder;
type TextDecoder = import('util').TextDecoder;

// ───────────────────────────────────────── what settings print, and when ─────────────────────────────────────────

/** What settings print is in the console of their account once they are saved. */
declare const console: {
    log(...values: any[]): void;
    info(...values: any[]): void;
    warn(...values: any[]): void;
    error(...values: any[]): void;
    debug(...values: any[]): void;
    /** Prints the values with the lines which led there. */
    trace(...values: any[]): void;
    dir(value: any): void;
    table(...values: any[]): void;
};

/** Runs `run` once, `delay` milliseconds from now. Settings have ten seconds in all. */
declare function setTimeout(run: (...args: any[]) => void, delay?: number, ...args: any[]): number;
/** Runs `run` every `delay` milliseconds, until `clearInterval`. */
declare function setInterval(run: (...args: any[]) => void, delay?: number, ...args: any[]): number;
/** Runs `run` as soon as what runs now is over. */
declare function setImmediate(run: (...args: any[]) => void, ...args: any[]): number;
declare function clearTimeout(id?: number): void;
declare function clearInterval(id?: number): void;
declare function clearImmediate(id?: number): void;
/** Runs `run` once what runs now is over, before any timer. */
declare function queueMicrotask(run: () => void): void;

// ───────────────────────────────────────── where settings run ─────────────────────────────────────────

/** Where settings run : inside the server, not in Node.js. Only what is declared here is there. */
declare const process: {
    /** The variables the account gives its sandboxes of JavaScript (Sandbox Settings). Never the ones of the server. */
    env: { [name: string]: string | undefined };
    readonly platform: string;
    /** `'quickjs'` : the engine the server runs settings with. */
    readonly version: string;
    readonly versions: { readonly quickjs: string };
    cwd(): string;
    /** Runs `run` once what runs now is over. */
    nextTick(run: (...args: any[]) => void, ...args: any[]): void;
};

/** The global object, by the name Node.js has for it. */
declare const global: typeof globalThis;

// ───────────────────────────────────────── the module ─────────────────────────────────────────

/** What the settings describe : `module.exports = { … }`. */
declare const module: { exports: any };
/** What the settings describe, key by key : `exports.name = 'orders'`. */
declare let exports: any;
declare const __filename: string;
declare const __dirname: string;

/** The declarations of the server, with its enums. */
declare function require(name: 'types' | 'store-types'): typeof import('types');
declare function require(name: 'crypto' | 'node:crypto'): typeof import('crypto');
declare function require(name: 'buffer' | 'node:buffer'): typeof import('buffer');
declare function require(name: 'util' | 'node:util'): typeof import('util');
/**
 * A utility class of the account which is written in TypeScript or JavaScript, by its folder and its name :
 * `require('utils/Tax')`. No package of npm is there when settings run. A function of a schema is called later, where
 * a request is answered : a package it asks for itself is one of the sandbox it runs in.
 */
declare function require(name: string): any;
