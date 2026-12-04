//! Small bounded real nonsymmetric eigenproblem solved with complex shifted QR.
use super::{
    array, binary_scale, checked, failure, finite, magnitude, norm, norm_rows, scale, sw, v,
    values, KalkValue, Result, D,
};

#[derive(Clone, Copy, Default, Debug)]
struct Z(f64, f64);

impl Z {
    const ONE: Self = Self(1., 0.);
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn conj(self) -> Self {
        Self(self.0, -self.1)
    }
    fn scaled(self, a: f64) -> Self {
        Self(self.0 * a, self.1 * a)
    }
    fn unscale(self, a: f64) -> Self {
        Self(self.0 / a, self.1 / a)
    }
    fn sqrt(self) -> Self {
        if self.1 == 0. {
            return if self.0 < 0. {
                Self(0., (-self.0).sqrt())
            } else {
                Self(self.0.sqrt(), 0.)
            };
        }
        let a = (0.5 * (self.abs() + self.0.abs())).sqrt();
        if self.0 < 0. {
            Self(self.1.abs() / (2. * a), a.copysign(self.1))
        } else {
            Self(a, self.1 / (2. * a))
        }
    }
    fn value(self) -> KalkValue {
        KalkValue::Number(crate::float!(self.0), crate::float!(self.1), None)
    }
}
impl std::ops::Add for Z {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self(self.0 + r.0, self.1 + r.1)
    }
}
impl std::ops::Sub for Z {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self(self.0 - r.0, self.1 - r.1)
    }
}
impl std::ops::Neg for Z {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0, -self.1)
    }
}
impl std::ops::Mul for Z {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        Self(
            self.0.mul_add(r.0, -self.1 * r.1),
            self.0.mul_add(r.1, self.1 * r.0),
        )
    }
}
impl std::ops::Div for Z {
    type Output = Self;
    fn div(self, r: Self) -> Self {
        let scale = r.0.abs().max(r.1.abs());
        let r = r.unscale(scale);
        let s = self.unscale(scale) * r.conj();
        s.unscale(r.0 * r.0 + r.1 * r.1)
    }
}
type Cmat = Vec<Vec<Z>>;

fn hessenberg(mut h: D) -> (Cmat, Cmat) {
    let n = h.len();
    let mut q = super::eye(n);
    for j in 0..n.saturating_sub(2) {
        let mut u: Vec<_> = h[j + 1..].iter().map(|r| r[j]).collect();
        if u[1..].iter().all(|&x| x == 0.) {
            continue;
        }
        let length = norm(u.iter().copied());
        u[0] += length.copysign(u[0]);
        let length = norm(u.iter().copied());
        for x in &mut u {
            *x /= length;
        }
        for col in j..n {
            let d = 2.
                * u.iter()
                    .zip(&h[j + 1..])
                    .map(|(&x, row)| x * row[col])
                    .sum::<f64>();
            for (&x, row) in u.iter().zip(&mut h[j + 1..]) {
                row[col] = (-d).mul_add(x, row[col]);
            }
        }
        for row in h.iter_mut().chain(&mut q) {
            let d = 2. * super::dot(&u, &row[j + 1..]);
            for (&x, y) in u.iter().zip(&mut row[j + 1..]) {
                *y = (-d).mul_add(x, *y);
            }
        }
        for row in &mut h[j + 2..] {
            row[j] = 0.;
        }
    }
    let complex = |x: D| {
        x.into_iter()
            .map(|r| r.into_iter().map(|x| Z(x, 0.)).collect())
            .collect()
    };
    (complex(h), complex(q))
}
fn givens(a: Z, b: Z) -> (f64, Z) {
    let factor = a.0.abs().max(a.1.abs()).max(b.0.abs()).max(b.1.abs());
    if factor == 0. {
        return (1., Z::default());
    }
    let (a, b) = (a.unscale(factor), b.unscale(factor));
    let (a_abs, b_abs) = (a.abs(), b.abs());
    if b_abs == 0. {
        return (1., Z::default());
    }
    let r = a_abs.hypot(b_abs);
    let phase = if a_abs == 0. {
        Z::ONE
    } else {
        a.unscale(a_abs)
    };
    (a_abs / r, phase * b.conj().unscale(r))
}
fn wilkinson(a: Z, b: Z, c: Z, d: Z) -> Z {
    let magnitude = a.abs().max(b.abs()).max(c.abs()).max(d.abs());
    if magnitude == 0. {
        return d;
    }
    let factor = binary_scale(magnitude);
    let (a, b, c, ds) = (
        a.unscale(factor),
        b.unscale(factor),
        c.unscale(factor),
        d.unscale(factor),
    );
    let half = (a - ds).scaled(0.5);
    let product = b * c;
    let root = (half * half + product).sqrt();
    // Select the shift closest to d without a cancellation-prone root.
    let p = half + root;
    let q = half - root;
    let larger = if p.abs() >= q.abs() { p } else { q };
    if larger.abs() == 0. {
        d
    } else {
        d - (product / larger).scaled(factor)
    }
}

