use super::*;
use num_traits::{One, Zero};

const MAX_ROWS: usize = 4_096;

fn bounded(value: KalkValue, max: i128) -> Result<usize, KalkError> {
    let value = integer(value)?;
    if !(0..=max).contains(&value) {
        return Err(error(&format!("Expected an integer between 0 and {max}")));
    }
    Ok(value as usize)
}

fn row(rows: &mut Vec<KalkValue>, digits: &[i128]) -> Result<(), KalkError> {
    if rows.len() == MAX_ROWS {
        return Err(error("Enumeration exceeds the 4096-row output limit"));
    }
    rows.push(integers(digits.iter().copied())?);
    Ok(())
}

pub fn combinations(n: KalkValue, k: KalkValue) -> Result<KalkValue, KalkError> {
    let (n, k) = (bounded(n, 64)?, bounded(k, 64)?);
    let mut rows = Vec::new();
    if k <= n {
        let mut current: Vec<i128> = (1..=k as i128).collect();
        loop {
            row(&mut rows, &current)?;
            let Some(i) = (0..k).rev().find(|&i| current[i] < (n - k + i + 1) as i128) else {
                break;
            };
            current[i] += 1;
            for j in i + 1..k {
                current[j] = current[j - 1] + 1;
            }
        }
    }
    Ok(v(rows))
}

pub fn permutations(n: KalkValue, k: KalkValue) -> Result<KalkValue, KalkError> {
    fn visit(
        n: usize,
        k: usize,
        used: u64,
        prefix: &mut Vec<i128>,
        rows: &mut Vec<KalkValue>,
    ) -> Result<(), KalkError> {
        if prefix.len() == k {
            return row(rows, prefix);
        }
        for i in 0..n {
            if used & (1 << i) == 0 {
                prefix.push(i as i128 + 1);
                visit(n, k, used | (1 << i), prefix, rows)?;
                prefix.pop();
            }
        }
        Ok(())
    }
    let (n, k) = (bounded(n, 64)?, bounded(k, 64)?);
    let mut rows = Vec::new();
    if k <= n {
        visit(n, k, 0, &mut Vec::with_capacity(k), &mut rows)?;
    }
    Ok(v(rows))
}

pub fn partitions(n: KalkValue) -> Result<KalkValue, KalkError> {
    fn visit(
        remaining: usize,
        min: usize,
        values: &mut Vec<i128>,
        rows: &mut Vec<KalkValue>,
    ) -> Result<(), KalkError> {
        if remaining == 0 {
            return row(rows, values);
        }
        for x in min..=remaining {
            if x != remaining && x > remaining / 2 {
                continue;
            }
            values.push(x as i128);
            visit(remaining - x, x, values, rows)?;
            values.pop();
        }
        Ok(())
    }
    let mut rows = Vec::new();
    visit(bounded(n, 64)?, 1, &mut Vec::new(), &mut rows)?;
    Ok(v(rows))
}

pub fn sieve(n: KalkValue) -> Result<KalkValue, KalkError> {
    let n = bounded(n, 100_000)?;
    let mut prime = vec![true; n + 1];
    let mut p = 2;
    while p * p <= n {
        if prime[p] {
            for i in (p * p..=n).step_by(p) {
                prime[i] = false;
            }
        }
        p += 1;
    }
    integers((2..=n).filter(|&i| prime[i]).map(|i| i as i128))
}

pub fn totient(n: KalkValue) -> Result<KalkValue, KalkError> {
    let mut n = integer(n)?;
    if !(1..=1_000_000_000_000).contains(&n) {
        return Err(error("Totient takes a positive integer ≤ 10^12"));
    }
    let mut value = n;
    let mut p = 2;
    while p * p <= n {
        if n % p == 0 {
            value -= value / p;
            while n % p == 0 {
                n /= p;
            }
        }
        p = if p == 2 { 3 } else { p + 2 };
    }
    if n > 1 {
        value -= value / n;
    }
    output(value)
}

