/**
 * Selects how much of `ISupportedAPI` an api-list endpoint builds and returns.
 *
 * The same list feeds screens with very different needs: the Custom APIs grid renders only
 * summary chips and counts, the dropdowns render only a label, while the API Testing page needs
 * the code, every saved version (with its hooks) and the generated header/param descriptors.
 * Sending the testing payload to every caller means shipping each API's TS source plus every
 * version's `apiCodeStr` + `apiCodeStrJS` + `apiCodeStrMap` and every hook's TS + JS + source map.
 *
 * Each value drives both the mongo projection and the fields copied into the response, so an
 * unused field is never read from the database in the first place.
 */
export enum EApiListResponseFor {
    /** Custom APIs grid: identity + `has*` flags + version/hook counts. No code, no versions, no headers. */
    FE_GRID = 'FE_GRID',

    /** API pickers (event trigger, websocket events): just enough to label an option. */
    FE_DROPDOWN = 'FE_DROPDOWN',

    /**
     * API Testing page: code, versions, hooks and header descriptors — but not the compiler output.
     * The editor only ever displays the TypeScript, so `apiCodeStrJS`, `apiCodeStrMap` and
     * `hookCodeMap` are dropped from every entry in `codeVersions`.
     */
    FE_TESTING = 'FE_TESTING',

    /**
     * Backend / internal callers and any client that does not ask for a mode. The complete shape,
     * including the transpiled JS and source maps those callers need in order to execute the code.
     */
    FULL = 'FULL',
}
