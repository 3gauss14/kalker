import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { cases, checkCase, parseNumber } from "./parity.mjs";

const binary = process.argv[2];
assert.ok(binary, "usage: node scripts/parity-cli.mjs path/to/kalker");
const isolated = await mkdtemp(join(tmpdir(), "kalker-parity-"));
const env = { ...process.env, ANGLE_UNIT: "rad", XDG_CONFIG_HOME: isolated,
    HOME: isolated, APPDATA: isolated, LOCALAPPDATA: isolated, USERPROFILE: isolated };
function run(args) {
    const result = spawnSync(resolve(binary), args, { env, encoding: "utf8", timeout: 10_000 });
    if (result.error) throw result.error;
    return result;
}
try {
    for (const test of cases) {
        const expression = test.expression;
        const result = run(["--precision", "128", "--raw", expression]);
        assert.equal(result.status, 0, `${expression}: ${result.stderr}`);
        checkCase(test, parseNumber(result.stdout), "native CLI");
        if (test.symbolic) assert.ok(run([expression]).stdout.includes(test.symbolic), expression);
    }
    assert.notEqual(run(["2+"]).status, 0, "CLI parse failures must exit nonzero");
} finally {
    await rm(isolated, { recursive: true, force: true });
}
console.log(`Native CLI: ${cases.length} cross-backend numerical control cases passed.`);
