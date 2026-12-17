// The values of g's calls, as the code of API Maker has them : JSON has no text for `undefined`, a date, bytes, a
// regular expression, a `BigInt`, the numbers which are not finite or the ids of MongoDB, so each goes as an object
// with the one key `$am` which says what it is (`{"$am":"d","v":1577934245678}` for a date). The runner of JavaScript
// of the engine reads and writes the same form (`enc` and `dec` of its runner.js) : a date of a row arrives as a `Date`,
// a `Buffer` is sent as bytes. An object which has the key `$am` itself is wrapped (`{"$am":"w","v":{…}}`).

/** How deep lists and objects may be nested in what is sent. */
const MAX_DEPTH = 500

/**
 * The id of a row of MongoDB : `new ObjectId('65a1…')`. What the engine answers as one is one of these ; an object of
 * the `bson` package (`_bsontype`) is sent as an id too.
 */
export class ObjectId {
    /** @param {string} hex the 24 hexadecimal digits of the id */
    constructor(hex) {
        this.hex = String(hex)
    }

    get _bsontype() {
        return 'ObjectId'
    }

    toHexString() {
        return this.hex
    }

    toString() {
        return this.hex
    }

    toJSON() {
        return this.hex
    }

    /** Whether another id (or its text) is the same id. */
    equals(other) {
        return other !== null && other !== undefined && String(other) === this.hex
    }

    [Symbol.for('nodejs.util.inspect.custom')]() {
        return `new ObjectId('${this.hex}')`
    }
}

/** Whether a value is bytes : a `Buffer`, or any other `Uint8Array`. */
function isBytes(value) {
    return value instanceof Uint8Array
}

/** Bytes as Base64, in Node.js and wherever `btoa` is. */
function base64Of(bytes) {
    if (typeof Buffer !== 'undefined') return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64')
    let binary = ''
    for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i])
    return btoa(binary)
}

/** Base64 as bytes : a `Buffer` in Node.js, a `Uint8Array` elsewhere. */
function bytesOf(base64) {
    if (typeof Buffer !== 'undefined') return Buffer.from(base64, 'base64')
    const binary = atob(base64)
    const bytes = new Uint8Array(binary.length)
    for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i)
    return bytes
}

/** A value as the JSON the engine reads, which says what each value is. */
export function enc(value, depth = 0) {
    if (value === undefined) return { $am: 'u' }
    if (value === null) return null
    switch (typeof value) {
        case 'string':
        case 'boolean':
            return value
        case 'number':
            return Number.isFinite(value) ? value : { $am: 'n', v: String(value) }
        case 'bigint':
            return { $am: 'i', v: value.toString() }
        case 'function':
        case 'symbol':
            return { $am: 'u' }
    }
    if (depth > MAX_DEPTH) throw new TypeError('Converting circular structure to JSON')
    if (value instanceof Date) return { $am: 'd', v: Number.isNaN(value.getTime()) ? null : value.getTime() }
    if (value instanceof RegExp) return { $am: 'r', v: [value.source, value.flags] }
    if (isBytes(value)) return { $am: 'b', v: base64Of(value) }
    if (typeof value._bsontype === 'string') {
        if (value._bsontype === 'ObjectId' || value._bsontype === 'ObjectID') return { $am: 'o', v: value.toString() }
        return { $am: 'x', k: value._bsontype, v: String(value) }
    }
    if (Array.isArray(value)) return value.map(item => enc(item, depth + 1))
    if (value instanceof Error) {
        const error = {}
        for (const key of Object.getOwnPropertyNames(value)) error[key] = enc(value[key], depth + 1)
        return error
    }
    if (typeof value.toJSON === 'function') return enc(value.toJSON(), depth + 1)
    const object = {}
    let escape = false
    for (const key of Object.keys(value)) {
        if (key === '$am') escape = true
        object[key] = enc(value[key], depth + 1)
    }
    return escape ? { $am: 'w', v: object } : object
}

/** A value the engine answered, each value what it says it is : a `Date`, a `Buffer`, an `ObjectId`… */
export function dec(value) {
    if (value === null || typeof value !== 'object') return value
    if (Array.isArray(value)) {
        for (let i = 0; i < value.length; i++) value[i] = dec(value[i])
        return value
    }
    if (typeof value.$am === 'string') {
        switch (value.$am) {
            case 'u':
                return undefined
            case 'd':
                return new Date(value.v === null ? NaN : value.v)
            case 'r':
                return new RegExp(value.v[0], value.v[1])
            case 'b':
                return bytesOf(value.v)
            case 'n':
                return Number(value.v)
            case 'i':
                return BigInt(value.v)
            case 'o':
                return new ObjectId(value.v)
            case 'x':
                return value.v
            case 'w':
                return decInside(value.v)
        }
    }
    return decInside(value)
}

/** `dec` of each value of an object, in place. */
function decInside(object) {
    for (const key of Object.keys(object)) object[key] = dec(object[key])
    return object
}
