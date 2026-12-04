use super::*;
use num_traits::{One, Signed, Zero};

type Q = BigRational;
type Poly = Vec<Q>;
const MAX_DEGREE: usize = 16;

fn trim(p: &mut Poly) {
    while p.last().is_some_and(Zero::is_zero) {
        p.pop();
    }
}

fn read(value: KalkValue) -> Result<Poly, KalkError> {
    let v = vector(value)?;
    if v.is_empty() || v.len() > MAX_DEGREE + 1 {
        return Err(error(
            "Expected 1 to 17 polynomial coefficients, constant term first",
        ));
    }
    let mut p: Poly = v.into_iter().map(fraction).collect::<Result<_, _>>()?;
    trim(&mut p);
    Ok(p)
}

fn write(p: &[Q]) -> Result<KalkValue, KalkError> {
    if p.is_empty() {
        return Ok(v([out_fraction(&Q::zero())?]));
    }
    Ok(v(p
        .iter()
        .map(out_fraction)
        .collect::<Result<Vec<_>, _>>()?))
}

fn divrem(a: &[Q], b: &[Q]) -> Result<(Poly, Poly), KalkError> {
    if b.is_empty() {
        return Err(error("Polynomial division by zero"));
    }
    let mut r = a.to_vec();
    let mut q = vec![Q::zero(); a.len().saturating_sub(b.len()) + 1];
    while r.len() >= b.len() {
        let shift = r.len() - b.len();
        let k = r.last().unwrap() / b.last().unwrap();
        for (i, c) in b.iter().enumerate() {
            r[shift + i] -= &k * c;
        }
        q[shift] = k;
        trim(&mut r);
    }
    trim(&mut q);
    Ok((q, r))
}

fn monic(mut p: Poly) -> Poly {
    if let Some(leading) = p.last().cloned() {
        for c in &mut p {
            *c /= &leading;
        }
    }
    p
}

fn gcd(mut a: Poly, mut b: Poly) -> Result<Poly, KalkError> {
    // Normalize remainders to control intermediate rational growth.
    while !b.is_empty() {
        let (_, r) = divrem(&a, &b)?;
        (a, b) = (b, monic(r));
    }
    Ok(monic(a))
}

fn derivative(p: &[Q]) -> Poly {
    p.iter()
        .enumerate()
        .skip(1)
        .map(|(i, c)| c * BigInt::from(i))
        .collect()
}

fn eval(p: &[Q], x: &Q) -> Q {
    p.iter().rev().fold(Q::zero(), |a, c| a * x + c)
}

fn squarefree(p: Poly) -> Result<Vec<(Poly, usize)>, KalkError> {
    let p = monic(p);
    let mut c = gcd(p.clone(), derivative(&p))?;
    let mut w = divrem(&p, &c)?.0;
    let mut factors = Vec::new();
    let mut multiplicity = 1;
    while w.len() > 1 {
        let y = gcd(w.clone(), c.clone())?;
        let z = divrem(&w, &y)?.0;
        if z.len() > 1 {
            factors.push((z, multiplicity));
        }
        c = divrem(&c, &y)?.0;
        w = y;
        multiplicity += 1;
    }
    Ok(factors)
}

pub fn polydiv(a: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    write(&divrem(&read(a)?, &read(b)?)?.0)
}

pub fn polyrem(a: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    write(&divrem(&read(a)?, &read(b)?)?.1)
}

pub fn polygcd(a: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    write(&gcd(read(a)?, read(b)?)?)
}

pub fn quadexact(a: KalkValue) -> Result<KalkValue, KalkError> {
    let p = read(a)?;
    if p.len() != 3 {
        return Err(error("quadexact requires a genuine quadratic"));
    }
    let denominator = &p[2] * BigInt::from(2);
    let center = -&p[1] / &denominator;
    let mut discriminant = &p[1] * &p[1] - &p[0] * &p[2] * BigInt::from(4);
    let mut scale = Q::one() / denominator.abs();
    if discriminant.is_zero() {
        scale = Q::zero();
    } else {
        // Simplify rational square factors if feasible without factoring huge integers.
        fn extract(x: &BigInt) -> (BigInt, BigInt) {
            let square_root = x.sqrt();
            if &square_root * &square_root == *x {
                return (square_root, BigInt::one());
            }
            if let Some(mut n) = x.to_u64().filter(|n| *n <= 1_000_000_000) {
                let mut outside = 1u64;
                let mut k = 2;
                while k * k <= n {
                    while n % (k * k) == 0 {
                        n /= k * k;
                        outside *= k;
                    }
                    k += 1;
                }
                (outside.into(), n.into())
            } else {
                (BigInt::one(), x.clone())
            }
        }
        let (outside_n, inside_n) = extract(&discriminant.numer().abs());
        let (outside_d, inside_d) = extract(discriminant.denom());
        scale *= Q::new(outside_n, outside_d * &inside_d);
        discriminant = Q::from_integer(if discriminant.is_negative() {
            -inside_n * inside_d
        } else {
            inside_n * inside_d
        });
    }
    Ok(v([
        out_fraction(&center)?,
        out_fraction(&scale)?,
        out_fraction(&discriminant)?,
    ]))
}

