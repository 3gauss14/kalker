import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

export const cases = JSON.parse(await readFile(new URL("./parity-cases.json", import.meta.url)));

// A small deterministic sample of dot-product distributivity/property cases.
for (const n of [-5, -2, 1, 4, 7]) {
    const a = n + 4, b = 4 - n, c = n * 2;
    cases.push({
        expression: `dot((${n},${a}),(2,3)+(${b},${c}))`,
        expected: n * (2 + b) + a * (3 + c),
    });
}

export function checkNumber(actual, expected, label) {
    // Includes rounding of browser display (10 decimal digits) and modest
    // platform variation in library/elementary computations.
    const tolerance = 2e-10 * Math.max(1, Math.abs(expected));
    assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= tolerance,
        `${label}: expected ${expected}, got ${actual} (tolerance ${tolerance})`);
}

export function parseNumber(output) {
    const num = String.raw`(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?`;
    for (const piece of output.trim().split(/[=≈]/)) {
        const value = piece.replace(/\s/g, "");
        const complex = value.match(new RegExp(`^([+-]?${num})([+-])(${num})i$`));
        if (complex) return [Number(complex[1]), Number(complex[2] + complex[3])];
        if (value !== "" && Number.isFinite(Number(value))) return [Number(value), 0];
    }
    throw new Error(`Unsupported numeric output for control case: ${output}`);
}

export function checkCase(test, [real, imaginary], label) {
    checkNumber(real, test.expected, `${label}: ${test.expression} (real)`);
    checkNumber(imaginary, test.imaginary ?? 0, `${label}: ${test.expression} (imaginary)`);
}
