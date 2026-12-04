export function normalizeLanguage(tag) {
    return /^ru(?:[-_]|$)/i.test(tag ?? "") ? "ru" : "en";
}

export function text(language, english, russian) {
    return normalizeLanguage(language) === "ru" ? russian : english;
}