fn big_gcd(mut a: BigInt, mut b: BigInt) -> BigInt {
    while !b.is_zero() {
        let r = a % &b;
        (a, b) = (b, r);
    }
    a.abs()
}

fn primitive_integer(p: &[Q]) -> Vec<BigInt> {
    let multiple = p.iter().fold(BigInt::one(), |a, c| {
        let g = big_gcd(a.clone(), c.denom().clone());
        a / g * c.denom()
    });
    let mut coeffs: Vec<_> = p
        .iter()
        .map(|q| &multiple / q.denom() * q.numer())
        .collect();
    let content = coeffs
        .iter()
        .fold(BigInt::zero(), |a, c| big_gcd(a, c.clone()));
    for c in &mut coeffs {
        *c /= &content;
    }
    coeffs
}

fn positive_divisors(x: &BigInt) -> Result<Vec<u64>, KalkError> {
    let n = x
        .abs()
        .to_u64()
        .filter(|n| (1..=1_000_000_000).contains(n))
        .ok_or_else(|| {
            error("Polynomial factor search exceeds its integer divisor bound (10^9)")
        })?;
    let mut values = Vec::new();
    let mut d = 1;
    while d * d <= n {
        if n % d == 0 {
            values.push(d);
            if d != n / d {
                values.push(n / d);
            }
        }
        d += 1;
    }
    values.sort_unstable();
    Ok(values)
}

fn rational_root(p: &[Q]) -> Result<Option<Q>, KalkError> {
    if p[0].is_zero() {
        return Ok(Some(Q::zero()));
    }
    if p.len() == 2 {
        return Ok(Some(-&p[0] / &p[1]));
    }
    if p.len() == 3 {
        let d = &p[1] * &p[1] - &p[0] * &p[2] * BigInt::from(4);
        if d.is_negative() {
            return Ok(None);
        }
        let (num, den) = (d.numer().sqrt(), d.denom().sqrt());
        if &num * &num == *d.numer() && &den * &den == *d.denom() {
            return Ok(Some(
                (-&p[1] + Q::new(num, den)) / (&p[2] * BigInt::from(2)),
            ));
        }
        return Ok(None);
    }
    let coeffs = primitive_integer(p);
    let (a, b) = (
        positive_divisors(&coeffs[0])?,
        positive_divisors(coeffs.last().unwrap())?,
    );
    if a.len() * b.len() > 20_000 {
        return Err(error("Rational-root search exceeds 40,000 candidates"));
    }
    for n in a {
        for d in &b {
            let q = Q::new(n.into(), (*d).into());
            if eval(p, &q).is_zero() {
                return Ok(Some(q));
            }
            if eval(p, &-q.clone()).is_zero() {
                return Ok(Some(-q));
            }
        }
    }
    Ok(None)
}

