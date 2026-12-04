import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { createContext, runInContext } from "node:vm";
import { cases, checkCase, parseNumber } from "../../scripts/parity.mjs";

const assets = process.argv[2] ? pathToFileURL(resolve(process.argv[2]) + "/")
    : new URL("../../", import.meta.url);

const packageDir = new URL("kalk/pkg/", assets);
const { default: init, Context } = await import(new URL("kalk.js", packageDir));
await init({ module_or_path: await readFile(new URL("kalk_bg.wasm", packageDir)) });
const wasm = new Context();
try {
    for (const test of cases) {
        const result = wasm.evaluate(test.expression);
        assert.ok(result, test.expression);
        try {
            checkCase(test, [result.getValue(), result.getImaginaryValue()], "direct WASM");
        } finally {
            result.free();
        }
    }
} finally {
    wasm.free();
}

for (const [label, path] of [["web", "web/public/build/"], ["mobile", "mobile/www/dist/"]]) {
    const dir = new URL(path, assets);
    const files = await readdir(dir);
    const worker = files.find(item => /^\d+\.[\da-f]+\.js$/.test(item));
    assert.ok(worker, `${label}: no emitted calculator worker`);
    let receive;
    const realm = createContext({
        location: new URL(worker, "https://example.invalid/build/"),
        importScripts() {},
        URL, TextEncoder, TextDecoder, Response, WebAssembly,
        async fetch(url) {
            const path = new URL(url).pathname.split("/").pop();
            assert.ok(files.includes(path) && /\.wasm$/.test(path), `${label}: unexpected asset ${url}`);
            return new Response(await readFile(new URL(path, dir)), {
                headers: { "Content-Type": "application/wasm" },
            });
        },
        postMessage(data) { receive(data); },
    });
    realm.self = realm;
    const next = () => new Promise(resolve => { receive = resolve; });
    const ready = next();
    runInContext(await readFile(new URL(worker, dir), "utf-8"), realm);
    assert.equal((await ready).type, "ready", `${label} startup`);
    for (const test of cases) {
        const reply = next();
        realm.onmessage({ data: { input: test.expression, base: 10 } });
        const { value, error } = await reply;
        assert.equal(error, undefined, `${label}: ${test.expression}`);
        checkCase(test, parseNumber(value), label);
        if (test.symbolic) assert.ok(value.includes(test.symbolic), `${label}: ${value}`);
    }
}
console.log(`Direct WASM, web worker, and copied mobile worker: ${cases.length} shared numerical control cases passed.`);
