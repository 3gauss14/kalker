//! Decompositions use f64 even with the MPFR feature. Exact rational
//! elimination uses independent numerator/denominator integer input arrays.
use super::{failure, real_entry, real_matrix_or_row, system_vector, KalkError, KalkValue};
use num_bigint::BigInt;
use num_rational::BigRational;
#[cfg(not(feature = "rug"))]
use num_traits::ToPrimitive;
use num_traits::{One, Zero};

type D = Vec<Vec<f64>>;
type Q = Vec<Vec<BigRational>>;
type Result<T> = std::result::Result<T, KalkError>;
const MAX_SIDE: usize = 96;

fn checked(v: &super::KalkFloat) -> Result<f64> {
    let n = crate::primitive!(v);
    if !n.is_finite() || (n == 0. && v != &0.) {
        Err(failure("input lies outside f64 range"))
    } else {
        Ok(n)
    }
}
fn array(v: KalkValue) -> Result<D> {
    let a = real_matrix_or_row(v)?;
    if a.len().max(a[0].len()) > MAX_SIDE {
        return Err(failure(
            "advanced decompositions are limited to 96 rows and columns",
        ));
    }
    a.iter()
        .map(|row| row.iter().map(checked).collect())
        .collect()
}
fn vector(v: KalkValue, size: usize, label: &str) -> Result<Vec<f64>> {
    system_vector(v, size, label)?.iter().map(checked).collect()
}
fn values(v: Vec<KalkValue>) -> KalkValue {
    KalkValue::Vector(v)
}
fn n(v: f64) -> KalkValue {
    KalkValue::from(v)
}
fn v(x: &[f64]) -> KalkValue {
    values(x.iter().copied().map(n).collect())
}
fn m(a: &D) -> KalkValue {
    KalkValue::Matrix(
        a.iter()
            .map(|row| row.iter().copied().map(n).collect())
            .collect(),
    )
}
fn norm(x: impl IntoIterator<Item = f64>) -> f64 {
    x.into_iter().fold(0., f64::hypot)
}
fn norm_rows(a: &D) -> f64 {
    norm(a.iter().flatten().copied())
}
fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).fold(0., |p, (&a, &b)| a.mul_add(b, p))
}
fn magnitude(a: &D) -> f64 {
    a.iter().flatten().fold(0.0_f64, |x, y| x.max(y.abs()))
}
fn scale(a: &D, divisor: f64) -> D {
    a.iter()
        .map(|r| r.iter().map(|x| x / divisor).collect())
        .collect()
}
fn sw(a: &D) -> Result<usize> {
    (a.len() == a[0].len())
        .then_some(a.len())
        .ok_or_else(|| failure("expected a square matrix"))
}
fn eye(k: usize) -> D {
    (0..k)
        .map(|i| (0..k).map(|j| if i == j { 1. } else { 0. }).collect())
        .collect()
}
fn t(a: &D) -> D {
    (0..a[0].len())
        .map(|j| a.iter().map(|row| row[j]).collect())
        .collect()
}
fn finite(iter: impl IntoIterator<Item = f64>) -> Result<()> {
    if iter.into_iter().all(f64::is_finite) {
        Ok(())
    } else {
        Err(failure("non-finite numerical result"))
    }
}
fn tol(rows: usize, cols: usize) -> f64 {
    8. * (rows.max(cols) as f64) * f64::EPSILON
}

