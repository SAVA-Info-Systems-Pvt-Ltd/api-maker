/* eslint-disable */
// What the page CI/CD Integration works out by itself (src/app/modules/utility/cicd/cicd-logic.ts) : the address of a
// deployment hook, how each Git host calls it, who may call it, and the words of a failed answer.
//
//   node --test tests/cicd/cicd-logic.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load } = require('../render/angular');

let logic;

test.before(async () => {
    await angular();
    logic = load('src/app/modules/utility/cicd/cicd-logic.ts', await modules());
});

test('the address of a hook names the account, the hook and its token : the secret and the branch are placeholders', () => {
    const { hookAddress } = logic;
    assert.equal(
        hookAddress('https://api.example.com/', 'calmhome', 'release_hook', 'the_token', true, 'DEPLOY_FROM_BRANCH'),
        'https://api.example.com/api/sites/deploy/calmhome/release_hook?token=the_token&branch=DEPLOY_FROM_BRANCH&secret=YOUR_SECRET_VALUE',
    );
    // What a Git host is given : no secret in the address, it goes in a field of its own.
    assert.equal(hookAddress('https://api.example.com', 'calmhome', 'h', 't', false), 'https://api.example.com/api/sites/deploy/calmhome/h?token=t');
    // A token or a branch with characters an address can not carry is encoded.
    assert.equal(hookAddress('http://x', 'a', 'h', 'a b&c', false, 'feature/x y'), 'http://x/api/sites/deploy/a/h?token=a%20b%26c&branch=feature%2Fx%20y');
    assert.equal(hookAddress('', 'a', 'h', '', false), '/api/sites/deploy/a/h?token=');
});

test('every Git host is told where its webhook is and that the secret goes in its own field', () => {
    const address = 'https://api.example.com/api/sites/deploy/calmhome/h?token=t';
    const guides = logic.hostGuides(address);
    assert.deepEqual(guides.map((guide) => guide.id), ['github', 'gitlab', 'bitbucket', 'gitea', 'azure', 'other']);
    assert.equal(new Set(guides.map((guide) => guide.name)).size, guides.length);
    for (const guide of guides) {
        assert.ok(guide.icon.startsWith('fa'), guide.id);
        assert.ok(guide.steps.length >= 3, guide.id);
        assert.ok(guide.steps.some((step) => step.includes(address)), `${guide.id} names the address`);
        if (guide.id !== 'other') {
            assert.ok(guide.steps.every((step) => !step.includes('YOUR_SECRET_VALUE')), `${guide.id} keeps the secret out of the address`);
            assert.ok(guide.steps.some((step) => /secret/i.test(step)), `${guide.id} says where the secret goes`);
        }
    }
    const other = guides.find((guide) => guide.id === 'other');
    assert.ok(other.steps.some((step) => step === `curl -fsS "${address}&secret=YOUR_SECRET_VALUE"`));
});

test('who may call a hook : its allowed addresses, or anybody with its token and its secret', () => {
    const { callersText } = logic;
    assert.equal(callersText({ allowedIPs: [] }), 'Any address with the secret');
    assert.equal(callersText({}), 'Any address with the secret');
    assert.equal(callersText(null), 'Any address with the secret');
    assert.equal(callersText({ allowedIPs: [{ _id: 'a', hookAllowedIP: '203.0.113.9' }] }), '1 allowed address');
    assert.equal(callersText({ allowedIPs: [{ _id: 'a' }, { _id: 'b' }] }), '2 allowed addresses');
});

test('a failed answer says the words of the server, else the words of the page', () => {
    const { errorText } = logic;
    assert.equal(errorText({ errors: [{ message: 'Invalid user path' }] }, 'fallback'), 'Invalid user path');
    assert.equal(errorText({ error: { errors: ['plain words'] } }, 'fallback'), 'plain words');
    assert.equal(errorText({ error: { message: 'Http failure' } }, 'fallback'), 'Http failure');
    assert.equal(errorText(undefined, 'fallback'), 'fallback');
    assert.equal(errorText({ errors: [{}] }, 'fallback'), 'fallback');
});
