# Bounded symbolic calculus

`kalker symbolic OP EXPR VARIABLE [POINT_OR_REPLACEMENT] [ORDER] [ASSUMPTION]`

Use shell quoting around formulas and use `_` when skipping an optional
positional argument. The same operations are exposed through
`kalk::symbolic_calculus::run`. Output may be reused as a Kalker
expression except for display-only limit messages and big-O annotations.

| Operation | Example | Scope |
| ---- | ---- | ---- |
| `diff` | `kalker symbolic diff 'sin(x^2)/(x+1)' x` | Structural product, quotient, chain and power rules for supported elementary calls; order 1–8. A variable exponent requires a demonstrably positive base. |
| `anti` | `kalker symbolic anti '3/(2*x+1)' x` | Rational-coefficient polynomials; sums and constant multiples; reciprocal/powers of affine expressions and real `sin`, `cos`, `sinh`, `cosh`, `exp`, `ln` of affine expressions. The returned antiderivative is one representative, without the arbitrary constant. Each candidate is verified by symbolic differentiation and formal rational comparison, not numerical spot checks. |
| `lim` | `kalker symbolic lim '(1-cos(x))/x^2' x 0` | Finite rational and supported elementary limits. Use `0+`/`0-` for one-sided limits and `inf`/`-inf` for rational and selected elementary limits at infinity. Opposite one-sided infinities are identified rather than averaged. |
| `taylor` | `kalker symbolic taylor 'exp(x)*sin(x)' x 0 3` | Exact rational coefficients where possible, or symbolic coefficients at finite rational centers. Order 0–16. Supports ordinary arithmetic and regular real `exp`, `ln`, `sqrt`, `sin`, `cos`, `tan`, and their hyperbolic variants. |
| `asymptotic` | `kalker symbolic asymptotic '(x+1)/(x-1)' x inf 2` | Laurent expansion of rational functions and supported analytic expansions in the reciprocal variable, such as exp(1/x), at signed infinity, order 0–12. A decaying affine exponential is smaller than every inverse power. |
| `expand` | `kalker symbolic expand '(x+1)^3' x` | Expand rational-coefficient polynomial products and powers exactly. |
| `subs` | `kalker symbolic subs '(x+1)^2' x 'x-1'` | Structural substitution, not numeric evaluation or replacement in text. |
| `simplify` | `kalker symbolic simplify 'sqrt(x^2)' x _ 1 nonnegative` | Conservative real simplifications and explicitly scoped assumptions. |

Assumptions are `real` (default), `positive`, `nonnegative`, or
`nonzero`. For example, `sqrt(x^2)` simplifies to `abs(x)` for real
`x` and to `x` under nonnegativity; `x/x` remains unchanged unless
nonzero is established. Formulas are valid on the common real domain of
input and output. A transformation does not fill holes in the input domain,
and a one-sided limit does not define the value at its endpoint.

The symbolic parser uses an isolated context and one chosen variable; it does
not execute statements or load user functions. Write exact fractions such
as `1/10` rather than arbitrary decimal literals. The supported decimals
have a small exact binary denominator, e.g. `0.5`. Non-elementary
antiderivatives, unsupported branches, and computations beyond the expression
budget report errors rather than substitute a numeric answer.
