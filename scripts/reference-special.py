#!/usr/bin/env python3
"""Regenerate fixtures using mpmath 1.3.0 at 80 decimal digits.

The generated TSV is committed; Rust/CI tests need no Python or mpmath.
Tolerances reflect binary64-conditioned inputs and algorithms near singularities,
not the accuracy of mpmath.
"""
import mpmath as mp
from pathlib import Path

mp.mp.dps = 80
rows = []
def add(expr, value, rtol):
    rows.append((expr, mp.nstr(mp.re(value), 35), mp.nstr(mp.im(value), 35), rtol))

for k in (8, 16, 23):
    delta = mp.mpf(2)**(-k)
    for sign, symbol in ((1,"+"),(-1,"-")):
        add(f"zeta(1{symbol}2^(-{k}))", mp.zeta(1+sign*delta), "2e-8")
        add(f"zeta(1{symbol}2^(-{k})*i)", mp.zeta(1+sign*1j*delta), "2e-8")
for base in (1, 2, 5):
    for sign, symbol in ((1,"+"),(-1,"-")):
        eps=mp.mpf("1e-7")
        z=-base+sign*1j*eps
        add(f"loggamma(-{base}{symbol}1e-7*i)", mp.loggamma(z), "2e-8")
        add(f"polylog(2,{1+base}{symbol}1e-7*i)", mp.polylog(2,1+base+sign*1j*eps), "2e-9")
for z_string in ("-0.3678793", "-0.34", "-0.367881"):
    # The implementation deliberately uses binary64 internally.
    z=mp.mpf(float(z_string))
    for k in (0,-1):
        add(f"lambertw({z_string},{k})",mp.lambertw(z,k),"2e-8")
for n in (1,2,4,8):
    add(f"polygamma({n},0.125)",mp.polygamma(n,mp.mpf(1)/8),"2e-10")
for n in (3,6,9,12):
    add(f"erfc({n})",mp.erfc(n),"2e-9")
out=Path(__file__).resolve().parents[1]/"kalk/tests/data/special-reference.tsv"
out.write_text("# expression\treal\timaginary\trelative-tolerance\n" + "\n".join("\t".join(row) for row in rows) + "\n", encoding="utf-8")
