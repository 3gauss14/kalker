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
            row.into_iter()
                .map(|value| match value {
                    KalkValue::Number(re, im, None) if im == 0.0 && re.is_finite() => Ok(re),
                    KalkValue::Number(_, _, Some(_)) => Err(KalkError::InvalidUnit),
                    KalkValue::Number(_, im, _) if im != 0.0 => Err(KalkError::ExpectedReal),
                    _ => Err(KalkError::Expected("finite real matrix entries".into())),
                })
                .collect()
        })
        .collect()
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

fn tolerance(a: &Matrix) -> f64 {
    #[cfg(feature = "rug")]
    let epsilon = {
        let bits = a.iter().flatten().map(KalkFloat::prec).min().unwrap_or(53);
        2.0_f64.powi(1 - bits.min(1024) as i32)
    };
    #[cfg(not(feature = "rug"))]
    let epsilon = f64::EPSILON;
    8.0 * a.len().max(a[0].len()) as f64 * epsilon
}

fn magnitude_cmp(a: &KalkFloat, b: &KalkFloat) -> std::cmp::Ordering {
    a.clone()
        .abs()
        .partial_cmp(&b.clone().abs())
        .expect("validated finite matrix entry")
}

fn snapshot(a: &Matrix, trace: &mut Option<Vec<KalkValue>>) -> Result<(), KalkError> {
    if let Some(steps) = trace {
        let cells = a.len().saturating_mul(a[0].len());
        if cells.saturating_mul(steps.len() + 1) > TRACE_CELL_LIMIT {
            return Err(failure("row-operation trace too large; use rref instead"));
        }
        steps.push(matrix_value(a));
    }
    Ok(())
}

fn reduce(mut a: Matrix, trace: &mut Option<Vec<KalkValue>>) -> Result<Matrix, KalkError> {
    snapshot(&a, trace)?;
    let (rows, cols) = (a.len(), a[0].len());
    let tol = tolerance(&a);
    let thresholds = (0..cols)
        .map(|col| {
            let maximum = a
                .iter()
                .map(|row| &row[col])
                .max_by(|a, b| magnitude_cmp(a, b))
                .expect("non-empty matrix");
            maximum.clone().abs() * tol
        })
        .collect::<Vec<_>>();
    let mut pivot_row = 0;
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
                snapshot(&a, trace)?;
            }
            continue;
        }
        if best != pivot_row {
            a.swap(best, pivot_row);
            snapshot(&a, trace)?;
        }
        let pivot = a[pivot_row][col].clone();
        if pivot != 1.0 {
            for entry in &mut a[pivot_row] {
                *entry = entry.clone() / pivot.clone();
                if !entry.is_finite() {
                    return Err(failure("non-finite intermediate in row reduction"));
                }
            }
            a[pivot_row][col] = float!(1);
            snapshot(&a, trace)?;
        }
        let normalized_pivot = a[pivot_row].clone();
        for row in 0..rows {
            let factor = a[row][col].clone();
            if row == pivot_row || factor == 0.0 {
                continue;
            }
            for (entry, pivot_entry) in a[row].iter_mut().zip(&normalized_pivot) {
                *entry = entry.clone() - factor.clone() * pivot_entry.clone();
                if !entry.is_finite() {
                    return Err(failure("non-finite intermediate in row reduction"));
                }
            }
            a[row][col] = float!(0);
            snapshot(&a, trace)?;
        }
        pivot_row += 1;
    }
    // Dropped pivots are numerical zeros. Preserve small but meaningful
    // coefficients in pivot rows rather than zeroing every small number.
    let mut cleaned = false;
    for row in &mut a[pivot_row..] {
        for entry in row {
            if *entry != 0.0 {
                *entry = float!(0);
                cleaned = true;
            }
        }
    }
    if cleaned {
        snapshot(&a, trace)?;
    }
    Ok(a)
}

/// Reduced row echelon form of a finite, real, unitless matrix.
pub fn rref(x: KalkValue) -> Result<KalkValue, KalkError> {
    Ok(matrix_value(&reduce(real_matrix(x)?, &mut None)?))
}

/// The original matrix, then one snapshot per row operation or numerical
/// cleanup. The last snapshot is the result returned by rref.
pub fn rref_steps(x: KalkValue) -> Result<KalkValue, KalkError> {
    let mut trace = Some(Vec::new());
    reduce(real_matrix(x)?, &mut trace)?;
    Ok(KalkValue::Vector(trace.unwrap_or_default()))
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
    let tol = tolerance(&a);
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
        if !norm.is_finite() || norm <= initial_norm * tol {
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
}
