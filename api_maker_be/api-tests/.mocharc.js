module.exports = {
    diff: true,
    extension: ['ts', 'js'],
    package: './package.json',
    reporter: 'spec',
    slow: 250, // how much time will be considered as slow test case.
    timeout: 500000,
    ui: 'bdd',
    color: true,
    // Node >=24 strips TS types natively and hijacks .ts imports before swc/ts-node register, breaking on non-erasable syntax (enum/namespace/`<T>` casts). Disable it so ts-mocha's swc handles all transpilation. No-op on Node <24.
    // Bun does not know this Node flag and would refuse to start the mocha child process with it; TypeScript is compiled there by bun-preload.js.
    'node-option': process.versions.bun ? [] : ['no-experimental-strip-types'],
}
