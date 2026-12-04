use std::convert::TryInto;

use crate::{
    errors::KalkError,
    float,
    kalk_value::{KalkFloat, KalkValue},
};

type Matrix = Vec<Vec<KalkFloat>>;
const TRACE_CELL_LIMIT: usize = 100_000;

fn failure(message: &str) -> KalkError {
    KalkError::EvaluationError(message.into())
}

fn real_entry(value: KalkValue) -> Result<KalkFloat, KalkError> {
    match value {
        KalkValue::Number(re, im, None) if im == 0.0 && re.is_finite() => Ok(re),
        KalkValue::Number(_, _, Some(_)) => Err(KalkError::InvalidUnit),
        KalkValue::Number(_, im, _) if im != 0.0 => Err(KalkError::ExpectedReal),
        _ => Err(KalkError::Expected("a finite real number".into())),
    }
}

fn real_matrix(x: KalkValue) -> Result<Matrix, KalkError> {
    let KalkValue::Matrix(rows) = x else {
        return Err(KalkError::Expected("a non-empty matrix".into()));
    };
    let width = rows.first().map_or(0, Vec::len);
    if width == 0 {
        return Err(KalkError::Expected("a non-empty matrix".into()));
    }
    rows.into_iter()
        .map(|row| {
            if row.len() != width {
                return Err(KalkError::InconsistentColumnWidths);
            }
            row.into_iter().map(real_entry).collect()
        })
        .collect()
}

// Kalker parses a single bracketed row as a Vector rather than a Matrix.
fn real_matrix_or_row(x: KalkValue) -> Result<Matrix, KalkError> {
    match x {
        KalkValue::Vector(row) => real_matrix(KalkValue::Matrix(vec![row])),
        matrix => real_matrix(matrix),
    }
}

fn matrix_value(a: &Matrix) -> KalkValue {
    KalkValue::Matrix(
        a.iter()
            .map(|row| {
                row.iter()
                    .map(|x| KalkValue::Number(x.clone(), float!(0), None))
                    .collect()
            })
            .collect(),
    )
}

fn tolerance(a: &Matrix, columns: usize) -> KalkFloat {
    #[cfg(feature = "rug")]
    let epsilon = {
        let bits = a
            .iter()
            .flat_map(|row| &row[..columns])
            .map(KalkFloat::prec)
            .min()
            .unwrap_or(53);
        float!(1) >> bits.saturating_sub(1)
    };
    #[cfg(not(feature = "rug"))]
    let epsilon = f64::EPSILON;
    epsilon * (8.0 * a.len().max(columns) as f64)
}

fn magnitude_cmp(a: &KalkFloat, b: &KalkFloat) -> std::cmp::Ordering {
    a.clone()
        .abs()
        .partial_cmp(&b.clone().abs())
        .expect("validated finite matrix entry")
}

struct Trace {
    frames: Vec<KalkValue>,
    operations: bool,
}

impl Trace {
    fn new(operations: bool) -> Self {
        Self {
            frames: Vec::new(),
            operations,
        }
    }
}

fn snapshot(
    a: &Matrix,
    trace: &mut Option<Trace>,
    code: i32,
    target: usize,
    source: usize,
    factor: Option<&KalkFloat>,
) -> Result<(), KalkError> {
    if let Some(trace) = trace {
        let cells = a
            .len()
            .saturating_mul(a[0].len())
            .saturating_add(if trace.operations { 4 } else { 0 });
        if cells.saturating_mul(trace.frames.len() + 1) > TRACE_CELL_LIMIT {
            return Err(failure("row-operation trace too large; use rref instead"));
        }
        let matrix = matrix_value(a);
        trace.frames.push(if trace.operations {
            KalkValue::Vector(vec![
                KalkValue::from(code),
                KalkValue::from(target as f64),
                KalkValue::from(source as f64),
                number(factor.cloned().unwrap_or_else(|| float!(0))),
                matrix,
            ])
        } else {
            matrix
        });
    }
    Ok(())
}

struct Reduction {
    rows: Matrix,
    pivots: Vec<usize>,
    pivot_score: KalkFloat,
}

