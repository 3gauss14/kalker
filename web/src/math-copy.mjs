const escapeText = text => text.replace(/[\\{}%$&#_^~]/gu, c => ({
    "\\":"\\textbackslash{}", "{":"\\{", "}":"\\}", "%":"\\%", "$":"\\$", "&":"\\&", "#":"\\#", "_":"\\_", "^":"\\textasciicircum{}", "~":"\\textasciitilde{}",
})[c]);
export function copyPayload(result, format) {
    if (!result || result.kind !== "math") return "";
    const body = result.value.replace(/^[=≈]\s*/u, "").trim();
    if (format === "plain") return body;
    const candidate = result.exact ?? body;
    const fraction = /^([+-]?\d+)\/([1-9]\d*)$/u.exec(candidate);
    const radical = /^([+-]?(?:\d+)?)√(\d+)$/u.exec(candidate);
    const scalar = /^[+-]?\d+(?:\.\d+)?(?:e[+-]?\d+)?$/iu.test(candidate);
    const latex = fraction ? `\\frac{${fraction[1]}}{${fraction[2]}}`
        : radical ? `${radical[1]}\\sqrt{${radical[2]}}`
        : scalar ? candidate.replace(/e([+-]?\d+)$/iu, (_, e) => `\\times 10^{${e}}`)
        : `\\text{${escapeText(body).replace(/\s+/gu," ")}}`;
    return format === "markdown" ? `$$\n${latex}\n$$` : latex;
}