struct Lu {
    packed: D,
    perm: Vec<usize>,
    scale: f64,
}
fn factor_lu(a: D) -> Result<Lu> {
    let k = sw(&a)?;
    let divisor = magnitude(&a);
    if divisor == 0. {
        return Err(failure("matrix is numerically singular"));
    }
    let mut packed = scale(&a, divisor);
    let mut perm: Vec<_> = (0..k).collect();
    for col in 0..k {
        let p = (col..k)
            .max_by(|&a, &b| packed[a][col].abs().total_cmp(&packed[b][col].abs()))
            .unwrap();
        if packed[p][col].abs() <= tol(k, k) {
            return Err(failure("matrix is numerically singular"));
        }
        packed.swap(p, col);
        perm.swap(p, col);
        for i in col + 1..k {
            let f = packed[i][col] / packed[col][col];
            packed[i][col] = f;
            for j in col + 1..k {
                packed[i][j] = (-f).mul_add(packed[col][j], packed[i][j]);
            }
        }
    }
    Ok(Lu {
        packed,
        perm,
        scale: divisor,
    })
}
fn substitute(packed: &D, mut x: Vec<f64>) -> Result<Vec<f64>> {
    for i in (0..x.len()).rev() {
        for j in i + 1..x.len() {
            x[i] = (-packed[i][j]).mul_add(x[j], x[i]);
        }
        x[i] /= packed[i][i];
    }
    finite(x.iter().copied())?;
    Ok(x)
}
fn lu_solve(l: Lu, b: Vec<f64>) -> Result<Vec<f64>> {
    let mut x: Vec<_> = l.perm.iter().map(|&i| b[i] / l.scale).collect();
    for i in 0..x.len() {
        for j in 0..i {
            x[i] = (-l.packed[i][j]).mul_add(x[j], x[i]);
        }
    }
    substitute(&l.packed, x)
}
/// Partial pivoting; returns (P,L,U) with P A = L U.
pub fn lu(a: KalkValue) -> Result<KalkValue> {
    let Lu {
        packed,
        perm,
        scale,
    } = factor_lu(array(a)?)?;
    let k = packed.len();
    let mut l = eye(k);
    let mut u = vec![vec![0.; k]; k];
    let mut p = u.clone();
    for i in 0..k {
        p[i][perm[i]] = 1.;
        for j in 0..k {
            if i > j {
                l[i][j] = packed[i][j];
            } else {
                u[i][j] = packed[i][j] * scale;
            }
        }
    }
    finite(u.iter().flatten().copied())?;
    Ok(values(vec![m(&p), m(&l), m(&u)]))
}
/// Householder QR, economy shapes m×min(m,n) and min(m,n)×n.
fn householder(a: D) -> (D, D, f64) {
    let (rows, cols) = (a.len(), a[0].len());
    let k = rows.min(cols);
    let divisor = magnitude(&a);
    let mut r = if divisor == 0. { a } else { scale(&a, divisor) };
    let mut q = eye(rows);
    for j in 0..k {
        let mut u: Vec<_> = (j..rows).map(|i| r[i][j]).collect();
        let length = norm(u.iter().copied());
        if length == 0. {
            continue;
        }
        u[0] += length.copysign(u[0]);
        let length = norm(u.iter().copied());
        for x in &mut u {
            *x /= length;
        }
        for col in j..cols {
            let d = 2.
                * u.iter()
                    .zip(&r[j..])
                    .map(|(&x, row)| x * row[col])
                    .sum::<f64>();
            for (&x, row) in u.iter().zip(&mut r[j..]) {
                row[col] = (-d).mul_add(x, row[col]);
            }
        }
        for row in &mut r[j + 1..] {
            row[j] = 0.;
        }
        for row in &mut q {
            let d = 2. * dot(&u, &row[j..]);
            for (&x, y) in u.iter().zip(&mut row[j..]) {
                *y = (-d).mul_add(x, *y);
            }
        }
    }
    q.iter_mut().for_each(|row| row.truncate(k));
    r.truncate(k);
    (q, r, divisor)
}
pub fn qr(a: KalkValue) -> Result<KalkValue> {
    let (q, mut r, d) = householder(array(a)?);
    for x in r.iter_mut().flatten() {
        *x *= d;
    }
    finite(r.iter().flatten().copied())?;
    Ok(values(vec![m(&q), m(&r)]))
}
/// Lower factor L with A = L Lᵀ, requiring symmetric positive definite A.
pub fn cholesky(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let k = sw(&a)?;
    let d = magnitude(&a);
    if d == 0. {
        return Err(failure("matrix is not positive definite"));
    }
    let a = scale(&a, d);
    let mut l = vec![vec![0.; k]; k];
    for i in 0..k {
        for j in 0..=i {
            if (a[i][j] - a[j][i]).abs() > tol(k, k) {
                return Err(failure("matrix is not symmetric"));
            }
            let term = a[i][j] - dot(&l[i][..j], &l[j][..j]);
            l[i][j] = if i == j {
                if term <= tol(k, k) {
                    return Err(failure("matrix is not numerically positive definite"));
                }
                term.sqrt()
            } else {
                term / l[j][j]
            };
        }
    }
    for x in l.iter_mut().flatten() {
        *x *= d.sqrt();
    }
    finite(l.iter().flatten().copied())?;
    Ok(m(&l))
}

