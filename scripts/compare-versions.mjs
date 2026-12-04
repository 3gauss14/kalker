import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const [left, right, casesFile, toleranceArgument = '1e-10'] = process.argv.slice(2);
const tolerance = Number(toleranceArgument);
if (!left || !right || !casesFile || !Number.isFinite(tolerance) || tolerance < 0) {
    console.error('usage: node scripts/compare-versions.mjs old-exe new-exe cases.txt [relative-tolerance]');
    process.exit(2);
}
const cases = readFileSync(casesFile, 'utf8').split(/\r?\n/u)
    .map(line => line.trim()).filter(line => line && !line.startsWith('#'));
if (cases.length === 0 || cases.length > 2000) throw new Error('Expected 1–2000 expressions');
function evaluate(binary, expression) {
    const run = spawnSync(resolve(binary), ['--json', expression], { encoding: 'utf8', timeout: 15_000, maxBuffer: 8 * 1024 * 1024 });
    if (run.error) return { error: run.error.code ?? 'spawn_failed' };
    if (run.status !== 0) return { error: (run.stderr ?? '').trim() };
    try { return JSON.parse(run.stdout); } catch { return { error: 'invalid JSON' }; }
}
function compare(a, b) {
    if (a === b) return true;
    if (typeof a !== typeof b || a == null || b == null) return false;
    if (typeof a !== 'object') return false;
    if (a.type === 'number' && b.type === 'number') {
        return a.unit === b.unit && ['real','imaginary'].every(key => {
            if (a[key] === b[key]) return true;
            const x=Number(a[key]), y=Number(b[key]);
            return Number.isFinite(x) && Number.isFinite(y) && Math.abs(x-y) <= tolerance * Math.max(Number.MIN_VALUE, Math.abs(x),Math.abs(y));
        });
    }
    const keys = Object.keys(a).filter(k => k !== 'explanation');
    return keys.length === Object.keys(b).filter(k=>k !== 'explanation').length &&
        keys.every(k=>Object.hasOwn(b,k) && compare(a[k],b[k]));
}
let differences = 0;
for (const expression of cases) {
    const a=evaluate(left,expression), b=evaluate(right,expression);
    if (!compare(a,b)) {
        console.log(JSON.stringify({expression, before:a, after:b}));
        differences++;
    }
}
console.error(`${cases.length} expressions compared; ${differences} differences`);
process.exitCode = Number(differences > 0);
