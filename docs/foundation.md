# Toolkit foundation: working interfaces

The [roadmap](roadmap.md) distinguishes working features from remaining work.
Limits are part of the interface: a numerical estimate is not a proof, and a
bounded exact search may reject a problem it cannot finish within its budget.

## Terminal and data

- `kalker --version`, `kalker doctor`, `kalker config show`.
- See [configuration and REPL commands](../cli/preferences.md) for profiles, history, abbreviations, sessions, undo and output precision.
- `kalker --batch`: one UTF-8 expression per line, one versioned JSON reply per
  line; nonzero exit if any request failed. Errors include a stable `code`.
  Successful definitions persist; failed requests roll back.
- `kalker --check file.kalker` parses without evaluating. `--run file.kalker`
  evaluates. In either mode, `use "relative.kalker"` imports a module under
  the script directory; imports are bounded, deduplicated and cycle-checked.
- `--import-csv data.csv` accepts a rectangular numeric CSV, not formulas,
  quoted cells or headers. `--export-csv "expr"` writes finite real numeric
  results to stdout. Redirect explicitly to save a file.
- [VS Code support](../editors/vscode/README.md) is a local grammar plus tasks,
  not a published extension or a language server.

## Mathematics

- Exact matrix numerators and denominators are passed separately:
  `linsolveq([1,1;1,-1],[1,1;1,1],[3,1],[1,1])`. The output gives status,
  a particular solution, a null-space basis and one-based free columns.
- Numerical LU/QR/Cholesky/SVD provide factors, not exact forms.
  `eigh` computes eigenpairs for real symmetric matrices; for a proposed
  real eigenpair use `eigencheck`. The dense routines have size bounds.
- Polynomial coefficients go in **ascending** powers for `polydiv`,
  `polyfactor`, `polyroots`, `polyisolate` and calculus polynomial tools.
  `charpoly` instead returns **descending** coefficients. An exact polynomial
  coefficient can be a pair `(numerator,denominator)`.
- Approximate complex roots report normalized residuals. For certified real
  isolating intervals and multiplicities, use `polyisolate`; it can fail
  rather than silently produce an uncertified interval.
- See [numerical extensions](../kalk/NUMERICAL_EXTENSIONS.md) for integration,
  IVPs, series coefficients, limited symbolic polynomial operations and
  transform conventions. This is not a general computer algebra system.
- `linregress(x,y)` returns slope, intercept, R² and residuals;
  `seeded_uniform(seed,n)` is reproducible and is not for cryptography.

## Graphics and comparison

```sh
kalker 'plotsvg([sin(x),cos(x)],x,-3,3)' > waves.svg
node scripts/compare-versions.mjs ./older/kalker ./target/release/kalker scripts/compare-cases.txt
node scripts/benchmark.mjs ./target/release/kalker > baseline.json
node scripts/benchmark.mjs ./target/release/kalker baseline.json 0.25
```

`plotmarks` and `plottangent` are sampled visual aids, not certified root or
extremum detection. SVG generation writes to stdout and does not change
calculator variables. Compare builds with the same configuration. Benchmark
thresholds are most useful on an otherwise idle machine, with the same
hardware and toolchain. The comparison tool checks typed shape, exact
labels, errors and numerical values; numerical tolerance is binary64-based.

The standalone web build caches its application assets after the first
successful load. This does not synchronize private sessions or cache user
expressions. Choose a language with the existing selector.

## Precision and study aids

- `verify_precision(sqrt(2))` compares the current result with a calculation at
  higher working precision on the adjustable-precision backend. Agreement is
  evidence, not proof. `:display N` changes the printed digits independently.
- `:why` reports stopping information after legacy integration and Newton solves.
  `integrate_info` and `ode_info` expose more detailed reports.
- `interval_mul(uncertainty(10,(1,10)),[2,3])` propagates a rational worst-case
  enclosure. Values are returned as rational endpoint pairs; these are not
  statistical intervals. Intervals that divide through zero are rejected.
- `qty` constructs explicit SI dimension tuples; `qty_add` rejects unlike
  dimensions. Compound unit strings are not parsed as these tuples.
- Temperature unit codes for `tempconvert` and `tempdelta` are 0 Celsius,
  1 Kelvin, 2 Fahrenheit. Use `tempdelta` for differences, not absolute values.
- `kalker --answer-check "1/2" "1/3+1/6"` checks a scalar answer. Exact and
  numerical agreement are labeled separately.
- `node scripts/make-exercises.mjs linear 42 5` generates a worksheet.
  Add `--hint 2 1` for the first hint on question 2; levels 2 and 3 give
  further hints without printing the answer.
- `:copy [plain|latex|markdown]` uses the available OS clipboard command.
  The web interface copies plain output and imports/exports the common
  language and base settings via a small TOML file.
- `kalker --simplify-real x "sqrt(x^2)"` rewrites a small set of real-variable identities without evaluating the expression.
