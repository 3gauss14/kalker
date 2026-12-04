import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { performance } from 'node:perf_hooks';
import { resolve } from 'node:path';

const [binary, baseline, toleranceArgument = '0.25'] = process.argv.slice(2);
const allowed = Number(toleranceArgument);
if (!binary || !Number.isFinite(allowed) || allowed < 0) {
    console.error('usage: node scripts/benchmark.mjs kalker-exe [baseline.json] [relative-limit]');
    process.exit(2);
}
const cases = {
    startup: ['--version'],
    matrix: ['--raw', 'det(eye(65)+eye(65))'],
    integration: ['--raw', 'integrate(0,pi,sin(x),dx)'],
    roots: ['--raw', 'roots(x^4-1,x,-2,2)'],
};
const env = { ...process.env, ANGLE_UNIT: 'rad', KALKER_LANG: 'en' };
function run(args) {
    const start=performance.now();
    const result=spawnSync(resolve(binary),args,{env,timeout:30_000,stdio:'ignore'});
    if (result.error || result.status !== 0) throw new Error(`benchmark failed: ${args.join(' ')}`);
    return performance.now()-start;
}
const timings={};
for(const [name,args] of Object.entries(cases)){
    run(args);
    const samples=Array.from({length:7},()=>run(args)).sort((a,b)=>a-b);
    timings[name]=Number(samples[3].toFixed(3));
}
console.log(JSON.stringify({unit:'ms',median:timings},null,2));
if (baseline) {
    const expected=JSON.parse(readFileSync(baseline,'utf8')).median;
    for (const [name,actual] of Object.entries(timings)){
        const reference=expected?.[name];
        if (!Number.isFinite(reference)||reference<=0) throw new Error(`Invalid reference for ${name}`);
        if(actual>reference*(1+allowed)){ console.error(`${name}: ${actual} ms exceeds ${reference} ms by more than ${allowed*100}%`); process.exitCode=1; }
    }
}