struct Svd {
    u: D,
    s: Vec<f64>,
    vt: D,
    scale: f64,
    cutoff: f64,
}
fn jacobi_rotation(delta: f64, ab: f64) -> (f64, f64, f64) {
    let h = 2. * ab;
    let tangent = if delta == 0. {
        1.
    } else {
        h / (delta + delta.hypot(h).copysign(delta))
    };
    let c = 1. / tangent.hypot(1.);
    (tangent, c, tangent * c)
}
fn svd_tall(a: D) -> Result<Svd> {
    let (rows, cols) = (a.len(), a[0].len());
    let divisor = magnitude(&a);
    let mut b = t(&if divisor == 0. { a } else { scale(&a, divisor) });
    let mut right = eye(cols);
    let threshold = tol(rows, cols);
    let mut converged = false;
    for _ in 0..100 {
        let mut rotated = false;
        for j in 0..cols {
            let (left_b, right_b) = b.split_at_mut(j + 1);
            let bj = &mut left_b[j];
            for (offset, bl) in right_b.iter_mut().enumerate() {
                let l = j + offset + 1;
                let aa = dot(bj, bj);
                let bb = dot(bl, bl);
                let ab = dot(bj, bl);
                if ab.abs() <= threshold * aa.sqrt() * bb.sqrt() || aa == 0. || bb == 0. {
                    continue;
                }
                let (_, c, s) = jacobi_rotation(bb - aa, ab);
                for (p, q) in bj.iter_mut().zip(bl) {
                    let old = *p;
                    *p = c * old - s * *q;
                    *q = s * old + c * *q;
                }
                for row in &mut right {
                    let (p, q) = (row[j], row[l]);
                    row[j] = c * p - s * q;
                    row[l] = s * p + c * q;
                }
                rotated = true;
            }
        }
        if !rotated {
            converged = true;
            break;
        }
    }
    if !converged {
        return Err(failure("Jacobi SVD did not converge"));
    }
    let magnitudes: Vec<_> = b.iter().map(|col| norm(col.iter().copied())).collect();
    let mut order: Vec<_> = (0..cols).collect();
    order.sort_by(|&j, &l| magnitudes[l].total_cmp(&magnitudes[j]));
    let cutoff = magnitudes[order[0]] * threshold;
    let mut left: D = Vec::new();
    let mut vt = Vec::new();
    let mut singular = Vec::new();
    for &j in &order {
        let sigma = magnitudes[j];
        vt.push(right.iter().map(|row| row[j]).collect());
        if sigma > cutoff {
            left.push(b[j].iter().map(|x| x / sigma).collect());
            singular.push(sigma);
        } else {
            // Complete the orthonormal basis for a numerically zero column.
            let mut found = None;
            for k in 0..rows {
                let mut candidate = vec![0.; rows];
                candidate[k] = 1.;
                for _ in 0..2 {
                    for q in &left {
                        let p = dot(&candidate, q);
                        for (x, y) in candidate.iter_mut().zip(q) {
                            *x = (-p).mul_add(*y, *x);
                        }
                    }
                }
                let length = norm(candidate.iter().copied());
                if length > 0.1 {
                    candidate.iter_mut().for_each(|x| *x /= length);
                    found = Some(candidate);
                    break;
                }
            }
            left.push(found.ok_or_else(|| failure("could not complete the SVD basis"))?);
            singular.push(0.);
        }
    }
    Ok(Svd {
        u: t(&left),
        s: singular,
        vt,
        scale: divisor,
        cutoff,
    })
}
fn factor_svd(a: D) -> Result<Svd> {
    if a.len() >= a[0].len() {
        return svd_tall(a);
    }
    let Svd {
        u,
        s,
        vt,
        scale,
        cutoff,
    } = svd_tall(t(&a))?;
    Ok(Svd {
        u: t(&vt),
        s,
        vt: t(&u),
        scale,
        cutoff,
    })
}
/// Thin one-sided Jacobi SVD returns (U,s,Vᵀ), with descending s.
pub fn svd(a: KalkValue) -> Result<KalkValue> {
    let Svd {
        u, s, vt, scale, ..
    } = factor_svd(array(a)?)?;
    let s: Vec<_> = s.into_iter().map(|x| x * scale).collect();
    finite(s.iter().copied())?;
    Ok(values(vec![m(&u), v(&s), m(&vt)]))
}
fn apply_pinv(s: &Svd, b: &[f64]) -> Result<Vec<f64>> {
    let mut x = vec![0.; s.vt[0].len()];
    let bt = b.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
    if bt == 0. || s.scale == 0. {
        return Ok(x);
    }
    let b: Vec<_> = b.iter().map(|b| b / bt).collect();
    for (j, &singular) in s.s.iter().enumerate() {
        if singular <= s.cutoff {
            continue;
        }
        let projection = s.u.iter().zip(&b).map(|(row, b)| row[j] * b).sum::<f64>() / singular;
        for (x, p) in x.iter_mut().zip(&s.vt[j]) {
            *x = projection.mul_add(*p, *x);
        }
    }
    let ratio = bt / s.scale;
    for x in &mut x {
        *x = if ratio.is_finite() && ratio != 0. {
            *x * ratio
        } else if bt > 1. {
            (*x / s.scale) * bt
        } else {
            (*x * bt) / s.scale
        };
    }
    finite(x.iter().copied())?;
    Ok(x)
}
pub fn pinv(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let Svd {
        u,
        s,
        vt,
        scale,
        cutoff,
    } = factor_svd(a)?;
    let mut out = vec![vec![0.; u.len()]; vt[0].len()];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = (0..s.len())
                .filter(|&k| s[k] > cutoff)
                .map(|k| (vt[k][i] * u[j][k]) / s[k])
                .sum::<f64>();
            if scale > 0. {
                *x /= scale;
            }
        }
    }
    finite(out.iter().flatten().copied())?;
    Ok(m(&out))
}
/// Least squares / minimum norm solution with (x, ||Ax-b||₂, rank).
pub fn leastsq(a: KalkValue, b: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let b = vector(b, a.len(), "right-hand side")?;
    let s = factor_svd(a.clone())?;
    let x = apply_pinv(&s, &b)?;
    let residual = norm(
        a.iter()
            .zip(b)
            .map(|(row, b)| row.iter().zip(&x).fold(-b, |p, (&a, &x)| a.mul_add(x, p))),
    );
    finite([residual])?;
    Ok(values(vec![
        v(&x),
        n(residual),
        n(s.s.iter().filter(|&&x| x > s.cutoff).count() as f64),
    ]))
}
/// Real symmetric eigendecomposition. Returns ascending eigenvalues,
/// corresponding eigenvector columns, and absolute per-pair residuals.
pub fn eigh(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let k = sw(&a)?;
    let divisor = binary_scale(magnitude(&a));
    if divisor == 0. {
        return Ok(values(vec![v(&vec![0.; k]), m(&eye(k)), v(&vec![0.; k])]));
    }
    let a = scale(&a, divisor);
    let mut jacobi = a.clone();
    let mut eigenvectors = eye(k);
    let tolerance = tol(k, k);
    for j in 0..k {
        for l in j + 1..k {
            if (a[j][l] - a[l][j]).abs() > tolerance {
                return Err(failure(
                    "symmetric eigendecomposition requires a real symmetric matrix",
                ));
            }
            let average = 0.5 * (a[j][l] + a[l][j]);
            jacobi[j][l] = average;
            jacobi[l][j] = average;
        }
    }

    let mut converged = false;
    for _ in 0..64 {
        let mut rotated = false;
        for j in 0..k {
            for l in j + 1..k {
                let ab = jacobi[j][l];
                if ab.abs() <= tolerance * 0.25 {
                    continue;
                }
                let (tangent, c, s) = jacobi_rotation(jacobi[l][l] - jacobi[j][j], ab);
                jacobi[j][j] = (-tangent).mul_add(ab, jacobi[j][j]);
                jacobi[l][l] = tangent.mul_add(ab, jacobi[l][l]);
                jacobi[j][l] = 0.;
                jacobi[l][j] = 0.;
                for i in 0..k {
                    if i != j && i != l {
                        let (x, y) = (jacobi[i][j], jacobi[i][l]);
                        let x0 = (-s).mul_add(y, c * x);
                        let y0 = s.mul_add(x, c * y);
                        jacobi[i][j] = x0;
                        jacobi[j][i] = x0;
                        jacobi[i][l] = y0;
                        jacobi[l][i] = y0;
                    }
                    let (x, y) = (eigenvectors[i][j], eigenvectors[i][l]);
                    eigenvectors[i][j] = (-s).mul_add(y, c * x);
                    eigenvectors[i][l] = s.mul_add(x, c * y);
                }
                rotated = true;
            }
        }
        if !rotated {
            converged = true;
            break;
        }
    }
    if !converged {
        return Err(failure(
            "symmetric Jacobi eigendecomposition did not converge",
        ));
    }

    let mut order: Vec<_> = (0..k).collect();
    order.sort_by(|&i, &j| jacobi[i][i].total_cmp(&jacobi[j][j]));
    let ordered: D = eigenvectors
        .iter()
        .map(|row| order.iter().map(|&i| row[i]).collect())
        .collect();
    let mut lambda = Vec::new();
    let mut residuals = Vec::new();
    for (&i, vector) in order.iter().zip(t(&ordered)) {
        let physical_value = jacobi[i][i] * divisor;
        finite([physical_value])?;
        let value = physical_value / divisor;
        let residual = norm(
            a.iter()
                .zip(&vector)
                .map(|(row, &x)| (-value).mul_add(x, dot(row, &vector))),
        );
        if residual > 64. * tolerance || (norm(vector) - 1.).abs() > 64. * tolerance {
            return Err(failure(
                "symmetric eigendecomposition failed its residual check",
            ));
        }
        lambda.push(physical_value);
        residuals.push(residual * divisor);
    }
    finite(lambda.iter().chain(&residuals).copied())?;
    Ok(values(vec![v(&lambda), m(&ordered), v(&residuals)]))
}
/// Return (absolute residual, relative backward residual) for a real eigenpair.
pub fn eigencheck(a: KalkValue, lambda: KalkValue, u: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let k = sw(&a)?;
    let lambda = checked(&real_entry(lambda)?)?;
    let u = vector(u, k, "eigenvector")?;
    let uu = norm(u.iter().copied());
    if uu == 0. || !uu.is_finite() {
        return Err(failure("eigenvector must have a finite nonzero norm"));
    }
    let scale_factor = magnitude(&a).max(lambda.abs());
    if scale_factor == 0. {
        return Ok(v(&[0., 0.]));
    }
    let a = scale(&a, scale_factor);
    let lambda = lambda / scale_factor;
    let u: Vec<_> = u.iter().map(|x| x / uu).collect();
    let residual = norm(a.iter().zip(&u).map(|(row, &x)| dot(row, &u) - lambda * x));
    let absolute = (residual * scale_factor) * uu;
    finite([absolute])?;
    Ok(v(&[absolute, residual / (norm_rows(&a) + lambda.abs())]))
}
// A power-of-two scale avoids an initial rounding error for binary input.
fn binary_scale(value: f64) -> f64 {
    let magnitude = value.abs().to_bits();
    let exponent_bits = magnitude & 0x7ff0_0000_0000_0000;
    if exponent_bits != 0 {
        f64::from_bits(exponent_bits)
    } else if magnitude != 0 {
        f64::from_bits(1 << (63 - magnitude.leading_zeros()))
    } else {
        0.
    }
}
/// Full polynomial coefficients, highest degree first, via Faddeev–LeVerrier.
pub fn charpoly(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let k = sw(&a)?;
    if k > 32 {
        return Err(failure("characteristic polynomial is limited to order 32"));
    }
    let divisor = binary_scale(magnitude(&a));
    let mut p = vec![0.; k + 1];
    p[0] = 1.;
    if divisor == 0. {
        return Ok(v(&p));
    }
    let a = scale(&a, divisor);
    let mut b = eye(k);
    for i in 1..=k {
        let bt = t(&b);
        b = a
            .iter()
            .map(|row| bt.iter().map(|x| dot(row, x)).collect())
            .collect();
        let c = -(0..k).map(|j| b[j][j]).sum::<f64>() / i as f64;
        for (j, row) in b.iter_mut().enumerate() {
            row[j] += c;
        }
        p[i] = (0..i).fold(c, |x, _| x * divisor);
        if c != 0. && p[i] == 0. {
            return Err(failure("characteristic coefficient underflows f64"));
        }
    }
    finite(p.iter().copied())?;
    Ok(v(&p))
}
/// Frobenius, induced 1, infinity and spectral norms.
pub fn matnorms(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let one = t(&a)
        .iter()
        .map(|row| row.iter().map(|x| x.abs()).sum::<f64>())
        .fold(0., f64::max);
    let inf = a
        .iter()
        .map(|row| row.iter().map(|x| x.abs()).sum::<f64>())
        .fold(0., f64::max);
    let frob = norm_rows(&a);
    let s = factor_svd(a)?;
    let x = [frob, one, inf, s.s[0] * s.scale];
    finite(x)?;
    Ok(v(&x))
}
/// 2-norm condition number for square matrices, infinity at numerical singularity.
pub fn matcond(a: KalkValue) -> Result<KalkValue> {
    let a = array(a)?;
    let k = sw(&a)?;
    let s = factor_svd(a)?;
    Ok(n(if s.s[k - 1] <= s.cutoff {
        f64::INFINITY
    } else {
        s.s[0] / s.s[k - 1]
    }))
}

