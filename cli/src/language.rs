use kalk::locale::Locale;
use std::cell::Cell;

thread_local! { static ACTIVE: Cell<Locale> = const { Cell::new(Locale::English) }; }

pub fn active() -> Locale {
    ACTIVE.get()
}
pub fn set(locale: Locale) {
    ACTIVE.set(locale);
}
pub fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
    active().text(en, ru)
}
pub fn russian() -> bool {
    active() == Locale::Russian
}
