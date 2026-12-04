import {test} from 'node:test';
import assert from 'node:assert/strict';
import {copyPayload} from '../src/math-copy.mjs';
test('exports only mathematical results and does not invent an exact form',()=>{
    assert.equal(copyPayload({kind:'help',value:'Use a / b'},'latex'),'');
    const exact={kind:'math',value:'= 1/3 ≈ 0.333333',exact:'1/3'};
    assert.equal(copyPayload(exact,'latex'),'\\frac{1}{3}');
    assert.equal(copyPayload(exact,'plain'),'1/3 ≈ 0.333333');
    assert.equal(copyPayload(exact,'markdown'),'$$\n\\frac{1}{3}\n$$');
    assert.equal(copyPayload({kind:'math',value:'≈ 1.2e-6'},'latex'),'1.2\\times 10^{-6}');
    assert.match(copyPayload({kind:'math',value:'[1, 2] # a_b'},'latex'),/\\# a\\_b/);
});