// Power-of-two diagonal balancing, B=D^-1 A D. Never lose a nonzero
// coefficient by balancing, and retain D so vectors can be checked in A.
fn balance(mut b: D) -> (D, Vec<i32>) {
    let n = b.len();
    let mut powers = vec![0_i32; n];
    for _ in 0..32 {
        let mut changed = false;
        for i in 0..n {
            let r = norm(
                b[i].iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, x)| *x),
            );
            let c = norm(
                b.iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, row)| row[i]),
            );
            if r == 0. || c == 0. || !r.is_finite() || !c.is_finite() {
                continue;
            }
            let exp = (((r.log2() - c.log2()) * 0.5).round() as i32)
                .clamp((-1000 - powers[i]).max(-256), (1000 - powers[i]).min(256));
            if exp == 0 {
                continue;
            }
            let factor = 2.0_f64.powi(exp);
            if r / factor + c * factor >= 0.95 * (r + c) {
                continue;
            }
            let can_scale =
                |before: f64, after: f64| after.is_finite() && (before == 0. || after != 0.);
            if (0..n).any(|j| {
                j != i
                    && (!can_scale(b[i][j], b[i][j] / factor)
                        || !can_scale(b[j][i], b[j][i] * factor))
            }) {
                continue;
            }
            for j in 0..n {
                if j != i {
                    b[i][j] /= factor;
                    b[j][i] *= factor;
                }
            }
            powers[i] += exp;
            changed = true;
        }
        if !changed {
            break;
        }
    }
    (b, powers)
}
fn qr_step(h: &mut Cmat, q: &mut Cmat, lo: usize, hi: usize, shift: Z) {
    let mut rotations = Vec::with_capacity(hi - lo - 1);
    // The shift only enters the diagonal in the active block. Building
    // rotations from H-shift*I and applying them by similarity to H avoids
    // dangerous cancellation when adding the shift back to H.
    let mut shifted: Cmat = (lo..hi)
        .map(|i| {
            (lo..hi)
                .map(|j| if i == j { h[i][j] - shift } else { h[i][j] })
                .collect()
        })
        .collect();
    for j in 0..hi - lo - 1 {
        let (c, s) = givens(shifted[j][j], shifted[j + 1][j]);
        for col in j..hi - lo {
            let (x, y) = (shifted[j][col], shifted[j + 1][col]);
            shifted[j][col] = x.scaled(c) + s * y;
            shifted[j + 1][col] = y.scaled(c) - s.conj() * x;
        }
        rotations.push((c, s));
    }
    for (j, &(c, s)) in (lo..).zip(&rotations) {
        // Unlike the shifted work matrix, physical H can have fill in
        // earlier columns here. The matching right rotations cancel it.
        for col in 0..h.len() {
            let (x, y) = (h[j][col], h[j + 1][col]);
            h[j][col] = x.scaled(c) + s * y;
            h[j + 1][col] = y.scaled(c) - s.conj() * x;
        }
    }
    for (j, &(c, s)) in (lo..).zip(&rotations) {
        for row in h.iter_mut().chain(q.iter_mut()) {
            let (x, y) = (row[j], row[j + 1]);
            row[j] = x.scaled(c) + s.conj() * y;
            row[j + 1] = y.scaled(c) - s * x;
        }
    }
    for (i, row) in h.iter_mut().enumerate().skip(lo + 2).take(hi - lo - 2) {
        for x in &mut row[lo..i - 1] {
            *x = Z::default();
        }
    }
}

