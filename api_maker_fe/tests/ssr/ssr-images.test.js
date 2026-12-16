/* eslint-disable */
// What the dialog which makes the images of an SSR website smaller needs (src/app/modules/ssr-websites/services/
// ssr-images.ts) : its settings and presets, which images a folder holds, what each would become, sizes, totals, the
// queue which sends them a few at a time. The rules mirror the server's (crates/am-core/src/ssr/images.rs).
//
//   node --test tests/
//
// The module is plain TypeScript without Angular : it is compiled here by the TypeScript of the project and run.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const SOURCE = path.join(__dirname, '../../src/app/modules/ssr-websites/services/ssr-images.ts');

function load() {
    const { outputText } = ts.transpileModule(fs.readFileSync(SOURCE, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, require);
    return module.exports;
}

const images = load();

test('the dialog starts with the settings of the server : the format kept, 1920 px at most, quality 80', () => {
    const options = images.defaultCompressOptions();
    assert.deepEqual(options, {
        resize: true, maxWidth: 1920, maxHeight: 1920, quality: 80, format: 'keep', webpMode: 'auto', effort: 4,
        progressive: true, chroma: '420', keepIcc: true, reduceColors: false, background: '#ffffff',
        onlySmaller: true, replaceOriginal: true, updateReferences: true,
    });
    // A new object each time : the dialog changes its own.
    assert.notEqual(images.defaultCompressOptions(), options);
    assert.equal(images.presetOf(options), 'balanced', 'the defaults are the balanced preset');
});

test('a preset is the one whose values the settings all have', () => {
    const options = images.defaultCompressOptions();
    for (const preset of images.COMPRESS_PRESETS) {
        assert.equal(images.presetOf({ ...options, ...preset.values }), preset.id, preset.id);
        assert.ok(preset.hint.length > 20 && preset.icon.startsWith('fas '), preset.id);
    }
    assert.equal(images.presetOf({ ...options, quality: 81 }), 'custom');
    assert.equal(images.presetOf({ ...options, format: 'webp' }), 'balanced', 'the format is no part of a preset');
    assert.deepEqual(images.SIZE_PRESETS.map((one) => one.side), [3840, 2560, 1920, 1280, 800]);
    assert.deepEqual(images.FORMATS.map((one) => one.id), ['keep', 'webp', 'jpeg', 'png']);
});

test('images are named by their extensions, in any case', () => {
    for (const path of ['public/hero.JPG', 'a.jpeg', 'x/y.webp', 'icon.png', 'anim.gif', 'old.bmp', 'p.jfif']) {
        assert.ok(images.isImagePath(path), path);
    }
    for (const path of ['public/logo.svg', 'pages/index.tsx', 'png', 'public/photo.avif', 'README']) {
        assert.ok(!images.isImagePath(path), path);
    }
    assert.equal(images.formatOfPath('public/a.JPEG'), 'JPEG');
    assert.equal(images.formatOfPath('a.webp'), 'WebP');
    assert.equal(images.formatOfPath('a.txt'), '');
    assert.equal(images.mimeOf('WebP'), 'image/webp');
    assert.equal(images.mimeOf('public/a.jpg'), 'image/jpeg');
    assert.equal(images.mimeOf('a.zip'), 'application/octet-stream');
});

test('an image written as another format changes its extension, as the server does', () => {
    assert.equal(images.pathAs('public/img/hero.jpg', 'WebP'), 'public/img/hero.webp');
    assert.equal(images.pathAs('public/img/hero.jpeg', 'JPEG'), 'public/img/hero.jpeg', 'it says JPEG already');
    assert.equal(images.pathAs('public/img/HERO.PNG', 'PNG'), 'public/img/HERO.PNG');
    assert.equal(images.pathAs('public/v1.2/shot.png', 'JPEG'), 'public/v1.2/shot.jpg');
    assert.equal(images.pathAs('public/noextension', 'WebP'), 'public/noextension.webp');
    assert.equal(images.pathAs('public/.hidden', 'WebP'), 'public/.hidden.webp');
    assert.equal(images.targetFormat({ format: 'PNG' }, { format: 'keep' }), 'PNG');
    assert.equal(images.targetFormat({ format: 'PNG' }, { format: 'webp' }), 'WebP');
    assert.equal(images.targetFormat({ format: 'GIF' }, { format: 'jpeg' }), 'JPEG');
});

test('a new image gets the extension of its format, as the server gives it', () => {
    assert.equal(images.extensionOfFormat('JPEG'), 'jpg');
    assert.equal(images.extensionOfFormat('WebP'), 'webp');
    assert.equal(images.newImagePath('public/img/hero-800.png', 'WebP'), 'public/img/hero-800.webp');
    assert.equal(images.newImagePath('public/img/hero-800.jpeg', 'JPEG'), 'public/img/hero-800.jpeg');
    assert.equal(images.newImagePath('public/img/hero-800', 'JPEG'), 'public/img/hero-800.jpg');
    assert.equal(images.newImagePath('public/img/hero.v2', 'PNG'), 'public/img/hero.v2.png');
});

test('a new image is named by its pixels, and by a number when the name is taken', () => {
    const none = () => false;
    const resized = { width: 800, height: 533, resized: true };
    assert.equal(images.newImageName('public/img/hero.jpg', 'JPEG', resized, none), 'hero-800x533');
    assert.equal(images.newImageName('public/img/hero.jpg', 'WebP', { width: 2400, height: 1600, resized: false }, none), 'hero-compressed');
    assert.equal(images.newImageName('hero.png', 'PNG', null, none), 'hero-compressed', 'pixels not known, at the root');
    assert.equal(images.newImageName('public/shot.v2.png', 'PNG', null, none), 'shot.v2-compressed');
    const taken = new Set(['public/img/hero-800x533.jpg', 'public/img/hero-800x533-2.jpg']);
    assert.equal(images.newImageName('public/img/hero.jpg', 'JPEG', resized, (path) => taken.has(path)), 'hero-800x533-3');
    // The name is taken in a format, not in another.
    assert.equal(images.newImageName('public/img/hero.jpg', 'WebP', resized, (path) => taken.has(path)), 'hero-800x533');
});

test('a share of an image is a box of its sides, 16 pixels at least', () => {
    assert.deepEqual(images.scaledBox(2400, 1600, 50), { width: 1200, height: 800 });
    assert.deepEqual(images.scaledBox(1001, 667, 25), { width: 250, height: 167 });
    assert.deepEqual(images.scaledBox(40, 20, 25), { width: 16, height: 16 });
    assert.deepEqual(images.scaledBox(10, 8, 50), { width: 10, height: 8 }, 'never larger than it is');
    // Fit to the box, the image is the share asked for.
    const box = images.scaledBox(2400, 1600, 75);
    assert.deepEqual(images.fit(2400, 1600, box.width, box.height), { width: 1800, height: 1200 });
});

test('a folder holds its images, and those of its folders when asked', () => {
    const files = ['public/a.png', 'public/img/b.jpg', 'public/img/deep/c.webp', 'public2/d.png', 'e.gif', 'pages/index.tsx', 'public/logo.svg']
        .map((path) => ({ path }));
    const paths = (folder, recursive) => images.imagesBelow(files, folder, recursive).map((file) => file.path);
    assert.deepEqual(paths('public', true), ['public/a.png', 'public/img/b.jpg', 'public/img/deep/c.webp']);
    assert.deepEqual(paths('public', false), ['public/a.png']);
    assert.deepEqual(paths('/public/img/', true), ['public/img/b.jpg', 'public/img/deep/c.webp']);
    assert.deepEqual(paths('', true), ['public/a.png', 'public/img/b.jpg', 'public/img/deep/c.webp', 'public2/d.png', 'e.gif']);
    assert.deepEqual(paths('', false), ['e.gif']);
    assert.deepEqual(paths('public/a.png', false), ['public/a.png'], 'one file');
    assert.deepEqual(paths('pages', true), []);
});

test('the dialog says why an image will not be made smaller', () => {
    const keep = { format: 'keep' };
    const webp = { format: 'webp' };
    assert.equal(images.whyNot({ path: 'a.jpg', format: 'JPEG', size: 1 }, keep), null);
    assert.equal(images.whyNot({ path: 'a.gif', format: 'GIF', size: 1 }, webp), null, 'a GIF becomes a WebP');
    assert.match(images.whyNot({ path: 'a.gif', format: 'GIF', size: 1 }, keep), /choose WebP, PNG or JPEG/);
    assert.match(images.whyNot({ path: 'a.gif', format: 'GIF', size: 1, animated: true }, webp), /animation/);
    assert.equal(images.whyNot({ path: 'a.png', format: 'PNG', size: 1, error: 'The image can not be read.' }, keep), 'The image can not be read.');
    assert.match(images.whyNot({ path: 'a.png', format: 'Unknown', size: 1 }, webp), /not made smaller/);
});

test('a box is fit without growing and without bending, as the server fits it', () => {
    assert.deepEqual(images.fit(4032, 3024, 1920, 1920), { width: 1920, height: 1440 });
    assert.deepEqual(images.fit(3024, 4032, 1920, 1920), { width: 1440, height: 1920 });
    assert.deepEqual(images.fit(4000, 1000, 1920, 0), { width: 1920, height: 480 });
    assert.deepEqual(images.fit(800, 600, 1920, 1920), { width: 800, height: 600 }, 'never larger');
    assert.deepEqual(images.fit(10000, 3, 100, 0), { width: 100, height: 1 }, 'never 0 high');
    assert.deepEqual(images.fit(1921, 1080, 1920, 1080), { width: 1920, height: 1079 });
    const resize = { resize: true, maxWidth: 1920, maxHeight: 1920 };
    assert.deepEqual(images.expectedSize({ width: 4032, height: 3024 }, resize), { width: 1920, height: 1440, resized: true });
    assert.deepEqual(images.expectedSize({ width: 4032, height: 3024 }, { ...resize, resize: false }), { width: 4032, height: 3024, resized: false });
    assert.equal(images.expectedSize({ format: 'PNG' }, resize), null, 'no header read');
});

test('sizes read as people read them, and the gain in percent', () => {
    assert.equal(images.formatBytes(0), '0 B');
    assert.equal(images.formatBytes(512), '512 B');
    assert.equal(images.formatBytes(1536), '1.5 KB');
    assert.equal(images.formatBytes(482133), '470.8 KB');
    assert.equal(images.formatBytes(5 * 1024 * 1024 + 300 * 1024), '5.29 MB');
    assert.equal(images.formatBytes(3 * 1024 ** 3), '3.00 GB');
    assert.equal(images.formatBytes(-5), '0 B');
    assert.equal(images.savedPercent(1000, 250), 75);
    assert.equal(images.savedPercent(3, 2), 33.3);
    assert.equal(images.savedPercent(1000, 1200), 0, 'larger is no gain');
    assert.equal(images.savedPercent(0, 0), 0);
});

test('the totals of a run count an image which was not made smaller at its size', () => {
    const totals = images.totalsOf([
        { path: 'a.jpg', newPath: 'a.jpg', status: 'compressed', before: 1000, after: 200, saved: 800, written: true },
        { path: 'b.png', newPath: 'b.webp', status: 'compressed', before: 500, after: 100, saved: 400, written: true },
        { path: 'c.png', newPath: 'c.png', status: 'kept', before: 300, after: 300, saved: 0, written: false },
        { path: 'd.gif', newPath: 'd.gif', status: 'skipped', before: 200, after: 200, saved: 0, written: false },
        { path: 'e.jpg', newPath: 'e.jpg', status: 'failed', before: 0, after: 0, saved: 0, written: false },
    ]);
    assert.deepEqual(totals, { count: 5, before: 2000, after: 800, saved: 1200, percent: 60, compressed: 2, kept: 1, skipped: 1, failed: 1, written: 2 });
    assert.deepEqual(images.totalsOf([]), { count: 0, before: 0, after: 0, saved: 0, percent: 0, compressed: 0, kept: 0, skipped: 0, failed: 0, written: 0 });
});

test('the images go a few at a time, in their order, and stop when asked', async () => {
    assert.deepEqual(images.chunk([1, 2, 3, 4, 5], 2), [[1, 2], [3, 4], [5]]);
    assert.deepEqual(images.chunk([], 3), []);
    assert.deepEqual(images.chunk([1, 2], 0), [[1], [2]]);

    let running = 0;
    let most = 0;
    const started = [];
    await images.runQueue([1, 2, 3, 4, 5, 6, 7], 3, async (item) => {
        started.push(item);
        running++;
        most = Math.max(most, running);
        await new Promise((resolve) => setTimeout(resolve, 5 + (item % 3) * 3));
        running--;
    });
    assert.deepEqual(started, [1, 2, 3, 4, 5, 6, 7]);
    assert.equal(most, 3, 'never more than three at once');

    const done = [];
    let stop = false;
    await images.runQueue([1, 2, 3, 4, 5], 1, async (item) => {
        done.push(item);
        if (item === 2) stop = true;
    }, () => stop);
    assert.deepEqual(done, [1, 2], 'what started is finished, nothing more starts');

    let calls = 0;
    await images.runQueue([], 4, async () => { calls++; });
    assert.equal(calls, 0);
});

test('the settings are one text for a preview, and a few words for a person', () => {
    const options = images.defaultCompressOptions();
    const shuffled = Object.fromEntries(Object.entries(options).reverse());
    assert.equal(images.optionsKey(shuffled), images.optionsKey(options), 'the order of the keys does not matter');
    assert.notEqual(images.optionsKey({ ...options, quality: 79 }), images.optionsKey(options));
    assert.equal(images.describeOptions(options), 'same format · quality 80 · at most 1920 × 1920');
    assert.equal(images.describeOptions({ ...options, format: 'webp', resize: false, quality: 70 }), 'WebP · quality 70 · any size');
    assert.equal(images.dataUrl('AAAA', 'image/png'), 'data:image/png;base64,AAAA');
});