fn egcd(mut a: i128, mut b: i128) -> (i128, i128, i128) {
    let (mut x0, mut x1, mut y0, mut y1) = (1, 0, 0, 1);
    while b != 0 {
        let q = a / b;
        (a, b) = (b, a % b);
        (x0, x1) = (x1, x0 - q * x1);
        (y0, y1) = (y1, y0 - q * y1);
    }
    if a < 0 {
        (-a, -x0, -y0)
    } else {
        (a, x0, y0)
    }
}

pub fn xgcd(a: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    let (g, x, y) = egcd(integer(a)?, integer(b)?);
    integers([g, x, y])
}

pub fn congruence(a: KalkValue, b: KalkValue, m: KalkValue) -> Result<KalkValue, KalkError> {
    let (a, b, m) = (integer(a)?, integer(b)?, integer(m)?);
    if m <= 0 {
        return Err(error("A congruence modulus must be positive"));
    }
    let (g, x, _) = egcd(a, m);
    if b % g != 0 {
        return Err(error("Inconsistent linear congruence"));
    }
    let period = m / g;
    integers([(x * (b / g)).rem_euclid(period), period])
}

pub fn crt(residues: KalkValue, moduli: KalkValue) -> Result<KalkValue, KalkError> {
    let (residues, moduli) = (vector(residues)?, vector(moduli)?);
    if residues.is_empty() || residues.len() != moduli.len() || residues.len() > 128 {
        return Err(error(
            "CRT requires equally sized nonempty vectors of at most 128 entries",
        ));
    }
    let (mut result, mut period) = (0, 1);
    for (r, m) in residues.into_iter().zip(moduli) {
        let (r, m) = (integer(r)?, integer(m)?);
        if m <= 0 {
            return Err(error("All CRT moduli must be positive"));
        }
        let (g, x, _) = egcd(period, m);
        let delta = r.rem_euclid(m) - result;
        if delta % g != 0 {
            return Err(error("Inconsistent congruences"));
        }
        let factor = m / g;
        let k = ((delta / g) * x).rem_euclid(factor);
        result += period * k;
        period *= factor;
        if period > SAFE {
            return Err(error(
                "CRT solution modulus exceeds the shared integer range",
            ));
        }
    }
    integers([result, period])
}

pub fn continued_fraction(x: KalkValue, n: KalkValue) -> Result<KalkValue, KalkError> {
    let mut q = fraction(x)?;
    let n = bounded(n, 256)?;
    let mut coefficients = Vec::new();
    for _ in 0..n {
        let floor = q.floor().to_integer();
        coefficients.push(output(
            floor
                .to_i128()
                .ok_or_else(|| error("Continued fraction coefficient is too large"))?,
        )?);
        q -= BigRational::from_integer(floor);
        if q.is_zero() {
            break;
        }
        q = q.recip();
    }
    Ok(v(coefficients))
}

pub fn convergents(a: KalkValue) -> Result<KalkValue, KalkError> {
    let entries = vector(a)?;
    if entries.len() > 256 {
        return Err(error(
            "At most 256 continued fraction coefficients are supported",
        ));
    }
    let (mut p0, mut p1, mut q0, mut q1) =
        (BigInt::zero(), BigInt::one(), BigInt::one(), BigInt::zero());
    let mut result = Vec::new();
    for (i, term) in entries.into_iter().enumerate() {
        let term = integer(term)?;
        if i != 0 && term <= 0 {
            return Err(error(
                "Continued fraction coefficients after the first must be positive",
            ));
        }
        (p0, p1) = (p1.clone(), &p1 * term + p0);
        (q0, q1) = (q1.clone(), &q1 * term + q0);
        result.push(out_fraction(&BigRational::new(p1.clone(), q1.clone()))?);
    }
    Ok(v(result))
}