fn deflatable(h: &Cmat, i: usize) -> bool {
    let sub = h[i][i - 1].abs();
    if sub == 0. {
        return true;
    }
    let (a, d) = (h[i - 1][i - 1], h[i][i]);
    let eps = 8. * f64::EPSILON;
    if sub > eps * (a.abs() + d.abs()) {
        return false;
    }
    // A small subdiagonal multiplied by a large superdiagonal may still
    // govern the eigenvalues (notably for highly nonnormal 2×2 blocks).
    let superdiag = h[i - 1][i].abs();
    let ab = sub.max(superdiag);
    let ba = sub.min(superdiag);
    let aa = d.abs().max((a - d).abs());
    let bb = d.abs().min((a - d).abs());
    let scale = aa + ab;
    if scale == 0. {
        return true;
    }
    ba * (ab / scale) <= eps * (bb * (aa / scale))
}

fn schur(a: D) -> Result<(Cmat, Cmat)> {
    let (mut h, mut q) = hessenberg(a);
    let mut hi = h.len();
    let mut iterations = 0;
    while hi > 1 {
        let mut lo = 0;
        for i in (1..hi).rev() {
            if deflatable(&h, i) {
                h[i][i - 1] = Z::default();
                lo = i;
                break;
            }
        }
        if lo + 1 == hi {
            hi -= 1;
            iterations = 0;
            continue;
        }
        if iterations >= 2000 {
            return Err(failure("complex shifted QR did not converge"));
        }
        let j = hi - 1;
        let shift = if iterations % 32 == 31 {
            let delta = h[j][j - 1].abs();
            h[j][j] + Z(0.75 * delta, 0.25 * delta)
        } else {
            wilkinson(h[j - 1][j - 1], h[j - 1][j], h[j][j - 1], h[j][j])
        };
        qr_step(&mut h, &mut q, lo, hi, shift);
        iterations += 1;
    }
    Ok((h, q))
}

fn scale_matrix(a: &D, divisor: f64) -> Result<D> {
    let scaled = scale(a, divisor);
    if a.iter()
        .flatten()
        .zip(scaled.iter().flatten())
        .any(|(&a, &b)| a != 0. && b == 0.)
    {
        return Err(failure(
            "matrix dynamic range exceeds the f64 scaling range",
        ));
    }
    Ok(scaled)
}
fn z_norm(x: &[Z]) -> f64 {
    norm(x.iter().map(|x| x.abs()))
}
fn residual(a: &D, lambda: Z, x: &[Z]) -> f64 {
    norm(a.iter().zip(x).map(|(row, &xi)| {
        row.iter()
            .zip(x)
            .fold(-(lambda * xi), |sum, (&a, &x)| sum + x.scaled(a))
            .abs()
    }))
}
fn eigenvector(schur: &Cmat, q: &Cmat, j: usize) -> Vec<Z> {
    let lambda = schur[j][j];
    let mut z = vec![Z::default(); q.len()];
    z[j] = Z::ONE;
    let pivot_floor = 8. * f64::EPSILON;
    for i in (0..j).rev() {
        let rhs = (i + 1..=j).fold(Z::default(), |r, k| r - schur[i][k] * z[k]);
        if rhs.abs() != 0. {
            let d = schur[i][i] - lambda;
            z[i] = rhs
                / if d.abs() < pivot_floor {
                    Z(pivot_floor, 0.)
                } else {
                    d
                };
        }
        let large = z[i].abs();
        if large > 1e90 {
            for value in &mut z[i..=j] {
                *value = value.unscale(large);
            }
        }
    }
    let length = z_norm(&z);
    let mut x: Vec<_> = q
        .iter()
        .map(|r| {
            r[..=j]
                .iter()
                .zip(&z)
                .fold(Z::default(), |p, (&a, &b)| p + a * b.unscale(length))
        })
        .collect();
    let pivot = *x.iter().max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
    let sign = pivot.conj().unscale(pivot.abs());
    let length = z_norm(&x);
    for x in &mut x {
        *x = (*x * sign).unscale(length);
    }
    x
}

