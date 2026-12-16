declare const __objectIdBrand: unique symbol;

/**
 * Nominal ObjectId type.
 *
 * The `__objectIdBrand` unique symbol makes this type incompatible with plain
 * strings, numbers, or other objects, so TypeScript will raise an error if you
 * compare an ObjectId directly with `===` against an incompatible type:
 *
 *   "This condition will always return 'false' since the types have no overlap."
 *
 * Use `.equals()` for value-equality between two ObjectId instances.
 */
interface ObjectId {
    /** Brand — prevents structural compatibility with unrelated types. */
    readonly [__objectIdBrand]: never;

    /** Returns the 24-character hex string representation. */
    toHexString(): string;

    /** Alias for `toHexString()`. */
    toString(): string;

    /** Value-equality check (safe alternative to `===`). */
    equals(other: ObjectId | string): boolean;

    /** Extracts the timestamp embedded in the ObjectId. */
    getTimestamp(): Date;

    /** Used by `JSON.stringify` — returns the hex string. */
    toJSON(): string;

    /** Makes template literals and string coercion work naturally. */
    valueOf(): string;
}

interface ObjectIdConstructor {
    new(id?: string | ObjectId): ObjectId;

    (id?: string | ObjectId): ObjectId;

    /** Returns true if the given value is a valid 24-char hex ObjectId string. */
    isValid(id: unknown): boolean;

    /** Creates an ObjectId from a Unix timestamp (seconds). */
    createFromTime(time: number): ObjectId;

    /** Creates an ObjectId from a 24-char hex string. */
    createFromHexString(hexString: string): ObjectId;
}

declare const ObjectId: ObjectIdConstructor;
        