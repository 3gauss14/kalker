# Numerical and restricted symbolic methods

These are bounded methods, not a general computer algebra system. Argument
lists use normal Kalker syntax; a pair such as `(0,1)` is a vector.
Names such as `x` and `y` in the binding positions are local only inside
the preceding expression. Endpoints, initial conditions, and options are
evaluated in the surrounding scope.

## Integration, transforms and ODEs

| Function | Meaning and example |
| --- | --- |
| `infinity(sign)` | Signed infinity; use `infinity(1)` or `infinity(-1)` as an endpoint. |
| `quad_split(f,x,points[,tol[,budget]])` | Integrate between successive, strictly monotone breakpoints, then sum. Example: `quad_split(abs(x-0.2),x,(0,0.2,1))`. The point vector has 2–64 entries. |
| `quad_improper(f,x,a,b[,tol[,budget]])` | Finite or infinite endpoints. Example: `quad_improper(exp(-x),x,0,infinity(1))`. Both infinite tails must stabilize separately; this is **not** a principal value. Very slow, oscillatory or unresolved tails can fail. |
| `integrate_info(f,x,a,b[,tol[,budget]])` | Finite straight-segment quadrature. Returns `(estimate,estimatedError,evaluations,poorlyConditioned)`, not a certified error bound. |
| `laplace_num(f,x,s,a,b[,tol[,budget]])` | Integrate `f(x)*exp(-s*x)` over the supplied interval. Example: `laplace_num(1,x,2,0,infinity(1))`. |
| `fourier_num(f,x,w,a,b[,tol[,budget]])` | Integrate `f(x)*exp(-i*w*x)`; `w` is real angular frequency, with no normalization. |
| `ode(f,t,y,t0,y0,t1[,tol[,steps]])` | Adaptive RK4 with step doubling for `y'=f(t,y)`. Example: `ode(y,t,y,0,1,1)`. The result is the final state. A state may be a scalar or a vector of 1–32 scalars; the derivative must have the same shape. Real time, including backward evolution. |
| `ode_info(f,t,y,t0,y0,t1[,tol[,steps]])` | Returns `(finalState,accumulatedLocalErrorEstimate,rhsEvaluations,acceptedSteps,rejectedSteps)`. The error estimate is not a global bound. Not intended for stiff or singular systems. |

Quadrature defaults to a relative target of `1.25e-7` and a shared
100,000-integrand-evaluation budget (32–500,000 allowed). ODE defaults
to `1e-8` and 4,096 attempted steps (up to 32,768). Targets are limited
to `1e-12` through `1e-2`. Rough integrands and stiff equations can fail.
The improper-integral tail check is a heuristic based on declining
absolute shell estimates; it cannot detect every distant feature.
As in normal quadrature, a narrow feature absent from all samples can be missed.

## Derivatives, coefficients, limits and recurrence

Coefficient vectors are in **ascending** powers. Polynomials, residues,
series, data fitting and transforms below use binary64 coefficients or
samples; raising the calculator precision does not make these binary64
algorithms arbitrary precision.

- `differentiate_at(f,x,a[,order])`: numeric derivative (order 1–8).
- `expand_poly(f,x)`, `diff_poly(f,x[,order])`: restricted polynomial
  expansion and differentiation, with polynomial operations and constant
  real divisors. Degree at most 32. Example:
  `diff_poly((x+1)^3,x,2)` returns `(6,6)`.
- `antideriv_poly(f,x)`: polynomial antiderivative with integration
  constant zero; coefficients are checked by differentiation.
- `subs_num(f,x,value)`: evaluate the expression with a temporary
  substitution. Does not output rewritten source code.
- `taylor_at(f,x,a,n)`: returns `c0,...,cn` for powers of `x-a`,
  with order 0–32. Supported analytic calls: `exp`, `ln`, `sin`,
  `cos`, `tan`, `sqrt`, `sinh`, `cosh`. Trig series use radians;
  the selected expansion point must be regular on the real branch.
- `jet_derivative(f,x,a,n)`: evaluate the order-`n` derivative as
  `n! * c_n` from the same structural series rules, without finite
  differencing. Example: `jet_derivative(exp(x)*sin(x),x,0,3)` gives 2.
- `asymptotic_coeffs(kind,n)`: 1–10 coefficients from a fixed family.
  Kind 1 returns the series multiplying
  `exp(-x^2)/(sqrt(pi)*x)` in erfc as `x` goes to positive infinity;
  its entries are for powers `x^0,x^-2,x^-4,...`.
  Kind 2 returns Stirling correction coefficients for log Γ after
  `(x-1/2)*ln(x)-x+ln(2*pi)/2`, for powers `x^-1,x^-3,...`.
  These are asymptotic expansions rather than convergence claims.
- `limit_rational(p,q,a[,side])`: rational limit using ascending
  coefficient vectors, including signed infinite endpoints. Side is
  `-1` (left), `1` (right), or `0` (two-sided, default). A finite pole
  must be represented exactly by the binary64 coefficients and point.
  Example: `limit_rational((-1,0,1),(-1,1),1)` gives 2.
- `limit_num(f,x,a,side[,tol])`: sampled finite-limit estimate,
  returned as `(value,estimatedError)`. It can miss oscillations and
  does not prove a limit exists.
- `residue_rational(p,q,a)`: coefficient of `(x-a)^(-1)` for a real
  rational pole specified exactly at working precision; supports multiple
  poles and cancellations at that point. A regular point has residue 0.
- `recurrence(f,n,v,v0,count)`: returns `(v0,v1,...)`, advancing
  with `n=1,2,...,count`, binding `v` to the previous state. Scalar or
  vector state, at most 4,096 advances. Example:
  `recurrence(n*v,n,v,1,5)`.
- `eval_compare(f,x,points)`: returns rows `(x,f(x),change)`;
  change is the largest absolute real/imaginary component change from
  the previous evaluation, or zero in the first row.
- `interp(xs,ys,x)`: real Newton interpolation on at most 64
  distinct increasing nodes. `polyfit(xs,ys,degree)`: real least-squares
  coefficients using reorthogonalized QR (degree 0–12, up to 4,096 samples).

## Signals and special functions

- `fft(v)` / `ifft(v)` use radix 2 for power-of-two lengths up to 65,536.
  Other lengths up to 2,048 use the direct transform, also available as
  `dft(v)` / `idft(v)`. The forward sign is negative; the inverse
  uses positive sign and divides by the length.
- `convolve(a,b)`: linear, not circular, convolution, with a work
  limit of one million multiply–adds.
- `window(n,kind)`: kind 0 rectangular, 1 Hann, 2 Hamming, 3 Blackman.
  `spectrum(v[,kind])`: full two-sided magnitude `abs(FFT)/n`,
  optionally windowed. It is not a power spectral density.
- `besselj(n,x)`: real Bessel J, nonnegative integer order 0–128,
  `|x| <= 1024`. Cancellation can limit accuracy near zeros or values
  much smaller than binary64 absolute rounding at larger arguments.
- `airyai(x)`, `airybi(x)`: real Airy functions, `-8 <= x <= 100`.
  The implementation uses bounded series and a positive-tail asymptotic
  approximation.
- `polygamma(n,x)`: order 0–8, positive real `x`; order zero is digamma.
- `gammainc_p(a,x)`, `gammainc_q(a,x)`: regularized lower and upper
  incomplete gamma, respectively (`0<a<=100000`, `0<=x<=1000000`).
- `betainc(a,b,x)`: regularized incomplete beta `I_x(a,b)`
  (`0<a,b<=100000`, `0<=x<=1`).
