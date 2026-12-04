export function exportPreferences(language, base) {
    return `# Shared Kalker preferences\nlanguage = "${language === "ru" ? "ru" : "en"}"\nbase = ${base}\n`;
}

export function importPreferences(source) {
    if (source.length > 65536) throw new Error("size");
    const result = {};
    for (const raw of source.split(/\r?\n/u)) {
        const line = raw.trim();
        if (line.startsWith('[')) break; // Profiles and abbreviations stay CLI-only.
        if (!/^(language|base)\s*=/u.test(line)) continue;
        const lang = /^language\s*=\s*(["'])([A-Za-z0-9._@-]+)\1\s*(?:#.*)?$/u.exec(line);
        const base = /^base\s*=\s*\+?([1-9][0-9]*(?:_[0-9]+)*)\s*(?:#.*)?$/u.exec(line);
        const langCode = lang?.[2].split(/[-_.@]/u)[0].toLowerCase();
        const radix = base ? +base[1].replaceAll("_", "") : NaN;
        if (lang && ["ru","en","c","posix"].includes(langCode) && result.language === undefined) result.language = langCode === "ru" ? "ru" : "en";
        else if (base && result.base === undefined && radix >= 2 && radix <= 36) result.base = radix;
        else throw new Error("invalid");
    }
    if (result.language === undefined && result.base === undefined) throw new Error("empty");
    return result;
}