fn reduce(
    mut a: Matrix,
    columns: usize,
    trace: &mut Option<Trace>,
    track_rhs_scale: bool,
) -> Result<Reduction, KalkError> {
    snapshot(&a, trace, 0, 0, 0, None)?;
    let rows = a.len();
    let tol = tolerance(&a, columns);
    let mut largest = float!(0);
    let thresholds = (0..columns)
        .map(|col| {
            let maximum = a
                .iter()
                .map(|row| &row[col])
                .max_by(|a, b| magnitude_cmp(a, b))
                .expect("non-empty matrix");
            let absolute = maximum.clone().abs();
            if absolute > largest {
                largest = absolute.clone();
            }
            absolute * &tol
        })
        .collect::<Vec<_>>();
    let mut pivot_row = 0;
    let mut pivots = Vec::new();
    let mut smallest: Option<KalkFloat> = None;
    for (col, threshold) in thresholds.iter().enumerate() {
        if pivot_row == rows {
            break;
        }
        let offset = a[pivot_row..]
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| magnitude_cmp(&a[col], &b[col]))
            .expect("some rows remain")
            .0;
        let best = pivot_row + offset;
        if a[best][col].clone().abs() <= *threshold {
            let mut cleaned = false;
            for row in &mut a[pivot_row..] {
                if row[col] != 0.0 {
                    row[col] = float!(0);
                    cleaned = true;
                }
            }
            if cleaned {
                snapshot(&a, trace, 4, 0, 0, None)?;
            }
            continue;
        }
        if best != pivot_row {
            a.swap(best, pivot_row);
            snapshot(&a, trace, 1, pivot_row + 1, best + 1, None)?;
        }
        let pivot = a[pivot_row][col].clone();
        let abs_pivot = pivot.clone().abs();
        if smallest
            .as_ref()
            .map_or(true, |current| &abs_pivot < current)
        {
            smallest = Some(abs_pivot);
        }
        if pivot != 1.0 {
            for (col, entry) in a[pivot_row].iter_mut().enumerate() {
                let divisor = if track_rhs_scale && col == columns + 1 {
                    pivot.clone().abs()
                } else {
                    pivot.clone()
                };
                *entry = entry.clone() / divisor;
                if !entry.is_finite() {
                    return Err(failure("non-finite intermediate in row reduction"));
                }
            }
            a[pivot_row][col] = float!(1);
            snapshot(&a, trace, 2, pivot_row + 1, 0, Some(&pivot))?;
        }
        let normalized_pivot = a[pivot_row].clone();
        for row in 0..rows {
            let factor = a[row][col].clone();
            if row == pivot_row || factor == 0.0 {
                continue;
            }
            for (col, (entry, pivot_entry)) in a[row].iter_mut().zip(&normalized_pivot).enumerate()
            {
                *entry = if track_rhs_scale && col == columns + 1 {
                    entry.clone() + factor.clone().abs() * pivot_entry.clone()
                } else {
                    entry.clone() - factor.clone() * pivot_entry.clone()
                };
                if !entry.is_finite() {
                    return Err(failure("non-finite intermediate in row reduction"));
                }
            }
            a[row][col] = float!(0);
            snapshot(&a, trace, 3, row + 1, pivot_row + 1, Some(&factor))?;
        }
        pivots.push(col);
        pivot_row += 1;
    }
    // Dropped pivots are numerical zeros. Preserve small but meaningful
    // coefficients in pivot rows rather than zeroing every small number.
    let mut cleaned = false;
    for row in &mut a[pivot_row..] {
        for entry in &mut row[..columns] {
            if *entry != 0.0 {
                *entry = float!(0);
                cleaned = true;
            }
        }
    }
    if cleaned {
        snapshot(&a, trace, 4, 0, 0, None)?;
    }
    let pivot_score = match smallest {
        Some(minimum) if minimum < largest => minimum / largest,
        Some(_) => float!(1),
        None => float!(0),
    };
    Ok(Reduction {
        rows: a,
        pivots,
        pivot_score,
    })
}

/// Reduced row echelon form of a finite, real, unitless matrix.
pub fn rref(x: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let columns = a[0].len();
    let reduction = reduce(a, columns, &mut None, false)?;
    Ok(matrix_value(&reduction.rows))
}

/// The original matrix, then one snapshot per row operation or numerical
/// cleanup. The last snapshot is the result returned by rref.
pub fn rref_steps(x: KalkValue) -> Result<KalkValue, KalkError> {
    trace_rref(x, false)
}

/// RREF trace as (code, target row, source row, factor, resulting matrix).
/// Codes: 0 initial, 1 swap, 2 divide, 3 subtract factor × source,
/// 4 numerical cleanup. Row indices are one-based; 0 means not applicable.
pub fn rref_ops(x: KalkValue) -> Result<KalkValue, KalkError> {
    trace_rref(x, true)
}

fn trace_rref(x: KalkValue, operations: bool) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let columns = a[0].len();
    let mut trace = Some(Trace::new(operations));
    reduce(a, columns, &mut trace, false)?;
    Ok(KalkValue::Vector(trace.expect("trace requested").frames))
}

