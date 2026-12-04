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

## Roadmap extensions

- `use "linear.kalker" as lin` links a definitions-only local module. Refer to
  it as `lin::f(2)`. Parameters may not shadow an export, and aliased modules
  may include unaliased definition files but not refer to another namespace.
  Paths must remain inside the script directory; the linker never evaluates
  module source while checking.
- `kalker --editor-check` accepts a document on stdin and returns JSON
  diagnostics with zero-based UTF-16 locations. It parses only and loads no
  user initialization. The local VS Code extension uses this in trusted
  workspaces; run the check-file task to resolve namespaced imports on disk.
- `--answer-check` accepts finite scalars, Boolean values, matrices and vectors.
  It proves equality when both sources have exact rational/Boolean signatures;
  otherwise it reports numerical agreement, not a proof.
- `verify_precision(expr[,digits[,attempts]])` increases working precision
  until two successive estimates agree at the target scale or the budget
  is exhausted. It reports its stopping reason through `:why`.
- Independent 80-decimal-digit mpmath references cover values near poles,
  both sides of complex cuts, branch points and extreme tails in
  [special-reference.tsv](../kalk/tests/data/special-reference.tsv).
  `python3 scripts/reference-special.py` regenerates the data with mpmath.

## Symbolic commands and tutoring

Use `kalker symbolic diff "sin(x^2)" x` for a symbolic derivative or
`kalker symbolic anti "cos(x)" x` for a checked antiderivative.
The full positional signature is `kalker symbolic OP EXPR VARIABLE [POINT_OR_REPLACEMENT] [ORDER] [ASSUMPTION]`.
Use `_` as the missing-point placeholder. The assumption defaults to `real`;
`positive`, `nonnegative` and `nonzero` restrict rules further.
Unsupported forms return a diagnostic rather than silently making a
numerical approximation or applying an identity on the wrong branch.

Start an interactive exercise with `kalker tutor matrix 42` (also
`calculus`, `number-theory` or `combinatorics`). The tutor only reveals
the next hint or the full solution when asked.

Use `--auto-precision N` (or `:autoprec N` in the REPL) to opt into automatic
higher-precision retries for finite approximate scalars on the desktop backend.
The target is a numerical agreement criterion, not a proof of N correct digits.
`:why` records the actual retry count, working precision and stop condition.

A terminal with ANSI color distinguishes exact, approximate and unclassified
output. `NO_COLOR` disables the status styling; `KALKER_BADGES=0` hides the
unclassified label. Web presentation has a selectable theme and result badges.

Use `eig([0,-1;1,0])` for the eigenvalues, eigenvector columns and absolute
residuals of a real, possibly nonsymmetric square matrix up to 24×24.
`rowop` applies a single stated operation, and `rowverify` checks a proposed
next matrix. In `kalker tutor matrix 42` the tutor presents the operations
one at a time and waits for the learner's matrix.

Exact bounded interval expressions work with `interval(lo,hi)` or
`uncertainty(center,radius)` and arithmetic. Use `uncertainty_linear` for
a linear covariance model. For coherent SI quantities, try
`2 kg·m/s² + 3 N`. Explicit `to` targets must be coherent: for example,
`1 N to kg·m/s²`. A prefixed input such as `3 cm` is normalized to meters.