/// 0 Gaussian elimination, 1 Gauss–Jordan, 2 LU, 3 Householder QR.
pub fn linsolve_method(a: KalkValue, b: KalkValue, method: KalkValue) -> Result<KalkValue> {
    let method = real_entry(method)?;
    if method < 0. || method > 3. || method.clone().fract() != 0. {
        return Err(failure(
            "method must be 0 (Gauss), 1 (Jordan), 2 (LU), or 3 (QR)",
        ));
    }
    let select = checked(&method)?;
    if select == 1. {
        return super::linsolve(a, b);
    }
    let a = array(a)?;
    let k = sw(&a)?;
    let b = vector(b, k, "right-hand side")?;
    let x = match select {
        0. => {
            let divisor = magnitude(&a);
            if divisor == 0. {
                return Err(failure("matrix is numerically singular"));
            }
            let mut a = scale(&a, divisor);
            let mut b: Vec<_> = b.iter().map(|b| b / divisor).collect();
            for c in 0..k {
                let p = (c..k)
                    .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
                    .unwrap();
                if a[p][c].abs() <= tol(k, k) {
                    return Err(failure("matrix is numerically singular"));
                }
                a.swap(c, p);
                b.swap(c, p);
                for i in c + 1..k {
                    let f = a[i][c] / a[c][c];
                    for j in c + 1..k {
                        a[i][j] = (-f).mul_add(a[c][j], a[i][j]);
                    }
                    b[i] = (-f).mul_add(b[c], b[i]);
                }
            }
            substitute(&a, b)?
        }
        2. => lu_solve(factor_lu(a)?, b)?,
        3. => {
            let (q, r, d) = householder(a);
            if d == 0. || (0..k).any(|i| r[i][i].abs() <= tol(k, k)) {
                return Err(failure("matrix is numerically singular"));
            }
            let b: Vec<_> = b.iter().map(|b| b / d).collect();
            substitute(&r, t(&q).iter().map(|row| dot(row, &b)).collect())?
        }
        _ => {
            return Err(failure(
                "method must be 0 (Gauss), 1 (Jordan), 2 (LU), or 3 (QR)",
            ))
        }
    };
    Ok(v(&x))
}

