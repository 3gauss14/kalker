### What changed

| Before | Now |
| --- | --- |
| `help` was a static list in the CLI and a link on the web. | `help zeta` opens an example, and `help solve` finds `linsolve`, in the terminal and browser. |
| Long integer expressions could lose a low digit at the selected working precision. | Supported rational/integer expressions retain exact digits; `:why` explains when the result is exact. |
| A solver returned a value without telling you how well it satisfied the equation. | `linsolve_info(A,b)` classifies the outcome, and `linresidual(A,x,b)` checks the candidate. `integratecheck` gives a numerical error estimate. |
| Results and definitions lived mostly in a terminal session. | Run a checked `.kalker` file with `--run`, export typed `--json`, or save and reload a named session. |

### Try it

- `zeta(2)`: compare the exact result `π²/6` with its decimal approximation.
- `gaussquad(x^4, 0, 1, 3)`: integrate a fourth-degree polynomial; expect `0.2`.
- `det([1, 2; 3, 5])`: compute a matrix determinant; expect `-1`.
- In the desktop REPL, type `vagabnd` to see the terminal scene.

### Precision and platform support

The desktop CLI offers adjustable arithmetic precision through `--precision <bits>`.
Use `--raw` to display the computed result without pretty formatting. The browser
and mobile engines use 64-bit floats (roughly 15–16 significant digits). Some
special functions use double precision even in the native build.

### Check the download

Download `SHA256SUMS` with the assets. On Linux run `sha256sum --ignore-missing -c SHA256SUMS`.
On macOS run `shasum -a 256 <downloaded-file>`; on Windows use
`Get-FileHash -Algorithm SHA256 <downloaded-file>` and compare against the manifest.

The checksums identify these published bytes. The packaging normalizes ZIP
timestamps and file modes; this is not a claim that independently compiled
binaries from different toolchains will be byte-for-byte identical.
