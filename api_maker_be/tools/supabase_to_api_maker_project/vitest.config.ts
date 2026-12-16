import { defineConfig } from 'vitest/config'

export default defineConfig({
    test: {
        include: ['tests/**/*.test.ts'],
        // One database for every file : one file at a time, each starting from its own reset.
        fileParallelism: false,
        sequence: { concurrent: false, shuffle: false },
        testTimeout: 30_000,
        hookTimeout: 120_000,
    },
})