fn sparse_index(x: &super::KalkFloat, max: usize) -> Result<usize> {
    if x < &1. || x > &(max as f64) || x.clone().fract() != 0. {
        return Err(failure(
            "sparse indices must be one-based integers within the shape",
        ));
    }
    Ok(checked(x)? as usize - 1)
}
fn input_vector(input: KalkValue, label: &str) -> Result<Vec<f64>> {
    let size = match &input {
        KalkValue::Vector(x) => x.len(),
        KalkValue::Matrix(x) => x.len(),
        _ => {
            return Err(failure(&format!(
                "{label} must be a vector or one-column matrix"
            )))
        }
    };
    vector(input, size, label)
}
/// Sparse (row, column, value) triplets, one-based indices; duplicates sum.
pub fn sparsemv(triples: KalkValue, x: KalkValue, rows: KalkValue) -> Result<KalkValue> {
    let rows = sparse_index(&real_entry(rows)?, 100_000)? + 1;
    let x = input_vector(x, "input vector")?;
    let mut y = vec![0.; rows];
    if matches!(&triples, KalkValue::Vector(triples) if triples.is_empty()) {
        return Ok(v(&y));
    }
    let triples = real_matrix_or_row(triples)?;
    if triples[0].len() != 3 || triples.len() > 100_000 {
        return Err(failure("expected up to 100000 sparse coordinate triplets"));
    }
    for triplet in triples {
        let i = sparse_index(&triplet[0], rows)?;
        let j = sparse_index(&triplet[1], x.len())?;
        y[i] = checked(&triplet[2])?.mul_add(x[j], y[i]);
    }
    finite(y.iter().copied())?;
    Ok(v(&y))
}
/// O(n) Thomas tridiagonal solve. A zero/unsafe pivot requires a pivoted solver.
pub fn tridisolve(
    lower: KalkValue,
    diag: KalkValue,
    upper: KalkValue,
    b: KalkValue,
) -> Result<KalkValue> {
    let d = input_vector(diag, "diagonal")?;
    let k = d.len();
    if k == 0 || k > 100_000 {
        return Err(failure("invalid tridiagonal dimension"));
    }
    let l = vector(lower, k - 1, "lower diagonal")?;
    let u = vector(upper, k - 1, "upper diagonal")?;
    let mut b = vector(b, k, "right-hand side")?;
    let divisor = d
        .iter()
        .chain(&l)
        .chain(&u)
        .fold(0.0_f64, |a, x| a.max(x.abs()));
    if divisor == 0. {
        return Err(failure("zero tridiagonal matrix"));
    }
    let mut d: Vec<_> = d.iter().map(|x| x / divisor).collect();
    b.iter_mut().for_each(|x| *x /= divisor);
    for i in 0..k {
        if d[i].abs() <= tol(k, k) {
            return Err(failure("unsafe Thomas pivot; use a pivoted dense solver"));
        }
        if i + 1 != k {
            let factor = (l[i] / divisor) / d[i];
            d[i + 1] = (-factor).mul_add(u[i] / divisor, d[i + 1]);
            b[i + 1] = (-factor).mul_add(b[i], b[i + 1]);
        }
    }
    b[k - 1] /= d[k - 1];
    for i in (0..k - 1).rev() {
        b[i] = (-(u[i] / divisor)).mul_add(b[i + 1], b[i]) / d[i];
    }
    finite(b.iter().copied())?;
    Ok(v(&b))
}