/// Eigenvalues, corresponding eigenvector columns, and absolute residuals.
/// Vectors can be dependent for defective matrices.
pub fn eig(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let n = sw(&a)?;
    if n > 24 {
        return Err(failure("general eigendecomposition is limited to order 24"));
    }
    let divisor = binary_scale(magnitude(&a));
    let divisor = if divisor == 0. { 1. } else { divisor };
    let a = scale_matrix(&a, divisor)?;
    let (balanced, powers) = balance(a.clone());
    let (h, q) = schur(balanced)?;
    let mut ordering: Vec<_> = (0..n).collect();
    ordering.sort_by(|&i, &j| {
        h[i][i]
            .0
            .total_cmp(&h[j][j].0)
            .then(h[i][i].1.total_cmp(&h[j][j].1))
    });
    let (mut eigenvalues, mut columns, mut errors) = (Vec::new(), Vec::new(), Vec::new());
    for j in ordering {
        let lambda = h[j][j].scaled(divisor);
        finite([lambda.0, lambda.1])?;
        if lost_component(h[j][j], lambda) {
            return Err(failure("an eigenvalue component underflows f64"));
        }
        let mut x = eigenvector(&h, &q, j);
        for (x, e) in x.iter_mut().zip(&powers) {
            *x = x.scaled(2.0_f64.powi(*e));
        }
        let length = z_norm(&x);
        for x in &mut x {
            *x = x.unscale(length);
        }
        let r = residual(&a, lambda.unscale(divisor), &x);
        let bound = 128. * (n as f64) * f64::EPSILON * (norm_rows(&a) + h[j][j].abs());
        if !r.is_finite() || r > bound || (z_norm(&x) - 1.).abs() > 1e-12 {
            return Err(failure(
                "general eigendecomposition failed the eigenpair residual check",
            ));
        }
        eigenvalues.push(lambda.value());
        errors.push(r * divisor);
        columns.push(x);
    }
    finite(errors.iter().copied())?;
    let vectors = KalkValue::Matrix(
        (0..n)
            .map(|i| columns.iter().map(|x| x[i].value()).collect())
            .collect(),
    );
    Ok(values(vec![values(eigenvalues), vectors, v(&errors)]))
}

fn lost_component(before: Z, after: Z) -> bool {
    (before.0 != 0. && after.0 == 0.) || (before.1 != 0. && after.1 == 0.)
}

fn to_z(x: KalkValue) -> Result<Z> {
    match x {
        KalkValue::Number(r, i, None) => Ok(Z(checked(&r)?, checked(&i)?)),
        KalkValue::Number(_, _, Some(_)) => Err(crate::errors::KalkError::InvalidUnit),
        _ => Err(failure("expected a finite complex scalar")),
    }
}