fn row_apply(mut a: Matrix, op: KalkValue) -> Result<Matrix, KalkError> {
    let KalkValue::Vector(fields) = op else {
        return Err(failure(
            "row operation must be (code, target, source, factor)",
        ));
    };
    let [code, target, source, factor]: [KalkValue; 4] = fields
        .try_into()
        .map_err(|_| failure("row operation must be (code, target, source, factor)"))?;
    let code = checked_index(code, 3)?;
    let target = checked_index(target, a.len())? - 1;
    let factor = real_entry(factor)?;
    if code == 2 {
        if real_entry(source)? != 0.0 || factor == 0.0 {
            return Err(failure("division requires source 0 and a nonzero factor"));
        }
        for entry in &mut a[target] {
            *entry = entry.clone() / &factor;
        }
    } else {
        let source = checked_index(source, a.len())? - 1;
        if target == source {
            return Err(failure("swap and elimination require distinct rows"));
        }
        if code == 1 {
            if factor != 0.0 {
                return Err(failure("row swap requires factor 0"));
            }
            a.swap(target, source);
        } else {
            let from = a[source].clone();
            for (entry, source_entry) in a[target].iter_mut().zip(from) {
                *entry = entry.clone() - factor.clone() * source_entry;
            }
        }
    }
    if a[target].iter().any(|entry| !entry.is_finite()) {
        return Err(failure("non-finite result of row operation"));
    }
    Ok(a)
}

/// Replay an elementary row operation using the codes from rref_ops:
/// swap (1), divide (2), or subtract factor × source from target (3).
pub fn rowop(a: KalkValue, op: KalkValue) -> Result<KalkValue, KalkError> {
    Ok(matrix_value(&row_apply(real_matrix_or_row(a)?, op)?))
}

/// Compare a learner's matrix with the result of one row operation.
/// Returns (matches at native precision, maximum absolute entrywise error).
pub fn rowverify(a: KalkValue, b: KalkValue, op: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(a)?;
    let b = real_matrix_or_row(b)?;
    let width = a[0].len();
    if a.len() != b.len() || width != b[0].len() {
        return Err(KalkError::IncompatibleVectorsMatrixes);
    }
    let (a_eps, b_eps) = (tolerance(&a, width), tolerance(&b, width));
    let eps = if a_eps <= b_eps { a_eps } else { b_eps };
    let expected = row_apply(a, op)?;
    let mut maximum = float!(0);
    let mut matches = true;
    for (x, y) in expected.iter().flatten().zip(b.iter().flatten()) {
        let error = (x.clone() - y).abs();
        if !error.is_finite() {
            return Err(failure("row verification error is outside numeric range"));
        }
        let x = x.clone().abs();
        let y = y.clone().abs();
        let scale = if x >= y { x } else { y };
        // Divide the error by scale instead of multiplying scale by epsilon
        // so that comparisons remain meaningful for tiny normal values.
        if scale != 0.0 && error.clone() / scale > eps {
            matches = false;
        }
        if error > maximum {
            maximum = error;
        }
    }
    Ok(KalkValue::Vector(vec![
        KalkValue::Boolean(matches),
        number(maximum),
    ]))
}

/// Numerical rank under the same pivot tolerance as rref.
pub fn rank(x: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let columns = a[0].len();
    let reduction = reduce(a, columns, &mut None, false)?;
    Ok(KalkValue::from(reduction.pivots.len() as f64))
}

fn checked_index(x: KalkValue, maximum: usize) -> Result<usize, KalkError> {
    let value = real_entry(x)?;
    if value < 1.0_f64 || value > maximum as f64 || value.clone().fract() != 0.0_f64 {
        return Err(failure(&format!(
            "expected an integer between 1 and {}",
            maximum
        )));
    }
    Ok(crate::primitive!(value) as usize)
}

fn identity_row(i: usize, n: usize) -> impl Iterator<Item = KalkFloat> {
    (0..n).map(move |j| if i == j { float!(1) } else { float!(0) })
}

/// n × n identity matrix. Bound the allocation to 65,536 cells.
pub fn eye(n: KalkValue) -> Result<KalkValue, KalkError> {
    let n = checked_index(n, 256)?;
    let a = (0..n).map(|i| identity_row(i, n).collect()).collect();
    Ok(matrix_value(&a))
}

/// Inverse of a nonsingular real square matrix.
pub fn inv(x: KalkValue) -> Result<KalkValue, KalkError> {
    let mut a = real_matrix_or_row(x)?;
    let n = a.len();
    if a[0].len() != n {
        return Err(failure("inverse requires a square matrix"));
    }
    for (i, row) in a.iter_mut().enumerate() {
        row.extend(identity_row(i, n));
    }
    let Reduction {
        rows: a, pivots, ..
    } = reduce(a, n, &mut None, false)?;
    if pivots.len() != n {
        return Err(failure("matrix is singular at the current precision"));
    }
    let result = a
        .into_iter()
        .map(|row| row.into_iter().skip(n).collect())
        .collect();
    Ok(matrix_value(&result))
}

fn number(value: KalkFloat) -> KalkValue {
    KalkValue::Number(value, float!(0), None)
}