const MAX_Q_SIDE: usize = 24;
const MAX_Q_BITS: u64 = 4096;
fn int(x: super::KalkFloat) -> Result<BigInt> {
    #[cfg(feature = "rug")]
    let converted = if x.is_integer() && x.get_exp().unwrap_or(0) <= MAX_Q_BITS as i32 {
        x.to_integer()
            .filter(|n| u64::from(n.significant_bits()) <= MAX_Q_BITS)
            .and_then(|n| n.to_string().parse::<BigInt>().ok())
    } else {
        None
    };
    #[cfg(not(feature = "rug"))]
    let converted = if x.fract() == 0. && x.abs() <= 9_007_199_254_740_991. {
        Some(BigInt::from(x as i64))
    } else {
        None
    };
    converted.ok_or_else(|| failure("exact rational components must be representable integers"))
}
fn int_value(x: &BigInt) -> Result<KalkValue> {
    #[cfg(feature = "rug")]
    {
        let bits = x.bits().max(53) as u32;
        let x = rug::Float::parse(x.to_string())
            .map_err(|_| failure("cannot represent exact result"))?;
        Ok(KalkValue::Number(
            rug::Float::with_val(bits, x),
            crate::float!(0),
            None,
        ))
    }
    #[cfg(not(feature = "rug"))]
    {
        x.to_f64()
            .filter(|x| x.abs() <= 9_007_199_254_740_991.)
            .map(n)
            .ok_or_else(|| failure("exact result exceeds f64 safe integer range; use MPFR build"))
    }
}
fn bounded(x: BigRational) -> Result<BigRational> {
    if x.numer().bits().max(x.denom().bits()) > MAX_Q_BITS {
        Err(failure("exact rational bit budget exceeded"))
    } else {
        Ok(x)
    }
}
fn fraction(n: super::KalkFloat, d: super::KalkFloat) -> Result<BigRational> {
    let d = int(d)?;
    if d.is_zero() {
        return Err(failure("rational denominator must not be zero"));
    }
    bounded(BigRational::new(int(n)?, d))
}
fn rational_matrix(n: KalkValue, d: KalkValue) -> Result<Q> {
    let n = real_matrix_or_row(n)?;
    let d = real_matrix_or_row(d)?;
    if n.len() != d.len() || n[0].len() != d[0].len() || n.len().max(n[0].len()) > MAX_Q_SIDE {
        return Err(failure(
            "numerator and denominator shapes must match and be at most 24×24",
        ));
    }
    n.into_iter()
        .zip(d)
        .map(|(nr, dr)| {
            nr.into_iter()
                .zip(dr)
                .map(|(n, d)| fraction(n, d))
                .collect()
        })
        .collect()
}
fn eliminate(mut a: Q, cols: usize) -> Result<(Q, Vec<usize>)> {
    let mut pivots = Vec::new();
    for c in 0..cols {
        let start = pivots.len();
        let Some(p) = (start..a.len()).find(|&r| !a[r][c].is_zero()) else {
            continue;
        };
        a.swap(p, start);
        let divisor = a[start][c].clone();
        for x in &mut a[start][c..] {
            *x = bounded(x.clone() / &divisor)?;
        }
        let pivot = a[start].clone();
        for (i, row) in a.iter_mut().enumerate() {
            if i == start || row[c].is_zero() {
                continue;
            }
            let f = row[c].clone();
            for j in c..row.len() {
                row[j] = bounded(row[j].clone() - &f * &pivot[j])?;
            }
        }
        pivots.push(c);
    }
    Ok((a, pivots))
}
fn exact_matrix(a: &Q) -> Result<KalkValue> {
    let make = |den| -> Result<_> {
        a.iter()
            .map(|row| {
                row.iter()
                    .map(|x| int_value(if den { x.denom() } else { x.numer() }))
                    .collect()
            })
            .collect()
    };
    Ok(values(vec![
        KalkValue::Matrix(make(false)?),
        KalkValue::Matrix(make(true)?),
    ]))
}
fn exact_vector(a: &[BigRational]) -> Result<KalkValue> {
    let make = |den| -> Result<_> {
        a.iter()
            .map(|x| int_value(if den { x.denom() } else { x.numer() }))
            .collect()
    };
    Ok(values(vec![
        KalkValue::Vector(make(false)?),
        KalkValue::Vector(make(true)?),
    ]))
}
/// Exact RREF from integer numerator and denominator matrices.
pub fn rrefq(a: KalkValue, d: KalkValue) -> Result<KalkValue> {
    let a = rational_matrix(a, d)?;
    let cols = a[0].len();
    exact_matrix(&eliminate(a, cols)?.0)
}
/// Exact solution: (status,(xnum,xden),(Nnum,Nden),free_columns).
pub fn linsolveq(a: KalkValue, ad: KalkValue, b: KalkValue, bd: KalkValue) -> Result<KalkValue> {
    let mut a = rational_matrix(a, ad)?;
    let cols = a[0].len();
    let b = system_vector(b, a.len(), "RHS numerators")?;
    let bd = system_vector(bd, a.len(), "RHS denominators")?;
    for (row, (n, d)) in a.iter_mut().zip(b.into_iter().zip(bd)) {
        row.push(fraction(n, d)?);
    }
    let (a, pivots) = eliminate(a, cols)?;
    if a[pivots.len()..].iter().any(|row| !row[cols].is_zero()) {
        return Ok(values(vec![
            n(0.),
            values(vec![]),
            values(vec![]),
            values(vec![]),
        ]));
    }
    let mut x = vec![BigRational::zero(); cols];
    for (i, &j) in pivots.iter().enumerate() {
        x[j] = a[i][cols].clone();
    }
    let free: Vec<_> = (0..cols)
        .filter(|c| pivots.binary_search(c).is_err())
        .collect();
    if free.is_empty() {
        return Ok(values(vec![
            n(1.),
            exact_vector(&x)?,
            values(vec![]),
            values(vec![]),
        ]));
    }
    let mut basis = vec![vec![BigRational::zero(); free.len()]; cols];
    for (j, &col) in free.iter().enumerate() {
        basis[col][j] = BigRational::one();
        for (row, &p) in pivots.iter().enumerate() {
            basis[p][j] = -a[row][col].clone();
        }
    }
    Ok(values(vec![
        n(2.),
        exact_vector(&x)?,
        exact_matrix(&basis)?,
        v(&free.iter().map(|&j| (j + 1) as f64).collect::<Vec<_>>()),
    ]))
}