/// Kronecker factor search: a nonconstant integer factor takes integer values
/// dividing p(x) at each selected integer point. Interpolation tests the
/// finite set of possibilities up to a shared work budget.
fn factor_kronecker(p: &[Q], degree: usize, fuel: &mut usize) -> Result<Option<Poly>, KalkError> {
    let integer = primitive_integer(p);
    let polynomial: Poly = integer.into_iter().map(Q::from_integer).collect();
    let mut points = Vec::new();
    for x in -12..=12 {
        let x = Q::from_integer(x.into());
        let y = eval(&polynomial, &x);
        if let Ok(divisors) = positive_divisors(y.numer()) {
            points.push((x, divisors));
        }
    }
    points.sort_by_key(|(_, divisors)| divisors.len());
    points.truncate(degree + 1);
    if points.len() != degree + 1 {
        return Err(error(
            "Polynomial factor search could not find enough bounded interpolation samples",
        ));
    }
    let mut basis = Vec::new();
    for (i, (xi, _)) in points.iter().enumerate() {
        let mut b = vec![Q::one()];
        for (j, (xj, _)) in points.iter().enumerate() {
            if i == j {
                continue;
            }
            let mut product = vec![Q::zero(); b.len() + 1];
            for (k, c) in b.iter().enumerate() {
                product[k] -= c * xj;
                product[k + 1] += c;
            }
            b = product;
        }
        let denom = eval(&b, xi);
        for c in &mut b {
            *c /= &denom;
        }
        basis.push(b);
    }

    fn search(
        p: &[Q],
        points: &[(Q, Vec<u64>)],
        basis: &[Poly],
        index: usize,
        candidate: &mut Poly,
        fuel: &mut usize,
    ) -> Result<Option<Poly>, KalkError> {
        if index == points.len() {
            *fuel = fuel.checked_sub(1).ok_or_else(|| {
                error("Polynomial factor search exhausted its interpolation budget")
            })?;
            if !candidate.last().unwrap().is_zero()
                && candidate.iter().all(Q::is_integer)
                && divrem(p, candidate)?.1.is_empty()
            {
                return Ok(Some(monic(candidate.clone())));
            }
            return Ok(None);
        }
        let (_, values) = &points[index];
        // An overall sign change yields the same monic factor.
        for magnitude in values {
            for sign in if index == 0 {
                &[1i8][..]
            } else {
                &[1i8, -1i8][..]
            } {
                let value = BigInt::from(*magnitude) * *sign;
                for (c, b) in candidate.iter_mut().zip(&basis[index]) {
                    *c += b * &value;
                }
                let found = search(p, points, basis, index + 1, candidate, fuel)?;
                if found.is_some() {
                    return Ok(found);
                }
                for (c, b) in candidate.iter_mut().zip(&basis[index]) {
                    *c -= b * &value;
                }
            }
        }
        Ok(None)
    }
    search(
        p,
        &points,
        &basis,
        0,
        &mut vec![Q::zero(); degree + 1],
        fuel,
    )
}

pub fn polyfactor(value: KalkValue) -> Result<KalkValue, KalkError> {
    fn factor(
        p: Poly,
        m: usize,
        factors: &mut Vec<(Poly, usize)>,
        fuel: &mut usize,
    ) -> Result<(), KalkError> {
        let degree = p.len() - 1;
        if degree <= 1 {
            if degree == 1 {
                factors.push((p, m));
            }
            return Ok(());
        }
        if let Some(root) = rational_root(&p)? {
            let linear = vec![-root, Q::one()];
            let quotient = divrem(&p, &linear)?.0;
            factors.push((linear, m));
            return factor(quotient, m, factors, fuel);
        }
        for d in 2..=degree / 2 {
            if let Some(f) = factor_kronecker(&p, d, fuel)? {
                let quotient = divrem(&p, &f)?.0;
                factor(f, m, factors, fuel)?;
                return factor(quotient, m, factors, fuel);
            }
        }
        factors.push((p, m));
        Ok(())
    }
    let p = read(value)?;
    let leading = out_fraction(
        p.last()
            .ok_or_else(|| error("The zero polynomial has no unique factorization"))?,
    )?;
    let mut factors = Vec::new();
    let mut fuel = 12_000;
    for (f, multiplicity) in squarefree(p)? {
        factor(f, multiplicity, &mut factors, &mut fuel)?;
    }
    let rows = factors
        .into_iter()
        .map(|(p, m)| Ok(v([write(&p)?, output(m as i128)?])))
        .collect::<Result<Vec<_>, KalkError>>()?;
    Ok(v([leading, v(rows)]))
}

fn sturm(p: Poly) -> Result<Vec<Poly>, KalkError> {
    let dp = derivative(&p);
    let mut sequence = vec![p];
    if !dp.is_empty() {
        sequence.push(dp);
    }
    while sequence.len() > 1 {
        let n = sequence.len();
        let (_, mut remainder) = divrem(&sequence[n - 2], &sequence[n - 1])?;
        if remainder.is_empty() {
            break;
        }
        let scale = remainder.last().unwrap().abs();
        for c in &mut remainder {
            *c = -&*c / &scale;
        }
        sequence.push(remainder);
    }
    Ok(sequence)
}

