import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createEngineClient } from '../src/engine-client.mjs';

function fixture(timeout = 100) {
    const workers = [];
    const engine = createEngineClient(() => {
        const worker = {
            messages: [],
            ended: false,
            postMessage(message) { this.messages.push(message); },
            terminate() { this.ended = true; },
            send(data) { this.onmessage({ data }); },
        };
        workers.push(worker);
        return worker;
    }, timeout, 100);
    return { engine, workers };
}

test('reuses one worker to preserve calculator state across success and errors', async () => {
    const { engine, workers } = fixture();
    const first = engine.evaluate('x = 2', 10);
    workers[0].send({ type: 'ready' });
    assert.deepEqual(workers[0].messages, [{ input: 'x = 2', base: 10 }]);
    workers[0].send({ type: 'result' });
    assert.equal(await first, undefined);

    const syntax = engine.evaluate('2+', 10);
    workers[0].send({ type: 'result', error: 'Unexpected end' });
    await assert.rejects(syntax, /Unexpected end/);
    const second = engine.evaluate('x + 1', 16);
    workers[0].send({ type: 'result', value: '= 3' });
    assert.equal(await second, '= 3');
    assert.equal(workers.length, 1);
    engine.dispose();
});

test('timeout stops the old worker and explains that state was reset', async () => {
    const { engine, workers } = fixture(10);
    const first = engine.evaluate('long calculation', 10);
    workers[0].send({ type: 'ready' });
    await assert.rejects(first, /timed out.*reset/);
    assert.ok(workers[0].ended);

    const next = engine.evaluate('2+3', 10);
    workers[0].send({ type: 'result', value: '= stale' });
    workers[1].send({ type: 'ready' });
    workers[1].send({ type: 'result', value: '= 5' });
    assert.equal(await next, '= 5');
    engine.dispose();
});

test('cancellation stops a pending worker and keeps new requests separate', async () => {
    const { engine, workers } = fixture();
    const first = engine.evaluate('long startup', 10);
    engine.cancel();
    await assert.rejects(first, /cancelled.*reset/);
    assert.ok(workers[0].ended);
});

test('language follows the request without resetting the worker', async () => {
    const { engine, workers } = fixture();
    const first = engine.evaluate('help zeta', 10, 'ru');
    workers[0].send({ type: 'ready' });
    assert.equal(workers[0].messages[0].language, 'ru');
    workers[0].send({ type: 'result', value: 'Справка' });
    assert.equal(await first, 'Справка');
    const second = engine.evaluate('help zeta', 10, 'en');
    assert.equal(workers[0].messages[1].language, 'en');
    workers[0].send({ type: 'result', value: 'Help' });
    assert.equal(await second, 'Help');
    assert.equal(workers.length, 1);
    engine.dispose();
});

test('Russian cancellation explains that calculator state was reset', async () => {
    const { engine } = fixture();
    const pending = engine.evaluate('2+3', 10, 'ru');
    engine.cancel();
    await assert.rejects(pending, /Вычисление отменено.*сброшены/u);
});
