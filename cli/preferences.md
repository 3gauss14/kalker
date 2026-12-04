# Terminal preferences and sessions

Kalker reads `config.toml` from its configuration directory. Run `kalker doctor` to see the directory or pass `--config PATH` to read another file. `--no-config` skips the preference file. Settings apply in this order: built-in defaults, top-level config, selected profile, environment, CLI flags. Run `kalker config show` or `:config show` to see each value and its origin.

A sample configuration:

```toml
language = "ru"
angle_unit = "rad"
digits = 20
display_digits = "auto"
format = "pretty"
base = 10
scientific_mode = "normal"
timeout_ms = 10000
max_recursion_depth = 250
no_leading_equal = false
history_size = 200
history_save = true
autosave = false
prompt = "calc> "
default_profile = "study"

[profiles.study]
digits = 40

[profiles.hex]
base = 16
format = "raw"

[abbreviations]
gq = "gaussquad()"
q = "1/3"
```

Use `display_digits` or `:display N` to round what is shown without changing arithmetic; `auto` restores the default display. Use either `precision` (bits) or `digits` (decimal working precision) per table. `timeout_ms = 0` disables the timeout. The file accepts single-line TOML strings, decimal integers, booleans, comments, and the tables shown above. Unknown or duplicate keys and unsupported TOML structures are reported with a line number. Select a profile with `--profile hex` or `KALKER_PROFILE=hex`. `:profiles` lists the configured profiles and marks the active profile.

- Press **Tab** to complete built-ins, variables, or user functions, or to expand a configured abbreviation. `:abbr NAME EXPRESSION` makes a temporary abbreviation. `:abbr` lists them.
- When typing a function call, the dim suffix shows its signature. **Ctrl+R** searches command history backward. `:history [N]` prints recent commands with result previews. Disk history is on by default for interactive terminals; set `history_save` explicitly to override it.
- `:vars`, `:functions`, and `:units` list current names. `:unset NAME` removes definitions with that name. `:reset` returns to the starting calculator state. `:undo` and `:redo` track up to 32 changes to definitions or loaded/reset sessions; read-only calculations do not consume undo steps.
- `:save NAME` and `:load NAME` save and load named sessions. `:sessions` lists names and UTC modification dates. `:session rename OLD NEW` never overwrites an existing name. `:session delete NAME` removes the named snapshot.
- Set `autosave = true` or enter `:autosave on` to persist successful inputs atomically. After a crash or a closed terminal, use `:recover` to restore the previous snapshot, or `:discard-recovery` to remove it. Kalker does not execute saved inputs until you ask to load or recover them. An unresolved recovery snapshot is not overwritten; named sessions and profile-specific autosaves stay separate.
