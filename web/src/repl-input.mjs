const keywords = new Set(['if', 'otherwise', 'and', 'or', 'mod', 'true', 'false', 'not']);
const operators = /^[+\-/*%^!≈×÷⋅∧∨¬ᵀ=<>≠≥≤]|^\^T$/u;

// Returning tokens rather than HTML keeps the source immutable and gives the
// view no reason to interpret calculator input or errors as markup.
export function tokenize(source) {
    const pattern = /0[box][a-zA-Z0-9]+|\^T|!=|[<>]=?|[^!-@\s|^⌊⌋⌈⌉≈\[\]{}⟦⟧≠≥≤⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎×÷⋅∧∨¬ᵀ][^!-@\s|^⌊⌋⌈⌉≈\[\]{}⟦⟧≠≥≤⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎×÷⋅∧∨¬ᵀ]*[0-9]*|\s+|./gu;
    return Array.from(source.matchAll(pattern), ([text]) => ({
        text,
        kind: keywords.has(text) || operators.test(text)
            ? 'operator'
            : /^(?:[\p{L}_]|[∫Σ∑∏√∛])/u.test(text)
                ? 'identifier'
                : 'plain',
    }));
}

export function baseCommand(source) {
    const command = source.trim();
    if (!/^base(?:\s|$)/u.test(command)) return undefined;
    const match = /^base[ \t]+([0-9]+)$/u.exec(command);
    if (!match) return null;
    const radix = Number(match[1]);
    return Number.isInteger(radix) && radix >= 2 && radix <= 49 ? radix : null;
}
