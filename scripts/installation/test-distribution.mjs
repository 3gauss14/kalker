import assert from "node:assert/strict";
import { copyFile, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { delimiter, join, resolve } from "node:path";

const binary = process.argv[2];
assert.ok(binary, "usage: node test-distribution.mjs <kalker-binary>");
const temp = await mkdtemp(join(tmpdir(), "kalker-distribution-"));
const name = process.platform === "win32" ? "kalker.exe" : "kalker";
const isolatedBinary = join(temp, name);
const env = { ...process.env };
delete env.KALKER_PORTABLE;
const run = (args, updates = {}) => {
    const child = spawnSync(isolatedBinary, args, {
        env: { ...env, ...updates }, encoding: "utf8", timeout: 10_000,
    });
    if (child.error) throw child.error;
    return child;
};
try {
    await copyFile(resolve(binary), isolatedBinary);
    const version = run(["--version"]);
    assert.equal(version.status, 0, version.stderr);
    assert.match(version.stdout, /kalker \S+ \(commit: [a-f0-9]{40}; build: (debug|release); channel: \S+\)/i);
    const doctor = run(["doctor"], {PATH: [temp, temp, env.PATH].join(delimiter)});
    assert.equal(doctor.status, 0, doctor.stderr);
    assert.match(doctor.stdout, /Portable: no/);
    assert.match(doctor.stdout, /PATH warning: multiple matches/);
    await writeFile(join(temp, "kalker.portable"), "");
    await mkdir(join(temp, "kalker-data", "config"), { recursive: true });
    await writeFile(join(temp, "kalker-data", "config", "default.kalker"), "marker = 57;");
    const portable = run(["doctor"]);
    assert.equal(portable.status, 0, portable.stderr);
    assert.match(portable.stdout, /Portable: yes/);
    assert.match(portable.stdout, /kalker-data[\\/]config/);
    const evaluation = run(["--raw", "marker"]);
    assert.equal(evaluation.status, 0, evaluation.stderr);
    assert.equal(Number(evaluation.stdout.trim()), 57);
    assert.match(run(["doctor"], {KALKER_PORTABLE:"0"}).stdout, /Portable: no/);
    assert.match(run(["--portable", "doctor"], {KALKER_PORTABLE:"0"}).stdout, /Portable: yes/);
    const noUpdateArgs = run(["update"]);
    assert.notEqual(noUpdateArgs.status, 0);
    assert.match(noUpdateArgs.stderr, /trusted-sha256/);
} finally {
    await rm(temp, { recursive: true, force: true });
}
console.log("Distribution flags, portable precedence, PATH diagnostics and update argument checks passed.");
