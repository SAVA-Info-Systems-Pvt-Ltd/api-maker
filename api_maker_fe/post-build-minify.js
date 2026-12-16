#!/usr/bin/env node
/**
 * Post-build script: minifies static JS assets that Angular copies as-is.
 * Run automatically after `build:prod-fe`.
 */

const { minify } = require('./node_modules/terser');
const fs = require('fs');
const path = require('path');

const FILES_TO_MINIFY = [
    'dist/assets/public/monaco-editor/index.js',
    'dist/assets/public/monaco-editor/code-intel.js',
    'dist/assets/public/table-viewer/index.js',
    'dist/assets/public/diagram-viewer/index.js',
];

(async () => {
    for (const filePath of FILES_TO_MINIFY) {
        const abs = path.resolve(__dirname, filePath);
        if (!fs.existsSync(abs)) {
            console.warn(`[post-build-minify] Skipping (not found): ${filePath}`);
            continue;
        }
        const original = fs.readFileSync(abs, 'utf8');
        const originalSize = Buffer.byteLength(original, 'utf8');

        const result = await minify(original, {
            compress: true,
            mangle: true,
            format: { comments: false },
        });

        fs.writeFileSync(abs, result.code, 'utf8');
        const minifiedSize = Buffer.byteLength(result.code, 'utf8');
        const saved = (((originalSize - minifiedSize) / originalSize) * 100).toFixed(1);
        console.log(`[post-build-minify] ${filePath}: ${originalSize} → ${minifiedSize} bytes (${saved}% smaller)`);
    }
})();
