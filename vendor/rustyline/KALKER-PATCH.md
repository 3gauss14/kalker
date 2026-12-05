# Rustyline 7.1.0

Source: the published [rustyline 7.1.0](https://crates.io/crates/rustyline/7.1.0)
crate, under its original MIT license. Only the manifest and library source
are vendored (no examples, build artifacts, or vendored dependencies).

Kalker needs a narrower Unicode preview to leave the underlying editor buffer
unchanged. Rustyline's syntax highlighting API requires the same width as the
original text. Our small patch adds a separate plain-text display hook, with a
mapped UTF-8 cursor offset, and measures that projection before applying colors.
History, bindings, completion, hints and validation still read the raw buffer.
The hook defaults to off for other helpers.