fn vector_value(x: Vec<KalkFloat>) -> KalkValue {
    KalkValue::Vector(x.into_iter().map(number).collect())
}

fn system_vector(x: KalkValue, expected: usize, label: &str) -> Result<Vec<KalkFloat>, KalkError> {
    let values = match x {
        KalkValue::Vector(values) => values
            .into_iter()
            .map(real_entry)
            .collect::<Result<Vec<_>, _>>()?,
        matrix @ KalkValue::Matrix(_) => {
            let matrix = real_matrix(matrix)?;
            if matrix[0].len() != 1 {
                return Err(failure(&format!(
                    "{label} must be a vector or one-column matrix"
                )));
            }
            matrix.into_iter().map(|mut row| row.remove(0)).collect()
        }
        _ => {
            return Err(failure(&format!(
                "{label} must be a vector or one-column matrix"
            )))
        }
    };
    if values.len() != expected {
        return Err(failure(&format!(
            "{label} length must equal {expected} for this matrix"
        )));
    }
    Ok(values)
}

struct LinearSolution {
    particular: Vec<KalkFloat>,
    basis: Option<Matrix>,
}

impl LinearSolution {
    fn value(self) -> KalkValue {
        let particular = vector_value(self.particular);
        match self.basis {
            Some(basis) => KalkValue::Vector(vec![particular, matrix_value(&basis)]),
            None => particular,
        }
    }
}

struct LinearReport {
    solution: Option<LinearSolution>,
    ill: bool,
    pivot_score: KalkFloat,
}

fn solve(mut a: Matrix, rhs: &[KalkFloat]) -> Result<LinearReport, KalkError> {
    let columns = a[0].len();
    let rows = a.len();
    let tol = tolerance(&a, columns);
    for (row, value) in a.iter_mut().zip(rhs) {
        // Propagate a local error bound through row operations; applying
        // tolerance first avoids overflow in the unscaled magnitude sum.
        row.push(value.clone());
        row.push(value.clone().abs() * &tol);
    }
    let Reduction {
        rows: a,
        pivots,
        pivot_score,
    } = reduce(a, columns, &mut None, true)?;
    let ill = pivots.len() < rows.min(columns) || pivot_score <= 1e-8 || pivot_score <= tol.sqrt();
    if a[pivots.len()..]
        .iter()
        .any(|row| row[columns].clone().abs() > row[columns + 1])
    {
        return Ok(LinearReport {
            solution: None,
            ill,
            pivot_score,
        });
    }
    let mut particular = vec![float!(0); columns];
    for (row, &column) in pivots.iter().enumerate() {
        particular[column] = a[row][columns].clone();
    }
    let basis = if pivots.len() == columns {
        None
    } else {
        let free = (0..columns)
            .filter(|col| pivots.binary_search(col).is_err())
            .collect::<Vec<_>>();
        let mut basis = vec![vec![float!(0); free.len()]; columns];
        for (j, &column) in free.iter().enumerate() {
            basis[column][j] = float!(1);
            for (row, &pivot) in pivots.iter().enumerate() {
                basis[pivot][j] = -a[row][column].clone();
            }
        }
        Some(basis)
    };
    Ok(LinearReport {
        solution: Some(LinearSolution { particular, basis }),
        ill,
        pivot_score,
    })
}

fn residual_norm(a: &Matrix, x: &[KalkFloat], b: &[KalkFloat]) -> Result<KalkFloat, KalkError> {
    let mut norm = float!(0);
    for (row, rhs) in a.iter().zip(b) {
        let mut difference = -rhs.clone();
        for (coefficient, component) in row.iter().zip(x) {
            #[cfg(feature = "rug")]
            {
                difference = coefficient.clone().mul_add(component, &difference);
            }
            #[cfg(not(feature = "rug"))]
            {
                difference = coefficient.mul_add(*component, difference);
            }
        }
        #[cfg(feature = "rug")]
        {
            norm = norm.hypot(&difference);
        }
        #[cfg(not(feature = "rug"))]
        {
            norm = norm.hypot(difference);
        }
        if !norm.is_finite() {
            return Err(failure(
                "non-finite intermediate while computing the residual",
            ));
        }
    }
    Ok(norm)
}

/// Solve Ax = b. Returns x for a unique solution, or (x0, N) with
/// x = x0 + N t for arbitrary parameters t if the system is underdetermined.
pub fn linsolve(x: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let rhs = system_vector(b, a.len(), "right-hand side")?;
    solve(a, &rhs)?
        .solution
        .map(LinearSolution::value)
        .ok_or_else(|| failure("linear system is inconsistent (no solutions)"))
}

/// Absolute Euclidean residual ||Ax-b||₂ for a specified solution candidate.
pub fn linresidual(a: KalkValue, x: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(a)?;
    let x = system_vector(x, a[0].len(), "candidate solution")?;
    let b = system_vector(b, a.len(), "right-hand side")?;
    residual_norm(&a, &x, &b).map(number)
}

