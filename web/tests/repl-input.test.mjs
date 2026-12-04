import { test } from 'node:test';
import assert from 'node:assert/strict';
import { baseCommand, tokenize } from '../src/repl-input.mjs';

test('presentation preserves fork names and calculator syntax exactly', () => {
    const source = 'pi_hex(1) + beta_dirichlet(2) + anderson + sqrt(4)\n[1,2\n3,4]';
    const tokens = tokenize(source);
    assert.equal(tokens.map(token => token.text).join(''), source);
    for (const text of ['pi_hex', 'beta_dirichlet', 'anderson', 'sqrt']) {
        assert.ok(tokens.some(token => token.text === text && token.kind === 'identifier'));
    }
});

test('base accepts only a complete integer command', () => {
    assert.equal(baseCommand('  base\t16  '), 16);
    for (const invalid of ['base 1', 'base 50', 'base 16x', 'base 16 + 2', 'base 2.5', 'base 2\n3', 'base']) {
        assert.equal(baseCommand(invalid), null, invalid);
    }
    for (const expression of ['mybase 16', '2 + base 16', 'baseline']) {
        assert.equal(baseCommand(expression), undefined, expression);
    }
});