/// Return (absolute residual, relative backward residual) for an eigenpair
/// of a real matrix. Both the candidate eigenvalue and vector may be complex.
pub fn eigencheck(a: KalkValue, lambda: KalkValue, x: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let n = sw(&a)?;
    let lambda = to_z(lambda)?;
    let x = match x {
        KalkValue::Vector(x) => x,
        KalkValue::Matrix(rows) if rows.iter().all(|r| r.len() == 1) => {
            rows.into_iter().flatten().collect()
        }
        _ => return Err(failure("expected a complex vector or one-column matrix")),
    };
    if x.len() != n {
        return Err(failure("eigenvector length must match matrix order"));
    }
    let mut x = x.into_iter().map(to_z).collect::<Result<Vec<_>>>()?;
    let xs = x
        .iter()
        .fold(0.0_f64, |m, x| m.max(x.0.abs()).max(x.1.abs()));
    if xs == 0. {
        return Err(failure("eigenvector must be nonzero"));
    }
    let d = binary_scale(magnitude(&a).max(lambda.0.abs()).max(lambda.1.abs()));
    if d == 0. {
        return Ok(v(&[0., 0.]));
    }
    for x in &mut x {
        let scaled = x.unscale(xs);
        if lost_component(*x, scaled) {
            return Err(failure(
                "eigenvector dynamic range exceeds the f64 scaling range",
            ));
        }
        *x = scaled;
    }
    let a = scale_matrix(&a, d)?;
    let scaled_lambda = lambda.unscale(d);
    if lost_component(lambda, scaled_lambda) {
        return Err(failure(
            "eigenvalue dynamic range exceeds the f64 scaling range",
        ));
    }
    let lambda = scaled_lambda;
    let r = residual(&a, lambda, &x);
    let mut scales = [r, d, xs];
    scales.sort_by(f64::total_cmp);
    let absolute = (scales[0] * scales[2]) * scales[1];
    finite([absolute])?;
    Ok(v(&[
        absolute,
        r / ((norm_rows(&a) + lambda.abs()) * z_norm(&x)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn matrix(r: &[&[f64]]) -> KalkValue {
        KalkValue::Matrix(
            r.iter()
                .map(|r| r.iter().map(|x| KalkValue::from(*x)).collect())
                .collect(),
        )
    }
    fn check(a: D) -> Vec<Z> {
        let av = super::super::m(&a);
        let KalkValue::Vector(result) =
            eig(av.clone()).unwrap_or_else(|e| panic!("{:?}: {}", a, e))
        else {
            panic!()
        };
        let KalkValue::Vector(values) = result[0].clone() else {
            panic!()
        };
        let KalkValue::Matrix(vectors) = result[1].clone() else {
            panic!()
        };
        let n = a.len();
        let lambda: Vec<Z> = values
            .into_iter()
            .enumerate()
            .map(|(j, eigenvalue)| {
                let x = KalkValue::Vector(vectors.iter().map(|row| row[j].clone()).collect());
                let KalkValue::Vector(errors) =
                    eigencheck(av.clone(), eigenvalue.clone(), x).unwrap()
                else {
                    panic!()
                };
                assert!(errors[1].to_f64() < 1e-11, "{:?}", errors);
                to_z(eigenvalue).unwrap()
            })
            .take(n)
            .collect();
        let factor = binary_scale(magnitude(&a));
        if factor > 0. {
            let a = scale(&a, factor);
            let scaled: Vec<_> = lambda.iter().map(|x| x.unscale(factor)).collect();
            let trace = (0..n).map(|i| a[i][i]).sum::<f64>();
            let trace2 = (0..n)
                .flat_map(|i| (0..n).map(move |j| (i, j)))
                .map(|(i, j)| a[i][j] * a[j][i])
                .sum::<f64>();
            let sum = scaled.iter().fold(Z::default(), |r, &x| r + x);
            let squares = scaled.iter().fold(Z::default(), |r, &x| r + x * x);
            assert!(
                (sum - Z(trace, 0.)).abs() < 2e-10,
                "trace mismatch: {:?}",
                lambda
            );
            assert!(
                (squares - Z(trace2, 0.)).abs() < 2e-10,
                "square trace mismatch: {:?}",
                lambda
            );
        }
        lambda
    }
    #[test]
    fn known_real_and_conjugate_pairs() {
        let l = check(vec![vec![0., -1.], vec![1., 0.]]);
        assert!(
            (l[0].1 + 1.).abs() < 1e-14 && (l[1].1 - 1.).abs() < 1e-14,
            "{:?}",
            l
        );
        let l = check(vec![vec![1., 4., 1.], vec![0., 2., 2.], vec![0., 0., 3.]]);
        assert_eq!(l.iter().map(|x| x.0).collect::<Vec<_>>(), vec![1., 2., 3.]);
        let l = check(vec![vec![2., 1., 0.], vec![0., 2., 1.], vec![0., 0., 2.]]);
        assert!(l.iter().all(|l| l.0 == 2. && l.1 == 0.));
        check(vec![vec![0., 0.], vec![0., 0.]]);
        assert!(eig(matrix(&[&[1., 2.]])).is_err());
        assert!(eig(matrix(&[&[1e308, 0.], &[0., 1e-300]])).is_err());
    }
    #[test]
    fn handles_dense_randomized_real_matrices_and_scale() {
        let mut state = 12345678_u32;
        for n in 2..12 {
            for _ in 0..8 {
                let a = (0..n)
                    .map(|_| {
                        (0..n)
                            .map(|_| {
                                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                                ((state % 899) as f64 - 445.) / 43.
                            })
                            .collect()
                    })
                    .collect();
                check(a);
            }
        }
        let l = check(vec![vec![0., -1e-260], vec![1., 0.]]);
        assert!(
            (l[0].1 / 1e-130 + 1.).abs() < 1e-13 && (l[1].1 / 1e-130 - 1.).abs() < 1e-13,
            "{:?}",
            l
        );
        let l = check(vec![vec![0., -1e200], vec![1e200, 0.]]);
        assert!((l[0].1 / 1e200 + 1.).abs() < 1e-13 && (l[1].1 / 1e200 - 1.).abs() < 1e-13);
    }
}
