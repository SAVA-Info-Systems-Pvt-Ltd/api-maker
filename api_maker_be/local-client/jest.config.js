// The tests of the local client : `npm test` in this folder.
module.exports = {
    preset: 'ts-jest',
    testEnvironment: 'node',
    testTimeout: 30000,
    silent: true, // the local client under test prints what it does.
    // The vendored watcher imports its files with the `.js` they have once compiled.
    moduleNameMapper: {
        '^(\\.{1,2}/.*)\\.js$': '$1',
    },
    transform: {
        '\\.ts$': [
            'ts-jest', {
                diagnostics: false, // the types are checked by `npm run check`, not by every run of the tests.
            },
        ],
    },
};