/// (status, solution, residual, ill-conditioned, pivot score)
/// status: 1 unique, 0 inconsistent, 2 infinite, -1 numerical failure.
/// Unavailable fields are empty vectors. For infinite solutions the residual
/// is for the particular solution x0. A small residual does not certify
/// a small error in the solution. A rank-deficient or small-pivot system
/// sets the warning flag; the pivot score is not a condition number.
pub fn linsolve_info(x: KalkValue, b: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let rhs = system_vector(b, a.len(), "right-hand side")?;
    let missing = || KalkValue::Vector(vec![]);
    let numeric_failure = || {
        KalkValue::Vector(vec![
            KalkValue::from(-1),
            missing(),
            missing(),
            missing(),
            missing(),
        ])
    };
    let Ok(report) = solve(a.clone(), &rhs) else {
        return Ok(numeric_failure());
    };
    let (status, solution, residual) = match report.solution {
        None => (0, missing(), missing()),
        Some(solution) => {
            let Ok(residual) = residual_norm(&a, &solution.particular, &rhs) else {
                return Ok(numeric_failure());
            };
            (
                if solution.basis.is_some() { 2 } else { 1 },
                solution.value(),
                number(residual),
            )
        }
    };
    Ok(KalkValue::Vector(vec![
        KalkValue::from(status),
        solution,
        residual,
        KalkValue::Boolean(report.ill),
        number(report.pivot_score),
    ]))
}

/// Determinant of the submatrix obtained by deleting row i and column j.
/// Indices are 1-based, and the empty determinant is 1.
pub fn minor(x: KalkValue, i: KalkValue, j: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix_or_row(x)?;
    let n = a.len();
    if a[0].len() != n {
        return Err(failure("a scalar minor requires a square matrix"));
    }
    let i = checked_index(i, n)? - 1;
    let j = checked_index(j, n)? - 1;
    let mut a: Matrix = a
        .into_iter()
        .enumerate()
        .filter(|(row, _)| *row != i)
        .map(|(_, row)| {
            row.into_iter()
                .enumerate()
                .filter(|(col, _)| *col != j)
                .map(|(_, x)| x)
                .collect()
        })
        .collect();

    // Pivoted elimination computes the determinant in cubic time, even
    // when the deleted row and column leave a large matrix.
    let mut determinant = float!(1);
    let mut pivots = Vec::with_capacity(n - 1);
    for col in 0..a.len() {
        let best = (col..a.len())
            .max_by(|&i, &j| magnitude_cmp(&a[i][col], &a[j][col]))
            .expect("at least one row remains");
        if a[best][col] == 0.0 {
            return Ok(KalkValue::from(0.0));
        }
        if col != best {
            a.swap(col, best);
            determinant = -determinant;
        }
        let pivot = a[col][col].clone();
        pivots.push(pivot.clone());
        let (processed, remaining) = a.split_at_mut(col + 1);
        let pivot_row = &processed[col];
        for row in remaining {
            let factor = row[col].clone() / pivot.clone();
            for (entry, value) in row[col + 1..].iter_mut().zip(&pivot_row[col + 1..]) {
                *entry = entry.clone() - factor.clone() * value.clone();
                if !entry.is_finite() {
                    return Err(failure("non-finite intermediate in minor"));
                }
            }
        }
    }
    // Balance small and large factors to reduce intermediate under/overflow.
    pivots.sort_by(magnitude_cmp);
    let mut factors = pivots.into_iter();
    while let Some(pivot) = if determinant.clone().abs() < 1.0_f64 {
        factors.next_back()
    } else {
        factors.next()
    } {
        determinant = determinant * pivot;
        if !determinant.is_finite() {
            return Err(failure("minor is outside the representable range"));
        }
    }
    Ok(KalkValue::Number(determinant, float!(0), None))
}

fn dot(a: &[KalkFloat], b: &[KalkFloat]) -> KalkFloat {
    a.iter()
        .zip(b)
        .fold(float!(0), |sum, (x, y)| sum + x.clone() * y.clone())
}

