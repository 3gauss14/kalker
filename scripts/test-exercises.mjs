import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const generator = fileURLToPath(new URL('./make-exercises.mjs', import.meta.url));

function run(...args) {
    return spawnSync(process.execPath, [generator, ...args], { encoding: 'utf8' });
}

test('worksheet is deterministic and does not print hints, assertions or answers', () => {
    const {status, stdout} = run('linear', '42', '3');
    assert.equal(status, 0);
    assert.equal(stdout, run('linear', '42', '3').stdout);
    assert.equal(stdout.match(/^# \d+\./gm).length, 3);
    assert.doesNotMatch(stdout, /Expected:|Hint \d+:|Solution:|assert\(/);
});

test('one requested hint does not reveal other stages or the answer', () => {
    const {status, stdout} = run('calculus', '42', '3', '--hint', '2', '2');
    assert.equal(status, 0);
    assert.match(stdout, /Integrate \(-2\)x\+\(-1\)/);
    assert.match(stdout, /Hint 2:.*primitive functions/);
    assert.doesNotMatch(stdout, /Hint [13]:|Expected:|Solution:|assert\(/);
});

test('answer and executable check sheet are opt-in', () => {
    const answer = run('calculus', '42', '3', '--answer', '2');
    assert.equal(answer.status, 0);
    assert.match(answer.stdout, /Solution:/);
    assert.doesNotMatch(answer.stdout, /Hint \d+:|assert\(/);
    const checks = run('combinatorics', '42', '3', '--checks');
    assert.equal(checks.status, 0);
    assert.equal(checks.stdout.match(/^assert\(/gm).length, 3);
    assert.equal(run('linear', '42', '3', '--hint', '0', '1').status, 2);
    assert.equal(run('linear', '42', '3', '--checks', 'trailing').status, 2);
});