/// Exact determinant as a reduced (numerator, denominator) pair.
pub fn detq(a: KalkValue, d: KalkValue) -> Result<KalkValue> {
    let mut a = rational_matrix(a, d)?;
    let k = a.len();
    if a[0].len() != k {
        return Err(failure("determinant requires a square matrix"));
    }
    let mut det = BigRational::one();
    for col in 0..k {
        let Some(p) = (col..k).find(|&r| !a[r][col].is_zero()) else {
            return Ok(v(&[0., 1.]));
        };
        if col != p {
            a.swap(col, p);
            det = -det;
        }
        let pivot = a[col].clone();
        det = bounded(det * &pivot[col])?;
        for row in &mut a[col + 1..] {
            if row[col].is_zero() {
                continue;
            }
            let factor = bounded(row[col].clone() / &pivot[col])?;
            for j in col + 1..k {
                row[j] = bounded(row[j].clone() - &factor * &pivot[j])?;
            }
        }
    }
    Ok(values(vec![
        int_value(det.numer())?,
        int_value(det.denom())?,
    ]))
}

/// Exact inverse as separate integer numerator and denominator matrices.
pub fn invq(a: KalkValue, d: KalkValue) -> Result<KalkValue> {
    let mut a = rational_matrix(a, d)?;
    let k = a.len();
    if a[0].len() != k {
        return Err(failure("inverse requires a square matrix"));
    }
    for (i, row) in a.iter_mut().enumerate() {
        row.extend((0..k).map(|j| {
            if i == j {
                BigRational::one()
            } else {
                BigRational::zero()
            }
        }));
    }
    let (a, pivots) = eliminate(a, k)?;
    if pivots.len() != k {
        return Err(failure("matrix is exactly singular"));
    }
    let inverse = a
        .into_iter()
        .map(|row| row.into_iter().skip(k).collect())
        .collect();
    exact_matrix(&inverse)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair_product(a: &D, b: &D) -> D {
        let bt = t(b);
        a.iter()
            .map(|r| bt.iter().map(|c| dot(r, c)).collect())
            .collect()
    }
    fn near(a: &D, b: &D) {
        assert_eq!((a.len(), a[0].len()), (b.len(), b[0].len()));
        for (x, y) in a.iter().flatten().zip(b.iter().flatten()) {
            assert!((x - y).abs() <= 2e-10, "{} versus {}", x, y);
        }
    }
    fn tuple(x: KalkValue) -> Vec<KalkValue> {
        let KalkValue::Vector(x) = x else {
            panic!("expected tuple")
        };
        x
    }
    #[test]
    fn three_classical_factorizations_reconstruct() {
        let a = vec![vec![1., 2., 3.], vec![8., 2., 4.], vec![2., 4., 5.]];
        let x = tuple(lu(m(&a)).unwrap());
        let p = array(x[0].clone()).unwrap();
        let l = array(x[1].clone()).unwrap();
        let u = array(x[2].clone()).unwrap();
        near(&pair_product(&p, &a), &pair_product(&l, &u));
        let a = vec![vec![1., 2., 3.], vec![8., 2., 4.]];
        let (q, mut r, d) = householder(a.clone());
        r.iter_mut().flatten().for_each(|x| *x *= d);
        near(&pair_product(&q, &r), &a);
        near(&pair_product(&t(&q), &q), &eye(2));
        let a = vec![vec![4., 2.], vec![2., 3.]];
        let l = array(cholesky(m(&a)).unwrap()).unwrap();
        near(&pair_product(&l, &t(&l)), &a);
        assert!(cholesky(m(&vec![vec![1., 2.], vec![2., 1.]])).is_err());
    }
    #[test]
    fn jacobi_handles_tall_wide_and_rank_deficient() {
        for a in [
            vec![vec![1., 2., 3.], vec![8., 2., 4.]],
            vec![vec![1., 2.], vec![3., 4.], vec![5., 6.]],
            vec![vec![1., 2., 3.], vec![2., 4., 6.], vec![3., 6., 9.]],
            vec![vec![0., 0.], vec![0., 0.]],
        ] {
            let svd = factor_svd(a.clone()).unwrap();
            let us: D = svd
                .u
                .iter()
                .map(|r| {
                    r.iter()
                        .zip(&svd.s)
                        .map(|(x, s)| x * s * svd.scale)
                        .collect()
                })
                .collect();
            near(&pair_product(&us, &svd.vt), &a);
            near(&pair_product(&t(&svd.u), &svd.u), &eye(svd.s.len()));
            let ai = array(pinv(m(&a)).unwrap()).unwrap();
            let left = pair_product(&a, &ai);
            let right = pair_product(&ai, &a);
            near(&pair_product(&left, &a), &a);
            near(&pair_product(&right, &ai), &ai);
            near(&left, &t(&left));
            near(&right, &t(&right));
        }
    }
    #[test]
    fn jacobi_reconstructs_deterministic_dense_shapes() {
        let mut state = 0xfea7_4355_u32;
        for rows in 2..10 {
            for cols in 2..10 {
                let a: D = (0..rows)
                    .map(|_| {
                        (0..cols)
                            .map(|_| {
                                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                                (state % 133) as f64 / 27. - 2.
                            })
                            .collect()
                    })
                    .collect();
                let s = factor_svd(a.clone()).unwrap();
                let us: D =
                    s.u.iter()
                        .map(|r| {
                            r.iter()
                                .zip(&s.s)
                                .map(|(x, sigma)| x * sigma * s.scale)
                                .collect()
                        })
                        .collect();
                near(&pair_product(&us, &s.vt), &a);
                near(&pair_product(&t(&s.u), &s.u), &eye(s.s.len()));
                near(&pair_product(&s.vt, &t(&s.vt)), &eye(s.s.len()));
            }
        }
    }
    #[test]
    fn solve_selection_sparse_and_tridiagonal_match() {
        let a = vec![vec![2., 1., 0.], vec![1., 3., 1.], vec![0., 1., 2.]];
        let b = v(&[4., 10., 8.]);
        for i in 0..4 {
            let x = linsolve_method(m(&a), b.clone(), n(i as f64)).unwrap();
            near(&vec![vector(x, 3, "x").unwrap()], &vec![vec![1., 2., 3.]]);
        }
        let x = tridisolve(v(&[1., 1.]), v(&[2., 3., 2.]), v(&[1., 1.]), b).unwrap();
        near(&vec![vector(x, 3, "x").unwrap()], &vec![vec![1., 2., 3.]]);
        let x = sparsemv(
            m(&vec![vec![1., 2., 3.], vec![1., 2., 2.], vec![2., 1., -2.]]),
            v(&[4., 5.]),
            n(3.),
        )
        .unwrap();
        near(&vec![vector(x, 3, "x").unwrap()], &vec![vec![25., -8., 0.]]);
    }
    #[test]
    fn exact_rationals_return_reduced_pairs_and_null_basis() {
        let a = m(&vec![vec![1., 1.]]);
        let d = m(&vec![vec![2., 3.]]);
        let x = tuple(linsolveq(a, d, v(&[1.]), v(&[1.])).unwrap());
        assert_eq!(x[0], n(2.));
        let particular = tuple(x[1].clone());
        assert_eq!(particular[0], v(&[2., 0.]));
        assert_eq!(particular[1], v(&[1., 1.]));
        let basis = tuple(x[2].clone());
        assert_eq!(basis[0], m(&vec![vec![-2.], vec![1.]]));
        assert_eq!(basis[1], m(&vec![vec![3.], vec![1.]]));
        assert_eq!(x[3], v(&[2.]));
        let a = m(&vec![vec![1., 0.], vec![0., 1.]]);
        let d = m(&vec![vec![2., 1.], vec![1., 3.]]);
        assert_eq!(detq(a.clone(), d.clone()).unwrap(), v(&[1., 6.]));
        let inverse = tuple(invq(a, d).unwrap());
        assert_eq!(inverse[0], m(&vec![vec![2., 0.], vec![0., 3.]]));
        let bad = m(&vec![vec![0.]]);
        assert!(rrefq(bad.clone(), bad).is_err());
    }
    #[test]
    fn symmetric_eigenpairs_reconstruct_and_report_residuals() {
        for a in [
            vec![vec![2., 1.], vec![1., 2.]],
            vec![vec![1., -2., 3.], vec![-2., -4., 5.], vec![3., 5., 6.]],
            vec![vec![2., 0.], vec![0., 2.]],
            vec![vec![0., 0.], vec![0., 0.]],
        ] {
            let k = a.len();
            let x = tuple(eigh(m(&a)).unwrap());
            let lambda = vector(x[0].clone(), k, "lambda").unwrap();
            assert!(lambda.windows(2).all(|pair| pair[0] <= pair[1]));
            let q = array(x[1].clone()).unwrap();
            let residual = vector(x[2].clone(), k, "residual").unwrap();
            assert!(residual.iter().all(|&x| x < 1e-12));
            near(&pair_product(&t(&q), &q), &eye(k));
            let scaled: D = q
                .iter()
                .map(|row| row.iter().zip(&lambda).map(|(x, l)| x * l).collect())
                .collect();
            near(&pair_product(&scaled, &t(&q)), &a);
        }
        let scaled = tuple(eigh(m(&vec![vec![2e200, 1e200], vec![1e200, 2e200]])).unwrap());
        let lambda = vector(scaled[0].clone(), 2, "lambda").unwrap();
        assert!((lambda[0] / 1e200 - 1.).abs() < 1e-14 && (lambda[1] / 1e200 - 3.).abs() < 1e-14);
        assert!(eigh(m(&vec![vec![2., 1.], vec![0., 2.]])).is_err());
    }
    #[test]
    fn condition_residual_and_polynomial_are_meaningful() {
        let a = m(&vec![vec![2., 0.], vec![0., 3.]]);
        near(
            &vec![vector(charpoly(a.clone()).unwrap(), 3, "coefficients").unwrap()],
            &vec![vec![1., -5., 6.]],
        );
        near(
            &vec![vector(matnorms(a.clone()).unwrap(), 4, "norms").unwrap()],
            &vec![vec![13.0_f64.sqrt(), 3., 3., 3.]],
        );
        let decomposition = tuple(svd(a.clone()).unwrap());
        near(
            &vec![vector(decomposition[1].clone(), 2, "singular values").unwrap()],
            &vec![vec![3., 2.]],
        );
        assert_eq!(matcond(a.clone()).unwrap(), n(1.5));
        assert_eq!(
            eigencheck(a.clone(), n(3.), v(&[0., 2.])).unwrap(),
            v(&[0., 0.])
        );
        let x = tuple(leastsq(m(&vec![vec![1.], vec![1.]]), v(&[1., 3.])).unwrap());
        near(
            &vec![vector(x[0].clone(), 1, "x").unwrap()],
            &vec![vec![2.]],
        );
        assert!((x[1].to_f64() - 2.0_f64.sqrt()).abs() < 1e-14);
        assert_eq!(x[2], n(1.));
        let z = tuple(leastsq(m(&vec![vec![0.], vec![0.]]), v(&[3., 4.])).unwrap());
        assert_eq!(z[0], v(&[0.]));
        assert_eq!(z[1], n(5.));
        assert_eq!(z[2], n(0.));
    }
}
