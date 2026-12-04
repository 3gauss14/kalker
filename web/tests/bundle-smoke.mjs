import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import { createContext, runInContext } from "node:vm";

// Run the emitted worker using worker-like globals, with no window. The
// WebAssembly bytes must come from the production asset, not a mock engine.
const build = new URL("../public/build/", import.meta.url);
const artifacts = await readdir(build);
const worker = artifacts.find(name => /^\d+\.[\da-f]+\.js$/.test(name));
assert.ok(worker, "production build must include the calculator worker");
let receive;
const realm = createContext({
    location: new URL(worker, "https://example.invalid/build/"),
    importScripts() {},
    URL, TextEncoder, TextDecoder, Response, WebAssembly,
    async fetch(url) {
        const path = new URL(url).pathname.split("/").pop();
        assert.ok(artifacts.includes(path) && /\.wasm$/.test(path), `unexpected worker request: ${url}`);
        return new Response(await readFile(new URL(path, build)), {
            headers: { "Content-Type": "application/wasm" },
        });
    },
    postMessage(data) { receive(data); },
});
realm.self = realm;

const next = () => new Promise(resolve => { receive = resolve; });
const ready = next();
runInContext(await readFile(new URL(worker, build), "utf-8"), realm);
assert.equal((await ready).type, "ready");

async function calc(input, base = 10, language = "en", angleUnit = "rad") {
    const result = next();
    realm.onmessage({ data: { input, base, language, angleUnit } });
    return result;
}

assert.match((await calc("pi_hex(1)")).value, /^[=≈] 2$/u);
assert.match((await calc("det([1, 2\n3, 5])")).value, /^[=≈] -1$/u);
assert.equal((await calc("v = 11")).error, undefined);
assert.ok((await calc("2+")).error);
assert.equal((await calc("v+1")).value, "= 12");
assert.match((await calc("20", 16)).value, /14₁₆/);
assert.match((await calc("help zeta")).value, /zeta\(2\)/u);
assert.match((await calc("help solve")).value, /linsolve/u);
assert.match((await calc("ztea(2)")).error, /help zeta/u);
assert.match((await calc(":why")).value, /Exact arithmetic/u);
assert.match((await calc("help zeta", 10, "ru")).value, /Дзета-функция Римана/u);
assert.match((await calc("help система уравнений", 10, "ru")).value, /linsolve/u);
assert.match((await calc("ztea(2)", 10, "ru")).error, /Возможно, имелось в виду/u);
assert.match((await calc(":why", 10, "ru")).value, /Вычисление выполнено точно/u);
assert.match((await calc("help zeta", 10, "en")).value, /Riemann/u);
assert.equal((await calc("1/3")).math.exact, "1/3");
assert.equal((await calc("sin(1)")).math.status, "approximate");
assert.equal((await calc("true")).math.status, "unknown");
assert.equal((await calc("help zeta")).math, undefined);
assert.equal((await calc("cos(180)", 10, "en", "deg")).value, "= -1");
assert.equal((await calc("v+1")).value, "= 12");
console.log("Production worker evaluated fork functions, multiline input, and retained variables.");