fn variations(chain: &[Poly], x: &Q) -> usize {
    let mut sign = 0;
    let mut transitions = 0;
    for p in chain {
        let y = eval(p, x);
        let s = if y.is_positive() {
            1
        } else if y.is_negative() {
            -1
        } else {
            continue;
        };
        if sign != 0 && s != sign {
            transitions += 1;
        }
        sign = s;
    }
    transitions
}

pub fn polyisolate(value: KalkValue) -> Result<KalkValue, KalkError> {
    let p = monic(read(value)?);
    if p.is_empty() {
        return Err(error("The zero polynomial does not have isolated roots"));
    }
    if p.len() == 1 {
        return Ok(v([]));
    }
    let factor_chains = squarefree(p.clone())?
        .into_iter()
        .map(|(f, m)| Ok((sturm(f)?, m)))
        .collect::<Result<Vec<_>, KalkError>>()?;
    let squarefree = divrem(&p, &gcd(p.clone(), derivative(&p))?)?.0;
    let radius = squarefree
        .iter()
        .take(squarefree.len() - 1)
        .map(Q::abs)
        .max()
        .unwrap_or_else(Q::zero)
        .ceil()
        + Q::one();
    let chain = sturm(squarefree)?;
    let left = -radius.clone();
    let right = radius;
    let lower = variations(&chain, &left);
    let upper = variations(&chain, &right);
    let mut stack = vec![(left, right, lower, upper)];
    let mut fuel = 1_500;
    let width = Q::new(1.into(), (1 << 20).into());
    let mut rows = Vec::new();
    while let Some((lo, hi, a, b)) = stack.pop() {
        if a == b {
            continue;
        }
        fuel -= 1;
        if fuel == 0 {
            return Err(error(
                "Real root isolation exhausted its certified interval budget",
            ));
        }
        if a - b == 1 && &hi - &lo <= width {
            let multiplicity = factor_chains
                .iter()
                .find(|(f, _)| variations(f, &lo) > variations(f, &hi))
                .map(|(_, m)| *m)
                .ok_or_else(|| error("Failed to determine the isolated root's multiplicity"))?;
            rows.push(v([
                out_fraction(&lo)?,
                out_fraction(&hi)?,
                output(multiplicity as i128)?,
            ]));
            continue;
        }
        // Split strictly away from all roots so endpoint sign counts certify
        // open, nonoverlapping intervals, including for simple rational roots.
        let mut mid = (&lo + &hi) / BigInt::from(2);
        while eval(&chain[0], &mid).is_zero() {
            mid = (&lo + mid) / BigInt::from(2);
        }
        let k = variations(&chain, &mid);
        stack.push((mid.clone(), hi, k, b));
        stack.push((lo, mid, a, k));
    }
    Ok(v(rows))
}

#[derive(Clone, Copy)]
struct C(f64, f64);

impl C {
    fn plus(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1)
    }
    fn minus(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1)
    }
    fn mul(self, b: Self) -> Self {
        Self(self.0 * b.0 - self.1 * b.1, self.0 * b.1 + self.1 * b.0)
    }
    fn div(self, b: Self) -> Self {
        if b.0.abs() >= b.1.abs() {
            let r = b.1 / b.0;
            let d = b.0 + b.1 * r;
            Self((self.0 + self.1 * r) / d, (self.1 - self.0 * r) / d)
        } else {
            let r = b.0 / b.1;
            let d = b.1 + b.0 * r;
            Self((self.0 * r + self.1) / d, (self.1 * r - self.0) / d)
        }
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
}

fn eval_complex(p: &[f64], x: C) -> C {
    p.iter()
        .rev()
        .fold(C(0.0, 0.0), |a, c| a.mul(x).plus(C(*c, 0.0)))
}

fn residual(p: &[f64], x: C) -> f64 {
    let scale = p.iter().rev().fold(0.0, |a, c| a * x.abs() + c.abs());
    if scale == 0.0 {
        0.0
    } else {
        eval_complex(p, x).abs() / scale
    }
}

