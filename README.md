# Kalker Toolkit

A terminal-first calculator with exact arithmetic, numerical diagnostics,
and a shared Rust/WASM engine. **Kalker Toolkit is a working name** for the
independently developed line in [3gauss14/kalker](https://github.com/3gauss14/kalker),
currently distributed as a fork. The package and executable names still use
`kalk` and `kalker` for compatibility.

[Русский интерфейс](#русский-язык--russian-ui) ·
[Runnable examples](examples/gallery/README.md) ·
[Configuration](cli/preferences.md) ·
[Application notes](docs/foundation.md) ·
[Project roadmap](docs/roadmap.md) ·
[Standalone migration checklist](docs/standalone.md)

Upstream: [PaddiM8/kalker](https://github.com/PaddiM8/kalker). Its website,
package-manager entries and registries distribute upstream Kalker, not this
fork. Keep the upstream attribution and [license](LICENSE) when distributing
this code.

```text
help matrix
zeta(2)
:lang ru
help search система уравнений
```

**Check what actually runs:** `kalker --version` shows the build metadata and
`kalker doctor` locates the executable, configuration and duplicate PATH
entries. The [distribution guide](scripts/installation/README.md) explains
how to use a separately verified Windows release without a Rust toolchain.
A source checkout does not imply that a signed installer has been published.

# Features

* Operators: `+`, `-`, `*`, `/`, `!`
* Groups: `()`, `[]`, `⌈ceil⌉`, `⌊floor⌋`
* [Vectors](https://kalker.xyz/#vectors): (x, y, z, ...)
* [Matrices](https://kalker.xyz/#matrices): [x, y, z; a, b, c; ...]
* [Pre-defined functions and constants](https://kalker.xyz/#functions)
* User-defined functions and variables. `f(x, y) = xy`, `x = 5`
* Root finding using Newton's method (eg. x^2 = 64). Note: estimation and limited to one root
* Derivative of functions (derivatives of noisy functions or of higher order can be a bit inaccurate). `f'(2)`, `sin'(-pi)`
* Integration. `∫(0, pi, sin(x) dx)` or `∫(0, π, sin(x) dx)`, maybe sometimes be slightly off
* Understands fairly ambiguous syntax. Eg. `2sin50 + 2xy`
* Syntax highlighting
* Special-symbol completion on tab. Eg. write `sqrt` and press tab. It will be turned into `√`
* Sum function: `sum(start, to, expression)` Eg. `sum(1, 3, 2n+1)` is the same as `2*1+1 + 2*2+1 + 2*3+1` = `15`
* Piecewise functions: `f(x) = { f(x + 1) if x <= 1; x otherwise }`, pressing enter before typing the final `}` will make a new line without submitting
* Load a file including predefined functions and constants. For example, if you're going to use kalker for physics, you load up your file with physics functions/constants when starting kalker. This is done either using the `-i file` flag or by putting files in a certain directory and then doing `load filename` inside kalker. [More about files here](https://kalker.xyz/#files)
* Different number bases: Either with a format like `0b1101`, `0o5.3`, `0xff` or a format like `1101_2`. The latter does not support letters, as they would be interpreted as variables
* Misc: separate expressions by a semicolon to write them on the same line, use the `ans` variable to get the value of the previously calculated expression

# Installation

## Upstream package-manager entries (not the Toolkit fork)

### macOS (Homebrew)
`brew install kalker`

### macOS (MacPorts)
`sudo port install kalker` ([info](https://ports.macports.org/port/kalker/))

### Arch Linux
`kalker` in the AUR, eg. `yay -S kalker`

### Nix/NixOS
`kalker` in the [`nixpkgs`](https://search.nixos.org/packages?channel=unstable&show=kalker&from=0&size=50&sort=relevance&type=packages&query=kalker) repository.
The most up to date version is also available as a [`flake`](https://search.nixos.org/flakes?channel=unstable&show=kalker&from=0&size=50&sort=relevance&type=packages&query=kalker).

### NetBSD
`pkgin install kalker` (from the [`official repositories`](https://pkgsrc.se/math/kalker))

## Release artifacts

Use [the fork’s releases](https://github.com/3gauss14/kalker/releases) only
when an appropriate Toolkit release has actually been published. The
[upstream releases](https://github.com/PaddiM8/kalker/releases) do not
include Toolkit-specific commands. The manual release workflow can build
artifacts and provenance without publishing automatically.

## Compiling

Use stable Rust from rustup and install `gcc`, `make`, `m4`, and `diffutils`.
On Windows, use an MSYS2 toolchain compatible with GMP/MPFR; see the
[gmp-mpfr-sys build instructions](https://docs.rs/gmp-mpfr-sys/1.6.8/gmp_mpfr_sys/#building-on-windows).

### Build this fork

From the repository root:

```sh
cargo build --locked --release -p kalker
```

The binary is in `target/release` (`kalker.exe` on Windows). The registry command
`cargo install kalker` installs the upstream package, not this checkout. This
fork keeps the upstream application and installer identities for drop-in
use; for a side-by-side installation, keep the standalone binaries in
separate directories. Windows and Android package updates still require
compatible signing and package identities.


# Upstream libraries

These registry links describe upstream libraries; build this project’s WASM from this checkout.

* [kalk](https://crates.io/crates/kalk): The Rust crate that powers it all.
* [@paddim8/kalk](https://www.npmjs.com/package/@paddim8/kalk): JavaScript bindings for `kalk`. This lets you use it in the browser thanks to WebAssembly.
* [@paddim8/kalk-component](https://www.npmjs.com/package/@paddim8/kalk-component): A web component that runs `@paddim8/kalk`, which let's you use kalk in the browser with a command line-like interface.

# Syntax

A complete reference can be found on [the website](https://kalker.xyz).

Scientific notation accepts either case (for example `1e3`, `1E+3`).
Write multiplication by Euler's constant explicitly as `3*e` when a following
digit could look like part of an exponent. Exponentiation binds before unary
minus: `-2^2` is `-4`, whereas `(-2)^2` is `4`. Use `mod` if a remainder with a
signed right operand would be ambiguous with postfix percentage syntax.

Use `zeta(s)` for the Riemann zeta function, for example `zeta(2)`,
`zeta(-1)`, or `zeta(0.5+14i)`. The function has a pole at `s = 1`.
Native builds with `rug` use MPFR for real arguments. Complex arguments
(and real arguments in non-`rug` builds) use a numerical approximation
for `Re(s) >= -4` and `|Im(s)| <= 128`; negative even integers are
handled exactly. The complex approximation does not target arbitrary precision.


## Function symbols in the terminal

Press **Tab** after an ASCII name to insert a conventional function symbol
and parentheses, with the cursor ready for arguments:

| Type then press Tab | Symbol | Example |
| --- | --- | --- |
| `zeta` | `ζ()` | `ζ(2)` |
| `beta_dirichlet` | `β()` | `β(2)` |
| `lambertw` | `W()` | `W(-0.1, -1)` |
| `polylog` | `Li()` | `Li(2, 0.5)` |
| `Re` / `Im` | `ℜ()` / `ℑ()` | `ℜ(3+4i)` |
| `contourint` | `∮()` | `∮(1/z, exp(i*t), 0, 2*pi)` |

These spellings use the same argument order and numerical implementation as
the ASCII names, which remain available in scripts. `help ζ` opens the
canonical function help. Named forms such as `ζ(...)` only select the built-in
in call syntax and do not replace user-defined variables or functions with
that name. If a symbol is already in use, prefer the ASCII spelling.

### Live superscripts and subscripts

While typing in the interactive terminal, `10^2` looks like `10²`,
`10^-2` like `10⁻²`, `1101_2` like `1101₂`, and `log_2(8)` like
`log₂(8)`. This is a preview only: evaluation, saved history, and saved
sessions receive the text you typed. The original marker becomes visible
when you move the cursor immediately after it. Non-integer or parenthesized
powers keep their original notation. Scripts and piped input are unchanged.
Set `KALKER_ASCII_INPUT=1` before launching to disable the live preview.

## Exact result display (fork)

The default decimal display shows an exact form alongside the numerical
value when the input expression can be simplified by an exact rule. Examples:

```text
zeta(2)          = π²/6 ≈ 1.6449340668
2*zeta(2)        = π²/3 ≈ 3.2898681337
1/3+1/7          = 10/21 ≈ 0.4761904762
sqrt(8)+sqrt(2)  = 3√2 ≈ 4.2426406871
sin(pi/3)        = √3/2 ≈ 0.8660254038
```

Rules cover bounded rational arithmetic, powers of π and e, square roots
of small rational numbers, special trigonometric angles and selected exact
values of special functions. They use the parsed expression, not a match
against a nearby decimal result. This is not a general symbolic algebra
system: inputs outside these rules retain the original numerical display.
The symbolic hint does not replace numerical evaluation. Nondecimal and
`--raw` output do not include symbolic hints.

## Math toolkit (fork)

The extended toolkit adds the following functions. Unless stated otherwise,
special functions are numerical approximations, not arbitrary-precision
complex implementations.

| Function | Example and result |
| --- | --- |
| `lambertw(z[, k])` | `lambertw(-0.1, -1) ≈ -3.5771521`. Solves `w*exp(w) = z`; default branch 0, integer branches from −1024 to 1024. Uses binary64. |
| `polylog(s, z)` | `polylog(2, i) = -(pi^2)/48 + i*beta_dirichlet(2)`. General series: `Re(s) >= -1`, `abs(Im(s)) <= 64`, `abs(z) <= 0.99`. Orders 0 and 1 use closed forms; order 2 supports continuation up to `abs(z) <= 1e150`. Special values at `z = 1, -1, i, -i` use zeta, eta or beta with their own limits. |
| `beta_dirichlet(s)` | `beta_dirichlet(2) ≈ 0.9159655942` (Catalan's constant), for `Re(s) >= -128` and `abs(Im(s)) <= 64`. |
| `zetazero(n)` | `zetazero(1) ≈ 0.5 + 14.1347251417i`. Refines a bracket for each of the first 42 positive ordinates; indexes start at 1. |
| `loggamma(z)` | `loggamma(5) = ln(24)`. Analytic logarithm of gamma continued from the positive real axis, taking the upper-side limit on the negative axis. Requires `Re(z) >= -128`, `abs(z) <= 1e6`, and excludes poles. |
| `erf(x)`, `erfc(x)`, `erfinv(x)` | `erf(1) ≈ 0.8427007929`, `erfc(1) ≈ 0.1572992071`, and `erfinv(erf(1)) ≈ 1`. Inputs are real; the inverse requires `-1 < x < 1`. |
| `pi_hex(n)` | `pi_hex(1) = 2` gives the first hexadecimal digit after the point. The output is an integer from 0 to 15. The BBP algorithm does not compute earlier digits; supported indices are 1 to 1,000,000. |
| `bernoulli(n)` | `bernoulli(12) = (-691, 2730)`. Returns the exact numerator and positive denominator; `B_1 = -1/2`. Maximum index 128 with rug, 34 without. |
| `partition(n)` | `partition(19) = 490` and `partition(0) = 1`. Exact integer counts up to index 5000 with rug, 299 without. |
| `rref(A)`, `rref_steps(A)` | `rref([1,2,3; 2,4,6]) = [1,2,3; 0,0,0]`. `rref_steps` returns the starting matrix followed by snapshots through the final result. Input must be a real unitless matrix. |
| `orthogonalize(A)` | `orthogonalize([1,1; 0,1]) = [1,0; 0,1]`. Orthonormalizes **columns** of a real unitless matrix using modified Gram–Schmidt; rejects dependent columns. |
| `gaussquad(f, a, b, n)` | `gaussquad(x^4, 0, 1, 3) ≈ 0.2`. Pass a unary function name or an expression in local `x`. |
| `contourint(f, path, a, b[, n])` | `contourint(1/z, exp(i*t), 0, 2*pi) ≈ 2*pi*i`. Pass unary function names or expressions in local `z` (integrand) and local `t` (path). Defaults to 64 nodes. |

Both quadratures accept 1 to 128 nodes and finite real interval endpoints.
Inputs to both integrators are unitless. The contour integrator uses numerical
differentiation of a smooth path.
These are fixed-order quadratures, not adaptive methods with error bounds.
Rapid oscillation and features smaller than the node spacing can still be
missed. On contours, additive offsets can be separated during numerical
differentiation, but general path expressions may still lose movement that
is below the working precision. Bare `x` inside `gaussquad` is the integration
variable; bare `t` inside a contour path and bare `z` inside its integrand
are local variables. Use an explicit function call if a function name
coincides with one of these variables.

Use the CLI's `--raw` option to print the underlying numeric result without
pretty rounding. `--precision` selects the working number of bits without
implicitly enabling raw output.

## Русский язык / Russian UI

* Запуск на русском: `kalker --lang ru` или `kalker --lang ru "help zeta"`.
* Во время работы: `:lang ru`; возврат к английскому: `:lang en`.
* Для выбора русского по умолчанию задай переменную окружения `KALKER_LANG=ru`.
* В вебе и мобильной сборке выбери **Русский** в меню языка. Если настройки
  ещё нет, используется язык браузера; выбор сохраняется локально.
* `help матрицы` и `help search система уравнений` ищут по-русски.
  Имена функций, команды, формат чисел и JSON не меняются.
  Отдельные системные ошибки могут содержать исходный текст ОС.

## Interactive guide and reproducible calculations

Type `help` for the short guide, `help matrix` for a category,
`help zeta` for a function, or `help solve` to search by task. In a terminal,
Tab completes topics and function names. The catalogue's examples are evaluated
in the test suite. Misspelled calls may suggest a nearby function and its help.

| CLI input | Purpose |
| --- | --- |
| `:why` | Explain why the previous result has an exact form, or why it is numerical. |
| `:digits 40` | Use at least 40 decimal digits of working precision in the native calculator. This is not a guarantee of 40 correct output digits. Noninteractive equivalent: `--digits 40`. |
| `:timeout 2000` | Set a per-evaluation limit in milliseconds; `0` disables the limit. The CLI starts at 10 seconds. Ctrl+C cancels a running interactive evaluation at the next cancellation check; individual native operations may delay that check. |
| `:format pretty\|raw\|json\|latex\|markdown` | Choose human-readable, raw, machine-readable, or copyable math output. Markdown uses a LaTeX display block. |
| `:save notes`, `:load notes` | Replay a named session, storing successful inputs with their working precision. Does not export history, startup files, or presentation settings; load under the same startup inputs and angle mode. Existing saves are not overwritten. |
| `:run path/to/file.kalker` | Run an explicit file in the REPL. `#` starts a comment; semicolons separate statements. `assert(condition)` fails if the Boolean condition is false. |
| `plot(sin(x),x,-π,π)` | Draw a sampled real graph in the terminal using Braille. `plotc(exp(i*t),t,0,2*pi)` draws a complex trajectory. The renderer skips invalid/gapped samples, limits work, and cannot prove continuity. |

Run a script without opening the REPL:

```sh
kalker --run examples/linear-system.kalker
kalker --json "1/3"
```

The versioned JSON envelope is `{"schema":1,"result":…}`. Results contain a
typed `value`, nullable `exact` expression, `approximate` flag, and
`explanation`. Real and imaginary components are decimal **strings**, so
consumers do not silently narrow the working precision to binary64. Vectors
and matrices preserve shape; Boolean values remain Boolean. Declarations have
`"result":null`. Failed noninteractive calculations return nonzero status and
an error on stderr, not malformed JSON on stdout.

## Exact results and numerical diagnostics

The exact path uses source digits, arbitrary-size integers and reduced rational
arithmetic for supported scalar expressions: decimal/scientific/radix literals,
basic rational operations (including supported variables and `ans`), integer
powers, percentages and nonnegative factorials, with explicit work bounds. Supported symbolic identities retain
π and square roots. The numeric backend handles everything outside that subset;
a nearby decimal is not evidence that a symbolic equality holds. `:why`
explains the provenance instead of inferring it from printed digits.

* `rref_ops(A)` returns records `(code,target,source,factor,matrix)`.
  Rows are 1-based. Codes 0–4 are initial, swap, divide, row subtraction, and
  tolerance cleanup. An unused row index is 0.
* `linsolve_info(A,b)` returns `(status,solution,residual,ill,pivot_score)`.
  Status 1 means unique; 0 inconsistent; 2 infinitely many; −1 numerical failure.
  An unavailable field is `()`. `linresidual(A,x,b)` checks the Euclidean
  norm of `Ax−b`. A small residual is not proof of a small solution error.
* `roots(x^2-2,x,-2,2)` searches a finite interval. Each reported row has the
  candidate, its absolute residual, final search width, and a conditioning
  warning. A finite search can miss roots, including tangencies.
  `rootcheck(x^2-2,x,1.4)` reports residual, estimated slope, estimated
  correction and a conditioning warning at a supplied point.
* `integratecheck(0,1,x^2,dx)` reports the integral estimate, estimated error,
  number of evaluations and a conditioning/cancellation warning. Optional
  arguments set tolerance and budget. Fixed-order samples and adaptive error
  estimates are not certified bounds.

The native CLI supports working precision above binary64, while web and mobile
use binary64 (roughly 15–16 significant digits). Some special functions are
still limited to binary64 on all platforms. See `help ln`, `help zeta` and
the individual help entries for domain, branch and pole conventions.
CI checks common numerical controls across native, direct WASM, web and
mobile. The manual release workflow packages Windows, Linux and macOS binaries
with a verified SHA-256 manifest; it does not publish to registries.

## Everyday toolkit (fork)

Type `help` inside the CLI to browse or search for functions.

| Function | Example or convention |
| --- | --- |
| `rank(A)`, `inv(A)`, `eye(n)` | Numerical rank, square matrix inverse, and identity of size 1–256. The matrix must have finite, real, unitless entries. |
| `linsolve(A, b)` | `linsolve([1,1; 1,-1], (3,1)) = (2,1)`. The right-hand side can also be a one-column matrix. For infinitely many solutions, it returns `(x0, N)`, meaning `x = x0 + N*t` for arbitrary parameters `t`. An inconsistent system reports no solutions. This does not replace the ordinary `{x+y=3; x-y=1}` syntax. |
| `minor(A, i, j)` | Determinant after deleting row `i` and column `j` of a square matrix. Indices start at 1. This is the minor, without the cofactor sign. |
| `dot(u, v)`, `cross(u, v)` | Dot product and 3D cross product, e.g. `cross((1,0,0), (0,1,0)) = (0,0,1)`. |
| `norm(v)`, `normalize(v)`, `angle(u, v)` | Euclidean norm, unit vector, and angle in radians. A zero direction is not allowed for normalization or angle. |
| `proj(u, v)`, `dist(u, v)` | Orthogonal projection of `u` onto nonzero `v`, and Euclidean distance. |
| `median(v)`, `variance(v)`, `stdev(v)` | Median, population variance (divide by `n`), and population standard deviation. |
| `wmean(v, w)`, `quantile(v, p)`, `corr(x, y)` | Weighted mean with nonnegative weights and positive total; linear interpolation at index `p*(n-1)` in sorted data, with `0 <= p <= 1`; Pearson correlation (undefined for constant data). |
| `clamp(x, a, b)` | `clamp(7, 0, 5) = 5`; requires ordered bounds. |
| `roundto(x, n)` | Round to `n` decimal places (`-15..=15`), or to tens, hundreds, etc. for negative `n`. Ties in the evaluated value round away from zero. |
| `lerp(a, b, t)` | `lerp(10, 20, 0.25) = 12.5`; supports extrapolation outside `0..=1`. |
| `rat(x, maxden)` | Closest fraction within the denominator bound, returned as `(numerator, denominator)`. For example, `rat(pi, 1000) = (355, 113)`. Denominator limit: 1–1,000,000; numerator magnitude must fit within `2^53-1`. |
| `isprime(n)`, `factor(n)`, `divisors(n)` | Primality, prime factors in order with multiplicities, and positive divisors in order. Factorization of a negative number begins with `-1`. Zero has no finite factor or divisor list. |
| `powmod(a, b, m)` | `powmod(7, 128, 13) = 3`; uses `b >= 0` and `m > 0`. These four integer functions accept integers with magnitude at most `2^53-1`. |

Use nonempty, finite, real, unitless vectors for geometry and statistics.
Matrix rank and solutions to nearly singular systems depend on numerical precision.
For comparisons between approximate results, use an explicit tolerance, for
example `abs(integrate(0, pi, sin(x), dx) - 2) < 10^(-8)`. The ordinary
comparison operators no longer apply a hidden absolute tolerance.
Nonlinear equation solving is numerical: it searches for one root from a
starting point, not all mathematical solutions.

# Contributing

## kalk and cli (Rust)

Run from the root:

```sh
cargo run --locked -p kalker
cargo test --locked --workspace
cargo test --locked -p kalk --no-default-features
```

Use `rustfmt` on Rust changes. When asserting approximate values, compare
against an explicitly chosen tolerance.

## web (Svelte, TypeScript, Sass)

Follow the [source build instructions](web/README.md#build-this-fork-from-source)
to build local WASM and the frontend from the same checkout.

## mobile (Android)

Follow the [Android build instructions](mobile/README.md). The mobile build
uses this checkout's web bundle rather than the upstream npm package.

### More Toolkit workflows

```text
kalker symbolic diff "sin(x^2)" x
kalker tutor matrix 42
kalker --answer-check "[1/3,1/2]" "[2/6,2/4]"
```

See [the remaining rollout checks](docs/roadmap.md) before treating a
prepared installation or release path as a published binary.