/// Modified Gram–Schmidt with a reorthogonalization pass. Input and output
/// vectors are columns. Reject linearly dependent columns.
pub fn orthogonalize(x: KalkValue) -> Result<KalkValue, KalkError> {
    let a = real_matrix(x)?;
    let tol = tolerance(&a, a[0].len());
    let (rows, cols) = (a.len(), a[0].len());
    if cols > rows {
        return Err(failure(
            "more columns than rows; the columns are linearly dependent",
        ));
    }

    let mut basis: Vec<Vec<KalkFloat>> = Vec::with_capacity(cols);
    for column in 0..cols {
        let mut v = a.iter().map(|row| row[column].clone()).collect::<Vec<_>>();
        let scale = v
            .iter()
            .max_by(|a, b| magnitude_cmp(a, b))
            .expect("non-empty column")
            .clone()
            .abs();
        if scale == 0.0 {
            return Err(failure("the columns are linearly dependent"));
        }
        // Scaling before taking a norm avoids overflow and underflow.
        for value in &mut v {
            *value = value.clone() / scale.clone();
        }
        let initial_norm = dot(&v, &v).sqrt();
        for _ in 0..2 {
            for q in &basis {
                let projection = dot(&v, q);
                for (value, q_i) in v.iter_mut().zip(q) {
                    *value = value.clone() - projection.clone() * q_i.clone();
                }
            }
        }
        let norm = dot(&v, &v).sqrt();
        if !norm.is_finite() || norm <= initial_norm * &tol {
            return Err(failure(
                "the columns are linearly dependent at the current precision",
            ));
        }
        for value in &mut v {
            *value = value.clone() / norm.clone();
        }
        basis.push(v);
    }

    let result = (0..rows)
        .map(|row| basis.iter().map(|col| col[row].clone()).collect())
        .collect();
    Ok(matrix_value(&result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix(rows: &[&[f64]]) -> KalkValue {
        KalkValue::Matrix(
            rows.iter()
                .map(|row| row.iter().map(|&x| KalkValue::from(x)).collect())
                .collect(),
        )
    }

    fn vector(values: &[f64]) -> KalkValue {
        KalkValue::Vector(values.iter().map(|&x| KalkValue::from(x)).collect())
    }

    #[test]
    fn everyday_single_row_matrix_literal_is_a_vector() {
        assert_eq!(rank(vector(&[1.0, 2.0])), Ok(KalkValue::from(1.0)));
        assert_eq!(inv(vector(&[2.0])), Ok(matrix(&[&[0.5]])));
        assert_eq!(linsolve(vector(&[2.0]), vector(&[4.0])), Ok(vector(&[2.0])));
        assert_eq!(
            minor(vector(&[2.0]), KalkValue::from(1.0), KalkValue::from(1.0)),
            Ok(KalkValue::from(1.0))
        );
    }

    #[test]
    fn everyday_rank_inverse_and_identity() {
        let rank_one = matrix(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]]);
        assert_eq!(rank(rank_one), Ok(KalkValue::from(1.0)));
        assert_eq!(
            rank(matrix(&[&[0.0, 0.0], &[0.0, 0.0]])),
            Ok(KalkValue::from(0.0))
        );
        let a = matrix(&[&[1.0, 2.0], &[3.0, 8.0]]);
        let identity = matrix(&[&[1.0, 0.0], &[0.0, 1.0]]);
        assert_eq!(eye(KalkValue::from(2.0)), Ok(identity.clone()));
        let approx_inverse = inv(a.clone()).unwrap();
        let product = real_matrix(a.mul_without_unit(&approx_inverse).unwrap()).unwrap();
        for (i, row) in product.iter().enumerate() {
            for (j, value) in row.iter().enumerate() {
                let expected = if i == j { 1.0_f64 } else { 0.0_f64 };
                assert!((value.clone() - expected).abs() < 1e-12);
            }
        }
        assert!(inv(matrix(&[&[1.0, 2.0], &[1.0, 2.0]])).is_err());
        assert!(inv(matrix(&[&[1.0, 2.0]])).is_err());
        for n in [0.0, 1.5, 257.0, f64::INFINITY] {
            assert!(eye(KalkValue::from(n)).is_err());
        }
    }

    #[test]
    fn everyday_linear_systems_cover_all_three_outcomes() {
        let full = matrix(&[&[2.0, 0.0], &[0.0, 4.0], &[2.0, 4.0]]);
        assert_eq!(
            linsolve(full.clone(), vector(&[6.0, 8.0, 14.0])),
            Ok(vector(&[3.0, 2.0]))
        );
        assert_eq!(
            linsolve(full.clone(), matrix(&[&[6.0], &[8.0], &[14.0]])),
            Ok(vector(&[3.0, 2.0]))
        );
        assert!(linsolve(full, vector(&[6.0])).is_err());
        let rank_one = matrix(&[&[1.0, 2.0, 3.0], &[2.0, 4.0, 6.0]]);
        assert_eq!(
            linsolve(rank_one.clone(), vector(&[4.0, 8.0])),
            Ok(KalkValue::Vector(vec![
                vector(&[4.0, 0.0, 0.0]),
                matrix(&[&[-2.0, -3.0], &[1.0, 0.0], &[0.0, 1.0]])
            ])),
        );
        let err = linsolve(rank_one, vector(&[4.0, 9.0])).unwrap_err();
        assert!(err.to_string().contains("no solution"));
        let zero = matrix(&[&[0.0, 0.0], &[0.0, 0.0]]);
        assert_eq!(
            linsolve(zero, vector(&[0.0, 0.0])),
            Ok(KalkValue::Vector(vec![
                vector(&[0.0, 0.0]),
                matrix(&[&[1.0, 0.0], &[0.0, 1.0]])
            ]))
        );
    }

    #[test]
    fn everyday_minor_has_no_cofactor_sign_and_uses_one_based_indices() {
        let a = matrix(&[&[1.0, 2.0, 3.0], &[0.0, 2.0, 4.0], &[2.0, 3.0, 1.0]]);
        let m = minor(a.clone(), KalkValue::from(1.0), KalkValue::from(2.0)).unwrap();
        assert_eq!(m.to_f64(), -8.0);
        assert_eq!(
            minor(
                matrix(&[&[42.0]]),
                KalkValue::from(1.0),
                KalkValue::from(1.0)
            ),
            Ok(KalkValue::from(1.0))
        );
        assert!(minor(a.clone(), KalkValue::from(0.0), KalkValue::from(1.0)).is_err());
        assert!(minor(a, KalkValue::from(1.0), KalkValue::from(4.0)).is_err());
    }

    #[test]
    fn row_reduction_and_trace() {
        let a = matrix(&[
            &[0.0, 0.0, 4.0, 10.0],
            &[0.0, 2.0, 2.0, 7.0],
            &[0.0, 1.0, 1.0, 3.5],
        ]);
        let expected = matrix(&[&[0.0, 1.0, 0.0, 1.0], &[0.0, 0.0, 1.0, 2.5], &[0.0; 4]]);
        assert_eq!(rref(a.clone()), Ok(expected.clone()));
        let KalkValue::Vector(steps) = rref_steps(a.clone()).unwrap() else {
            panic!("expected matrix snapshots");
        };
        assert_eq!(steps.first(), Some(&a));
        assert_eq!(steps.last(), Some(&expected));
        assert!(steps.len() > 2);
    }

    #[test]
    fn learner_can_replay_and_verify_arbitrary_row_operations() {
        let start = matrix(&[&[1., 2., 3.], &[4., 5., 6.], &[0., 2., 8.]]);
        let swap = vector(&[1., 1., 3., 0.]);
        let a = rowop(start, swap).unwrap();
        assert_eq!(a, matrix(&[&[0., 2., 8.], &[4., 5., 6.], &[1., 2., 3.]]));
        let scale = vector(&[2., 1., 0., 2.]);
        let b = rowop(a.clone(), scale).unwrap();
        assert_eq!(b, matrix(&[&[0., 1., 4.], &[4., 5., 6.], &[1., 2., 3.]]));
        for (factor, correct) in [(2., true), (3., false)] {
            let op = vector(&[3., 2., 1., factor]);
            let claimed = matrix(&[&[0., 1., 4.], &[4., 3., -2.], &[1., 2., 3.]]);
            let KalkValue::Vector(result) = rowverify(b.clone(), claimed, op).unwrap() else {
                panic!()
            };
            assert_eq!(result[0], KalkValue::Boolean(correct));
            assert_eq!(result[1].to_f64(), if correct { 0. } else { 4. });
        }
        assert!(rowop(b.clone(), vector(&[2., 1., 0., 0.])).is_err());
        assert!(rowop(b, vector(&[3., 1., 1., 1.])).is_err());
    }

    #[test]
    fn orthogonalization_returns_unit_columns() {
        let q =
            real_matrix(orthogonalize(matrix(&[&[2.0, 1.0], &[2.0, 3.0], &[1.0, 4.0]])).unwrap())
                .unwrap();
        let col0 = q.iter().map(|row| row[0].clone()).collect::<Vec<_>>();
        let col1 = q.iter().map(|row| row[1].clone()).collect::<Vec<_>>();
        assert!(dot(&col0, &col1).abs() < 1e-14);
        assert!((dot(&col0, &col0) - 1.0_f64).abs() < 1e-14);
        assert!((dot(&col1, &col1) - 1.0_f64).abs() < 1e-14);
        assert!(orthogonalize(matrix(&[&[1.0, 2.0], &[2.0, 4.0]])).is_err());
    }

    #[test]
    fn validates_matrix_and_handles_small_values() {
        let a = matrix(&[&[1e-200, 0.0], &[0.0, 1e200]]);
        let identity = matrix(&[&[1.0, 0.0], &[0.0, 1.0]]);
        assert_eq!(rref(a.clone()), Ok(identity.clone()));
        assert_eq!(orthogonalize(a), Ok(identity));
        assert!(rref(matrix(&[&[1.0, 2.0], &[3.0]])).is_err());
        assert_eq!(
            rref(KalkValue::Matrix(vec![vec![KalkValue::Number(
                float!(1),
                float!(1),
                None
            )]])),
            Err(KalkError::ExpectedReal)
        );
    }
    #[test]
    fn operation_trace_matches_legacy_matrix_trace() {
        let a = matrix(&[&[0.0, 3.0], &[2.0, 1.0]]);
        let KalkValue::Vector(ops) = rref_ops(a.clone()).unwrap() else {
            panic!("expected operation vector")
        };
        let KalkValue::Vector(frames) = rref_steps(a).unwrap() else {
            panic!("expected snapshots")
        };
        assert_eq!(ops.len(), frames.len());
        let mut reconstructed = real_matrix(frames[0].clone()).unwrap();
        let mut kinds = Vec::new();
        for (operation, expected) in ops.iter().zip(frames.iter()) {
            let KalkValue::Vector(fields) = operation else {
                panic!("expected operation tuple")
            };
            assert_eq!(fields.len(), 5);
            assert_eq!(&fields[4], expected);
            let code = fields[0].to_f64() as i32;
            kinds.push(code);
            let target = fields[1].to_f64() as usize;
            let source = fields[2].to_f64() as usize;
            let factor = fields[3].to_float();
            match code {
                0 => assert_eq!((target, source), (0, 0)),
                1 => reconstructed.swap(target - 1, source - 1),
                2 => {
                    for entry in &mut reconstructed[target - 1] {
                        *entry = entry.clone() / &factor;
                    }
                }
                3 => {
                    let source = reconstructed[source - 1].clone();
                    for (entry, source_entry) in reconstructed[target - 1].iter_mut().zip(source) {
                        *entry = entry.clone() - factor.clone() * source_entry;
                    }
                }
                _ => panic!("test matrix should need no tolerance cleanups"),
            }
            assert_eq!(matrix_value(&reconstructed), *expected);
        }
        assert_eq!(kinds, vec![0, 1, 2, 2, 3]);
    }

    fn info(a: KalkValue, b: KalkValue) -> Vec<KalkValue> {
        let KalkValue::Vector(fields) = linsolve_info(a, b).unwrap() else {
            panic!("expected info tuple")
        };
        assert_eq!(fields.len(), 5);
        fields
    }

    #[test]
    fn solver_distinguishes_outcomes_and_reports_conditioning() {
        let rhs = vector(&[3.0, 4.0]);
        let result = info(matrix(&[&[1.0, 0.0], &[0.0, 1.0]]), rhs.clone());
        assert_eq!(result[0].to_f64(), 1.0);
        assert_eq!(result[1], rhs.clone());
        assert_eq!(result[2].to_f64(), 0.0);
        assert_eq!(result[3], KalkValue::Boolean(false));
        let result = info(matrix(&[&[1e-14, 0.0], &[0.0, 1.0]]), rhs.clone());
        assert_eq!(result[0].to_f64(), 1.0);
        assert_eq!(result[3], KalkValue::Boolean(true));
        let result = info(matrix(&[&[1.0, 0.0], &[0.0, 0.0]]), rhs.clone());
        assert_eq!(result[0].to_f64(), 0.0);
        assert_eq!(result[1], KalkValue::Vector(vec![]));
        let result = info(matrix(&[&[1.0, 0.0], &[0.0, 0.0]]), vector(&[3.0, 0.0]));
        assert_eq!(result[0].to_f64(), 2.0);
        assert_eq!(result[2].to_f64(), 0.0);
        let invalid = linsolve_info(matrix(&[&[1.0, 0.0]]), rhs);
        assert!(invalid.is_err());
    }

    #[cfg(not(feature = "rug"))]
    #[test]
    fn solver_distinguishes_numeric_overflow_from_inconsistency() {
        let a = matrix(&[&[1e-300, 0.0], &[0.0, 1.0]]);
        let b = vector(&[1e300, 1.0]);
        assert_eq!(info(a.clone(), b.clone())[0].to_f64(), -1.0);
        assert!(linsolve(a, b).is_err());
    }

    #[test]
    fn residual_is_euclidean_and_avoids_square_overflow() {
        let a = matrix(&[&[1.0, 0.0], &[0.0, 1.0]]);
        assert_eq!(
            linresidual(a.clone(), vector(&[0.0, 0.0]), vector(&[3.0, 4.0]))
                .unwrap()
                .to_f64(),
            5.0
        );
        let large = linresidual(a, vector(&[0.0, 0.0]), vector(&[3e200, 4e200]))
            .unwrap()
            .to_f64();
        assert!((large / 5e200 - 1.0).abs() < 1e-14);
    }
}

mod advanced;
pub(crate) use advanced::{
    charpoly, cholesky, detq, eig, eigencheck, eigh, invq, leastsq, linsolve_method, linsolveq, lu,
    matcond, matnorms, pinv, qr, rrefq, sparsemv, svd, tridisolve,
};
