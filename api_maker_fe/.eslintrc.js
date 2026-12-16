module.exports = {
    env: {
        browser: true,
        es2021: true,
    },
    extends: [
        'standard',
    ],
    parser: '@typescript-eslint/parser',
    parserOptions: {
        ecmaVersion: 'latest',
        sourceType: 'module',
    },
    plugins: [
        '@typescript-eslint',
    ],
    ignorePatterns: ['**/*.html'], // otherwise it is giving error for html files.
    rules: {
        indent: ['error', 4],
        'comma-dangle': ['error', 'always-multiline'],
        semi: ['error', 'always'],
        'no-use-before-define': ['off'],
        'no-unused-vars': ['off'],
        'space-before-function-paren': ['error', {
            anonymous: 'never',
            named: 'never',
            asyncArrow: 'always',
        }],
        'no-shadow': 'off',
        '@typescript-eslint/no-shadow': ['off'],
        'no-useless-constructor': ['off'],
        'accessor-pairs': ['off'],
        'operator-linebreak': ['error', 'before'],
        camelcase: ['off'],
        'keyword-spacing': ['off'],
        'no-useless-return': ['off'],
        'no-unused-expressions': ['off'],
        'no-async-promise-executor': ['off'],
        'no-throw-literal': ['off'],
        'no-useless-escape': ['off'],
        'no-cond-assign': ['off'],
        'no-prototype-builtins': ['off'],
        'object-curly-newline': 'error',
        'object-property-newline': ['error', {
            allowAllPropertiesOnSameLine: false,
        }],
        'object-curly-spacing': ['error', 'always'],
        quotes: ['error', 'single', {
            avoidEscape: true,
            allowTemplateLiterals: true,
        }],
        'no-import-assign': ['off'],
    },
    overrides: [
        {
            files: [
                '**/*.ts',
            ],
            env: {
                jquery: true,
            },
        },
    ],
};
