/* eslint-disable */
// A bound `[pTooltip]` leaves no text in the page : Explain mode reads it from `data-tip`, which follows the tooltip.
//
//   node --test tests/product-tour/tooltip-text.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { load } = require('../support/loader');

class Tooltip {
    constructor(element) { this.el = { nativeElement: element }; this.options = {}; }
    getOption(name) { return this.options[name]; }
    setOption(option) { this.options = { ...this.options, ...option }; }
    ngAfterViewInit() { this.viewReady = true; }
    ngOnChanges(changes) { if (changes.content) this.setOption({ tooltipLabel: changes.content.currentValue }); }
}

const { keepTooltipTextOnPage } = load('src/app/shared/tooltip-placement.ts', { 'primeng/tooltip': { Tooltip } });
keepTooltipTextOnPage();

/** A control with what the page needs of one. */
function control() {
    const attributes = {};
    return {
        attributes,
        setAttribute: (name, value) => (attributes[name] = value),
        removeAttribute: (name) => delete attributes[name],
    };
}

test('a tooltip writes its text on its control', () => {
    const element = control();
    const tooltip = new Tooltip(element);
    tooltip.ngOnChanges({ content: { currentValue: 'Add New' } });
    tooltip.ngAfterViewInit();
    assert.equal(element.attributes['data-tip'], 'Add New');
    assert.equal(tooltip.viewReady, true, 'what PrimeNG does stays');
});

test('the text follows a bound tooltip', () => {
    const element = control();
    const tooltip = new Tooltip(element);
    tooltip.ngOnChanges({ content: { currentValue: 'One' } });
    tooltip.ngOnChanges({ content: { currentValue: 'Two' } });
    assert.equal(element.attributes['data-tip'], 'Two');
    tooltip.ngOnChanges({ content: { currentValue: '' } });
    assert.equal(element.attributes['data-tip'], undefined, 'a tooltip which went leaves nothing');
    tooltip.ngOnChanges({ other: {} });
    assert.equal(element.attributes['data-tip'], undefined);
});

test('a text which is no text writes nothing', () => {
    const element = control();
    const tooltip = new Tooltip(element);
    tooltip.ngOnChanges({ content: { currentValue: undefined } });
    tooltip.ngAfterViewInit();
    assert.deepEqual(element.attributes, {});
});