fn numerical_roots(f: &[Q]) -> Result<Vec<(C, f64)>, KalkError> {
    let mut p: Vec<f64> = f
        .iter()
        .map(|q| {
            q.to_f64()
                .filter(|x| x.is_finite() && (*x != 0.0 || q.is_zero()))
                .ok_or_else(|| {
                    error("Polynomial coefficients exceed the numeric root solver's range")
                })
        })
        .collect::<Result<_, _>>()?;
    let n = p.len() - 1;
    if n == 1 {
        return Ok(vec![(C(-p[0], 0.0), 0.0)]);
    }
    let log_scale = (0..n)
        .filter(|&i| p[i] != 0.0)
        .map(|i| p[i].abs().ln() / (n - i) as f64)
        .fold(f64::NEG_INFINITY, f64::max);
    let log_scale = if log_scale.is_finite() {
        log_scale
    } else {
        0.0
    };
    let scale = log_scale.exp();
    if !scale.is_finite() || scale == 0.0 {
        return Err(error("Polynomial roots exceed the numeric solver's scale"));
    }
    for (i, coefficient) in p.iter_mut().enumerate().take(n) {
        if *coefficient != 0.0 {
            let scaled = (coefficient.abs().ln() - log_scale * (n - i) as f64).exp();
            if scaled == 0.0 {
                return Err(error(
                    "Polynomial root solver encountered excessive coefficient scaling",
                ));
            }
            *coefficient = scaled.copysign(*coefficient);
        }
    }
    let mut roots: Vec<C> = (0..n)
        .map(|i| {
            let angle = std::f64::consts::TAU * (i as f64 + 0.241) / n as f64;
            C(1.7 * angle.cos(), 1.7 * angle.sin())
        })
        .collect();
    for _ in 0..768 {
        let mut next = roots.clone();
        let mut largest_step = 0.0f64;
        for (i, value) in roots.iter().copied().enumerate() {
            let denominator = roots
                .iter()
                .enumerate()
                .filter(|(j, _)| i != *j)
                .fold(C(1.0, 0.0), |a, (_, root)| a.mul(value.minus(*root)));
            let step = eval_complex(&p, value).div(denominator);
            if !step.abs().is_finite() {
                return Err(error(
                    "Polynomial root iteration encountered indistinguishable roots",
                ));
            }
            largest_step = largest_step.max(step.abs());
            next[i] = value.minus(step);
        }
        roots = next;
        if largest_step <= 8e-13 && roots.iter().all(|r| residual(&p, *r) <= 1e-12) {
            return roots
                .into_iter()
                .map(|root| {
                    let physical = C(root.0 * scale, root.1 * scale);
                    if !physical.abs().is_finite() {
                        return Err(error("A polynomial root exceeds numeric output range"));
                    }
                    Ok((physical, residual(&p, root)))
                })
                .collect();
        }
    }
    Err(error(
        "Polynomial root iteration did not converge; try polyisolate for real roots",
    ))
}

fn original_residual(original: &[f64], root: C) -> Result<f64, KalkError> {
    let residual = if root.abs() <= 1.0 {
        residual(original, root)
    } else {
        // Evaluate z^-n*p(z) by using reciprocal roots and reversed
        // coefficients, avoiding overflow in |z|^n.
        let coefficients: Vec<_> = original.iter().rev().copied().collect();
        residual(&coefficients, C(1.0, 0.0).div(root))
    };
    if residual.is_finite() && residual <= 1e-10 {
        Ok(residual)
    } else {
        Err(error(
            "A root candidate did not meet the original polynomial residual threshold",
        ))
    }
}

pub fn polyroots(value: KalkValue) -> Result<KalkValue, KalkError> {
    let p = read(value)?;
    if p.is_empty() {
        return Err(error("The zero polynomial does not have isolated roots"));
    }
    let original = p.iter().map(|q| q.to_f64().unwrap()).collect::<Vec<_>>();
    let mut result = Vec::new();
    for (factor, multiplicity) in squarefree(p)? {
        let f = if factor[0].is_zero() {
            // A rounded residue at a true zero can have normalized residual
            // near one. Extract this exact root rather than iterating on it.
            result.push((C(0.0, 0.0), multiplicity, 0.0));
            &factor[1..]
        } else {
            &factor[..]
        };
        if f.len() > 1 {
            for (root, _) in numerical_roots(f)? {
                result.push((root, multiplicity, original_residual(&original, root)?));
            }
        }
    }
    result.sort_by(|(a, _, _), (b, _, _)| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    if result.windows(2).any(|pair| {
        let (a, b) = (pair[0].0, pair[1].0);
        a.0 == b.0 && a.1 == b.1
    }) {
        return Err(error(
            "Distinct roots exceed the numeric solver's resolving precision",
        ));
    }
    Ok(v(result.into_iter().map(|(r, m, err)| {
        v([
            KalkValue::Number(crate::float!(r.0), crate::float!(r.1), None),
            KalkValue::from(m as f64),
            KalkValue::from(err),
        ])
    })))
}
