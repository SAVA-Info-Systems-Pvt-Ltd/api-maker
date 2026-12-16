/* eslint-disable */
// Tooltips of the panel (pTooltip of PrimeNG) on a control at the right edge of the screen : the tooltip on the right of
// "Stop on error" in the script tab of the table designer stayed there, a word a line. PrimeNG moves a tooltip to
// another side only when it runs off the screen, and this one never did : the browser narrowed it to the room left.
// src/app/shared/tooltip-placement.ts counts a narrowed tooltip as off the screen, so it moves to the left.
//
//   node --test tests/
//
// The tooltip is the real one of PrimeNG, the patch the real one with its TypeScript transpiled here. The page is a
// stand-in which lays a tooltip out as Chrome does (measured there with the CSS of the panel) : where the room up to
// the right edge is less than its own width, the tooltip is narrowed to that room, never below its padding and a
// letter, and its text runs on more lines.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PATCH = path.join(ROOT, 'src/app/shared/tooltip-placement.ts');

const VIEW = { width: 1280, height: 800 };
const STOP = { own: 200, text: 330 }; // "The statements after one which fails are not run" : 200px wide, 330px of text
const WIDE = { own: 440, text: 560 }; // a tooltip with a wider class
const LEAST = 42; // padding, border and a letter

const loaded = (async () => {
    // The directives of PrimeNG ask for the compiler of Angular outside a build.
    await import('@angular/compiler');
    const primeng = await import('primeng/tooltip');
    const shipped = primeng.Tooltip.prototype.align;
    global.window = { innerWidth: VIEW.width, innerHeight: VIEW.height, pageXOffset: 0, pageYOffset: 0 };
    global.document = {
        documentElement: { clientWidth: VIEW.width, clientHeight: VIEW.height, scrollLeft: 0, scrollTop: 0, clientLeft: 0, clientTop: 0 },
        getElementsByTagName: () => [{ clientWidth: VIEW.width, clientHeight: VIEW.height }],
    };
    const { outputText } = ts.transpileModule(fs.readFileSync(PATCH, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
        fileName: PATCH,
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, id => (id === 'primeng/tooltip' ? primeng : {}));
    module.exports.keepTooltipsWhole();
    return { Tooltip: primeng.Tooltip, shipped };
})();

/** A control of the page : where it is and its size. */
function control(left, top, width, height = 28) {
    return {
        getBoundingClientRect: () => ({ left, top, width, height, right: left + width, bottom: top + height }),
        offsetWidth: width,
        offsetHeight: height,
    };
}

/** The box of a tooltip as the browser lays it out at the place PrimeNG gives it. */
function tooltipBox({ own, text }) {
    const style = {};
    const box = () => {
        const left = parseFloat(style.left) || 0;
        const top = parseFloat(style.top) || 0;
        const width = left + own <= VIEW.width ? own : Math.max(LEAST, VIEW.width - left);
        const height = 10 + Math.ceil(text / (width - 32)) * 17;
        return { left, top, width, height, right: left + width, bottom: top + height };
    };
    return {
        style,
        className: '',
        getBoundingClientRect: box,
        get offsetWidth() { return Math.round(box().width); },
        get offsetHeight() { return Math.round(box().height); },
    };
}

/**
 * Where a tooltip asked on `position` of the control goes : its side, its box, and whether it has its own width.
 * `shipped` : as PrimeNG places it without the patch.
 */
async function show(at, position, tip = STOP, shipped = false) {
    const loadedNow = await loaded;
    const tooltip = new loadedNow.Tooltip('browser', { nativeElement: at }, null, null, null, null);
    tooltip.setOption({ tooltipLabel: 'tip', tooltipPosition: position });
    tooltip.container = tooltipBox(tip);
    (shipped ? loadedNow.shipped : tooltip.align).call(tooltip);
    const box = tooltip.container.getBoundingClientRect();
    return { side: tooltip.container.className.match(/p-tooltip-(\w+)/)[1], left: box.left, top: box.top, width: box.width, whole: box.width === tip.own };
}

// "Stop on error" : 60px from the right edge
const stop = control(1080, 120, 140);
// a control 10px from the right edge
const edge = control(1130, 200, 140);

test('PrimeNG alone leaves the tooltip of a control at the right edge on its right, narrowed', async () => {
    const tip = await show(stop, 'right', STOP, true);
    assert.equal(tip.side, 'right');
    assert.equal(tip.width, 60);
    assert.equal(tip.whole, false);
});

test('the tooltip of a control at the right edge goes to its left, with its own width', async () => {
    assert.deepEqual(await show(stop, 'right'), { side: 'left', left: 880, top: 112, width: 200, whole: true });
    // a tooltip of the default side
    assert.equal((await show(control(1030, 280, 130), 'right')).side, 'left');
    assert.deepEqual(await show(control(1030, 280, 130), 'right', WIDE), { side: 'left', left: 590, top: 272, width: 440, whole: true });
});

test('a tooltip above or below a control at the right edge goes to its left too', async () => {
    for (const position of ['top', 'bottom']) {
        const before = await show(edge, position, STOP, true);
        assert.deepEqual([before.side, before.width], [position, 180], `PrimeNG alone : ${position}`);
        assert.deepEqual(await show(edge, position), { side: 'left', left: 930, top: 192, width: 200, whole: true }, position);
    }
});

test('a tooltip with room on its side stays there', async () => {
    const middle = control(560, 360, 100);
    for (const position of ['right', 'left', 'top', 'bottom']) {
        const tip = await show(middle, position);
        assert.deepEqual(tip, await show(middle, position, STOP, true), position);
        assert.equal(tip.side, position);
        assert.equal(tip.whole, true);
    }
    // the right edge, a tooltip asked on the left
    assert.equal((await show(stop, 'left')).side, 'left');
});

test('a tooltip on the left of a control at the left edge goes to its right, as with PrimeNG alone', async () => {
    const leftEdge = control(8, 440, 100);
    assert.deepEqual(await show(leftEdge, 'left'), await show(leftEdge, 'left', STOP, true));
    assert.equal((await show(leftEdge, 'left')).side, 'right');
});

test('when no side has room for all of the tooltip, PrimeNG places it as without the patch', async () => {
    // the top right corner : off the screen above and on the left, narrowed below, no room on the right
    const corner = control(1242, 4, 30);
    for (const position of ['top', 'right', 'bottom', 'left']) {
        const tip = await show(corner, position);
        assert.deepEqual(tip, await show(corner, position, STOP, true), position);
        assert.equal(tip.whole, false, position);
    }
});
