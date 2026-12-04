#![allow(clippy::redundant_clone)] // giving false flags
use crate::errors::KalkError;
use crate::kalk_value::KalkValue;
use crate::{as_number_or_return, float};
use lazy_static::lazy_static;
use std::collections::HashMap;
use FuncType::*;

pub(crate) mod everyday;
mod everyday_integers;
mod everyday_scalars;
mod everyday_stats;
mod everyday_vectors;
mod integer_math;
mod lambert_erf;
pub(crate) mod matrix_methods;
mod poly_beta_gamma;
mod project_algebra;
mod project_stats;
mod zeta;
mod zeta_zeros;

#[cfg(feature = "rug")]
pub mod with_rug;
#[cfg(feature = "rug")]
pub use with_rug::funcs::*;
#[cfg(feature = "rug")]
pub use with_rug::*;

#[cfg(not(feature = "rug"))]
pub mod regular;
#[cfg(not(feature = "rug"))]
pub use regular::funcs::*;
#[cfg(not(feature = "rug"))]
pub use regular::*;

use crate::ast::Expr;
use crate::interpreter;
pub use funcs::*;

// `i` is added in the symbol_table module, since for some reason it didn't work here.
pub const INIT: &str = "unit deg = (rad*180)/pi";

lazy_static! {
    pub static ref CONSTANTS: HashMap<&'static str, f64> = {
        let mut m = HashMap::new();
        m.insert("pi", std::f64::consts::PI);
        m.insert("e", std::f64::consts::E);
        m.insert("tau", std::f64::consts::TAU);
        m.insert("phi", 1.618_033_988_749_895);
        m
    };
    pub static ref UNARY_FUNCS: HashMap<&'static str, (UnaryFuncInfo, &'static str)> = {
        let mut m = HashMap::new();
        m.insert("cos", (UnaryFuncInfo(cos, Trig), ""));
        m.insert("csc", (UnaryFuncInfo(csc, Trig), ""));
        m.insert("csch", (UnaryFuncInfo(csch, Trig), ""));
        m.insert("cosh", (UnaryFuncInfo(cosh, Trig), ""));
        m.insert("cot", (UnaryFuncInfo(cot, Trig), ""));
        m.insert("coth", (UnaryFuncInfo(coth, Trig), ""));
        m.insert("sec", (UnaryFuncInfo(sec, Trig), ""));
        m.insert("sech", (UnaryFuncInfo(sech, Trig), ""));
        m.insert("sin", (UnaryFuncInfo(sin, Trig), ""));
        m.insert("sinh", (UnaryFuncInfo(sinh, Trig), ""));
        m.insert("tan", (UnaryFuncInfo(tan, Trig), ""));
        m.insert("tanh", (UnaryFuncInfo(tanh, Trig), ""));

        m.insert("acos", (UnaryFuncInfo(acos, InverseTrig), "rad"));
        m.insert("acsc", (UnaryFuncInfo(acsc, InverseTrig), "rad"));
        m.insert("acsch", (UnaryFuncInfo(acsch, InverseTrig), "rad"));
        m.insert("acosh", (UnaryFuncInfo(acosh, InverseTrig), "rad"));
        m.insert("acot", (UnaryFuncInfo(acot, InverseTrig), "rad"));
        m.insert("acoth", (UnaryFuncInfo(acoth, InverseTrig), "rad"));
        m.insert("asec", (UnaryFuncInfo(asec, InverseTrig), "rad"));
        m.insert("asech", (UnaryFuncInfo(asech, InverseTrig), "rad"));
        m.insert("asin", (UnaryFuncInfo(asin, InverseTrig), "rad"));
        m.insert("asinh", (UnaryFuncInfo(asinh, InverseTrig), "rad"));
        m.insert("atan", (UnaryFuncInfo(atan, InverseTrig), "rad"));
        m.insert("atanh", (UnaryFuncInfo(atanh, InverseTrig), "rad"));

        m.insert("abs", (UnaryFuncInfo(abs, Other), ""));
        m.insert("arg", (UnaryFuncInfo(arg, Other), ""));
        m.insert("bitcmp", (UnaryFuncInfo(bitcmp, Other), ""));
        m.insert("cbrt", (UnaryFuncInfo(cbrt, Other), ""));
        m.insert("ceil", (UnaryFuncInfo(ceil, Other), ""));
        m.insert("exp", (UnaryFuncInfo(exp, Other), ""));
        m.insert("floor", (UnaryFuncInfo(floor, Other), ""));
        m.insert("frac", (UnaryFuncInfo(frac, Other), ""));
        m.insert("gamma", (UnaryFuncInfo(gamma, Other), ""));
        m.insert("Γ", (UnaryFuncInfo(gamma, Other), ""));
        m.insert("iverson", (UnaryFuncInfo(iverson, Other), ""));
        m.insert("Im", (UnaryFuncInfo(im, Other), ""));
        m.insert("ln", (UnaryFuncInfo(ln, Other), ""));
        m.insert("length", (UnaryFuncInfo(length, Other), ""));
        m.insert("log", (UnaryFuncInfo(log, Other), ""));
        m.insert("Re", (UnaryFuncInfo(re, Other), ""));
        m.insert("round", (UnaryFuncInfo(round, Other), ""));
        m.insert("sgn", (UnaryFuncInfo(sgn, Other), ""));
        m.insert("sort", (UnaryFuncInfo(sort, Other), ""));
        m.insert("sqrt", (UnaryFuncInfo(sqrt, Other), ""));
        m.insert("√", (UnaryFuncInfo(sqrt, Other), ""));
        m.insert("transpose", (UnaryFuncInfo(transpose, Other), ""));
        m.insert("trunc", (UnaryFuncInfo(trunc, Other), ""));
        m.insert("zeta", (UnaryFuncInfo(zeta, Other), ""));
        m.insert("zetazero", (UnaryFuncInfo(zetazero, Other), ""));
        m.insert("lambertw", (UnaryFuncInfo(lambertw, Other), ""));
        m.insert("beta_dirichlet", (UnaryFuncInfo(beta_dirichlet, Other), ""));
        m.insert("loggamma", (UnaryFuncInfo(loggamma, Other), ""));
        m.insert("erf", (UnaryFuncInfo(erf, Other), ""));
        m.insert("erfc", (UnaryFuncInfo(erfc, Other), ""));
        m.insert("erfinv", (UnaryFuncInfo(erfinv, Other), ""));
        m.insert("pi_hex", (UnaryFuncInfo(pi_hex, Other), ""));
        m.insert("bernoulli", (UnaryFuncInfo(bernoulli, Other), ""));
        m.insert("partition", (UnaryFuncInfo(partition, Other), ""));
        m.insert("rref", (UnaryFuncInfo(rref, Other), ""));
        m.insert("rref_steps", (UnaryFuncInfo(rref_steps, Other), ""));
        m.insert(
            "rref_ops",
            (UnaryFuncInfo(matrix_methods::rref_ops, Other), ""),
        );
        m.insert("orthogonalize", (UnaryFuncInfo(orthogonalize, Other), ""));
        m.insert("trace", (UnaryFuncInfo(trace, Other), ""));
        m.insert("det", (UnaryFuncInfo(determinant, Other), ""));
        m.insert("determinant", (UnaryFuncInfo(determinant, Other), ""));
        m
    };
    pub static ref BINARY_FUNCS: HashMap<&'static str, (BinaryFuncInfo, &'static str)> = {
        let mut m = HashMap::new();
        m.insert("append", (BinaryFuncInfo(append, Other), ""));
        m.insert(
            "linsolve_info",
            (BinaryFuncInfo(matrix_methods::linsolve_info, Other), ""),
        );
        m.insert("bitand", (BinaryFuncInfo(bitand, Other), ""));
        m.insert("bitor", (BinaryFuncInfo(bitor, Other), ""));
        m.insert("bitxor", (BinaryFuncInfo(bitxor, Other), ""));
        m.insert("bitshift", (BinaryFuncInfo(bitshift, Other), ""));
        m.insert("hypot", (BinaryFuncInfo(hypot, Other), ""));
        m.insert("gcd", (BinaryFuncInfo(gcd, Other), ""));
        m.insert("lcm", (BinaryFuncInfo(lcm, Other), ""));
        m.insert("log", (BinaryFuncInfo(logx, Other), ""));
        m.insert("root", (BinaryFuncInfo(nth_root, Other), ""));
        m.insert("lambertw", (BinaryFuncInfo(lambertw_branch, Other), ""));
        m.insert("polylog", (BinaryFuncInfo(polylog, Other), ""));
        m.insert("nCr", (BinaryFuncInfo(ncr, Other), ""));
        m.insert("comb", (BinaryFuncInfo(ncr, Other), ""));
        m.insert("nPr", (BinaryFuncInfo(npr, Other), ""));
        m.insert("perm", (BinaryFuncInfo(npr, Other), ""));
        m
    };
    pub static ref VECTOR_FUNCS: HashMap<&'static str, VectorFuncInfo> = {
        let mut m = HashMap::new();
        m.insert("average", VectorFuncInfo(average, Other));
        m.insert("diag", VectorFuncInfo(diag, Other));
        m.insert("matrix", VectorFuncInfo(matrix, Other));
        m.insert("max", VectorFuncInfo(max, Other));
        m.insert("min", VectorFuncInfo(min, Other));
        m.insert("perms", VectorFuncInfo(perms, Other));
        m.insert("permutations", VectorFuncInfo(perms, Other));
        m.insert("prod", VectorFuncInfo(prod, Other));
        m.insert("sum", VectorFuncInfo(sum, Other));
        m
    };
}

enum FuncType {
    Trig,
    InverseTrig,
    Other,
}

pub struct UnaryFuncInfo(fn(KalkValue) -> Result<KalkValue, KalkError>, FuncType);

pub struct BinaryFuncInfo(
    fn(KalkValue, KalkValue) -> Result<KalkValue, KalkError>,
    FuncType,
);

#[allow(dead_code)]
pub struct VectorFuncInfo(fn(KalkValue) -> Result<KalkValue, KalkError>, FuncType);

impl UnaryFuncInfo {
    fn call(
        &self,
        context: &mut interpreter::Context,
        x: KalkValue,
        angle_unit: &str,
    ) -> Result<KalkValue, KalkError> {
        let func = self.0;
        match self.1 {
            FuncType::Trig => func(from_angle_unit(context, x, angle_unit)),
            FuncType::InverseTrig => Ok(to_angle_unit(context, func(x)?, angle_unit)),
            FuncType::Other => func(x),
        }
    }
}

impl BinaryFuncInfo {
    fn call(
        &self,
        context: &mut interpreter::Context,
        x: KalkValue,
        y: KalkValue,
        angle_unit: &str,
    ) -> Result<KalkValue, KalkError> {
        let func = self.0;
        match self.1 {
            FuncType::Trig => func(
                from_angle_unit(context, x, angle_unit),
                from_angle_unit(context, y, angle_unit),
            ),
            FuncType::InverseTrig => Ok(to_angle_unit(context, func(x, y)?, angle_unit)),
            FuncType::Other => func(x, y),
        }
    }
}

impl VectorFuncInfo {
    fn call(&self, x: KalkValue) -> Result<KalkValue, KalkError> {
        let func = self.0;
        func(x)
    }
}

pub fn is_prelude_func(identifier: &str) -> bool {
    identifier == "sum"
        || identifier == "Σ"
        || identifier == "∑"
        || identifier == "prod"
        || identifier == "∏"
        || identifier == "integrate"
        || identifier == "integral"
        || identifier == "∫"
        || matches!(
            identifier,
            "gaussquad"
                | "contourint"
                | "assert"
                | "linresidual"
                | "verify_precision"
                | "roots"
                | "rootcheck"
                | "integratecheck"
        )
        || crate::numerical::extensions::supports(identifier)
        || everyday::lookup(identifier).is_some()
        || UNARY_FUNCS.contains_key(identifier)
        || BINARY_FUNCS.contains_key(identifier)
        || VECTOR_FUNCS.contains_key(identifier)
}

pub fn is_vector_func(identifier: &str) -> bool {
    VECTOR_FUNCS.contains_key(identifier)
}

pub fn is_constant(identifier: &str) -> bool {
    CONSTANTS.contains_key(identifier)
}

/// Keep the public constant-name table for parser compatibility, but compute
/// the value in the active numeric backend when evaluating the constant.
pub(crate) fn constant_value(identifier: &str, precision: u32) -> Option<KalkValue> {
    #[cfg(feature = "rug")]
    {
        use rug::{float::Constant, Float};
        let precision = precision.max(2);
        let value = match identifier {
            "pi" => Float::with_val(precision, Constant::Pi),
            "tau" => Float::with_val(precision, Constant::Pi) * 2,
            "e" => Float::with_val(precision, 1).exp(),
            "phi" => (Float::with_val(precision, 5).sqrt() + 1) / 2,
            _ => return None,
        };
        Some(KalkValue::Number(
            value,
            Float::with_val(precision, 0),
            None,
        ))
    }
    #[cfg(not(feature = "rug"))]
    {
        let _ = precision;
        CONSTANTS.get(identifier).copied().map(KalkValue::from)
    }
}

/// Validate arguments to the signed 32-bit bitwise operators consistently.
fn bit_integer(value: KalkValue) -> Result<i32, KalkError> {
    let (real, im, unit) = as_number_or_return!(value);
    if im != 0.0 {
        return Err(KalkError::ExpectedReal);
    }
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !real.is_finite()
        || real < f64::from(i32::MIN)
        || real > f64::from(i32::MAX)
        || real.clone().fract() != 0.0
    {
        return Err(KalkError::Expected("a signed 32-bit integer".into()));
    }
    Ok(crate::primitive!(real) as i32)
}

fn gamma_argument(
    value: KalkValue,
    shift: bool,
) -> Result<crate::kalk_value::KalkFloat, KalkError> {
    let (real, imaginary, unit) = as_number_or_return!(value);
    if imaginary != 0.0 {
        return Err(KalkError::ExpectedReal);
    }
    if unit.is_some() {
        return Err(KalkError::InvalidUnit);
    }
    if !real.is_finite() {
        return Err(KalkError::Expected("a finite real argument".into()));
    }
    if real <= (if shift { -1.0 } else { 0.0 }) && real.clone().fract() == 0.0 {
        return Err(KalkError::EvaluationError(
            "gamma has a pole at this argument".into(),
        ));
    }
    Ok(real)
}

pub fn call_unary_func(
    context: &mut interpreter::Context,
    name: &str,
    x: KalkValue,
    angle_unit: &str,
) -> Option<(Result<KalkValue, KalkError>, String)> {
    if let Some((func_info, func_unit)) = UNARY_FUNCS.get(name) {
        Some((
            func_info.call(context, x, angle_unit),
            func_unit.to_string(),
        ))
    } else {
        None
    }
}

pub fn call_binary_func(
    context: &mut interpreter::Context,
    name: &str,
    x: KalkValue,
    y: KalkValue,
    angle_unit: &str,
) -> Option<(Result<KalkValue, KalkError>, String)> {
    if let Some((func_info, func_unit)) = BINARY_FUNCS.get(name) {
        Some((
            func_info.call(context, x, y, angle_unit),
            func_unit.to_string(),
        ))
    } else {
        None
    }
}

pub fn call_vector_func(name: &str, x: KalkValue) -> Option<Result<KalkValue, KalkError>> {
    VECTOR_FUNCS.get(name).map(|func_info| func_info.call(x))
}

fn to_angle_unit(context: &mut interpreter::Context, x: KalkValue, angle_unit: &str) -> KalkValue {
    match angle_unit {
        "rad" => x,
        _ => interpreter::convert_unit(
            context,
            &Expr::Literal(x.to_float()),
            Some(&String::from("rad")),
            Some(&angle_unit.to_string()),
        )
        .unwrap(),
    }
}

fn from_angle_unit(
    context: &mut interpreter::Context,
    x: KalkValue,
    angle_unit: &str,
) -> KalkValue {
    match angle_unit {
        "rad" => x,
        _ => interpreter::convert_unit(
            context,
            &Expr::Literal(x.to_float()),
            Some(&angle_unit.to_string()),
            Some(&String::from("rad")),
        )
        .unwrap(),
    }
}

pub mod funcs {
    use std::cmp::Ordering;

    pub use super::integer_math::{bernoulli, partition, pi_hex};
    pub use super::lambert_erf::{erf, erfc, erfinv, lambertw, lambertw_branch};
    pub use super::matrix_methods::{orthogonalize, rref, rref_steps};
    pub use super::poly_beta_gamma::{beta_dirichlet, loggamma, polylog};
    pub use super::zeta::zeta;
    pub use super::zeta_zeros::zetazero;

    #[cfg(not(feature = "rug"))]
    pub use super::regular::funcs::*;
    #[cfg(feature = "rug")]
    pub use super::with_rug::funcs::*;
    use crate::{
        as_number_or_return, as_vector_or_return, errors::KalkError, float, kalk_value::KalkValue,
    };

    pub fn bitcmp(x: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(KalkValue::from(!super::bit_integer(x)?))
    }

    pub fn bitand(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(KalkValue::from(
            super::bit_integer(x)? & super::bit_integer(y)?,
        ))
    }

    pub fn bitor(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(KalkValue::from(
            super::bit_integer(x)? | super::bit_integer(y)?,
        ))
    }

    pub fn bitxor(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(KalkValue::from(
            super::bit_integer(x)? ^ super::bit_integer(y)?,
        ))
    }

    pub fn bitshift(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        let x = super::bit_integer(x)?;
        let shift = super::bit_integer(y)?;
        if !(-31..=31).contains(&shift) {
            return Err(KalkError::Expected(
                "a shift count between -31 and 31".into(),
            ));
        }
        Ok(KalkValue::from(if shift < 0 {
            x >> shift.unsigned_abs()
        } else {
            x << shift
        }))
    }

    pub fn abs(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);
        #[cfg(not(feature = "rug"))]
        let magnitude = real.hypot(imaginary);
        #[cfg(feature = "rug")]
        let magnitude = real.hypot(&imaginary);
        Ok(KalkValue::Number(magnitude, float!(0), unit))
    }

    pub fn acos(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || !(-1f64..=1f64).contains(&real) {
            // -i * ln(i * sqrt(1 - z²) + z)
            let root =
                sqrt(KalkValue::from(1f64).sub_without_unit(&x.clone().mul_without_unit(&x)?)?)?;
            let iroot = multiply_with_i(root)?;
            let ln = ln(iroot.add_without_unit(&x)?)?;
            let (ln_real, ln_imaginary, ln_unit) = as_number_or_return!(ln);
            // -iz = -i(a + bi) = b - ai
            Ok(KalkValue::Number(ln_imaginary, -ln_real, ln_unit))
        } else {
            Ok(KalkValue::Number(real.acos(), float!(0), unit))
        }
    }

    pub fn acosh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real < 1f64 {
            let sqrt1 = sqrt(KalkValue::Number(
                real.clone() + 1f64,
                imaginary.clone(),
                unit.clone(),
            ))?;
            let sqrt2 = sqrt(KalkValue::Number(real - 1f64, imaginary, unit))?;

            ln(x.add_without_unit(&sqrt1.mul_without_unit(&sqrt2)?)?)
        } else {
            Ok(KalkValue::Number(real.acosh(), float!(0), unit))
        }
    }

    pub fn acot(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() {
            // atan(1/z)
            atan(KalkValue::from(1f64).div_without_unit(&x)?)
        } else {
            Ok(KalkValue::Number((1f64 / real).atan(), float!(0), unit))
        }
    }

    pub fn acoth(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real <= 1f64 || real >= -1f64 {
            // 1 / z
            let (inv_real, inv_imaginary, inv_unit) =
                as_number_or_return!(KalkValue::from(1f64).div_without_unit(&x)?);
            let ln1 = ln(KalkValue::Number(
                1f64 + inv_real.clone(),
                inv_imaginary.clone(),
                inv_unit.clone(),
            ))?;
            let ln2 = ln(KalkValue::Number(1f64 - inv_real, -inv_imaginary, inv_unit))?;

            ln1.sub_without_unit(&ln2)?
                .div_without_unit(&KalkValue::from(2f64))
        } else {
            Ok(KalkValue::Number((1f64 / real).atanh(), float!(0), unit))
        }
    }

    pub fn acsc(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real < 1f64 || real > -1f64 {
            // asin(1/z)
            asin(KalkValue::from(1f64).div_without_unit(&x)?)
        } else {
            Ok(KalkValue::Number((1f64 / real).asin(), float!(0), unit))
        }
    }

    pub fn acsch(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real == 0f64 {
            let (inv_x2_real, inv_x2_imaginary, inv_x2_unit) = as_number_or_return!(
                KalkValue::from(1f64).div_without_unit(&x.clone().mul_without_unit(&x)?)?
            );
            let sqrt = sqrt(KalkValue::Number(
                1f64 + inv_x2_real,
                inv_x2_imaginary,
                inv_x2_unit,
            ))?;
            let inv_x = KalkValue::from(1f64).div_without_unit(&x)?;

            ln(sqrt.add_without_unit(&inv_x)?)
        } else {
            Ok(KalkValue::Number((1f64 / real).asinh(), float!(0), unit))
        }
    }

    pub fn asec(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real < 1f64 || real > -1f64 {
            // acos(1/z)
            acos(KalkValue::from(1f64).div_without_unit(&x)?)
        } else {
            Ok(KalkValue::Number((1f64 / real).acos(), float!(0), unit))
        }
    }

    pub fn asech(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real <= 0f64 || real > 1f64 {
            // 1/z
            let inv = KalkValue::from(1f64).div_without_unit(&x)?;
            let (inv_real, inv_imaginary, inv_unit) = as_number_or_return!(inv.clone());
            // sqrt(1/z - 1)
            let sqrt1 = sqrt(KalkValue::Number(
                inv_real.clone() - 1f64,
                inv_imaginary.clone(),
                inv_unit.clone(),
            ))?;
            // sqrt(1/z + 1)
            let sqrt2 = sqrt(KalkValue::Number(inv_real + 1f64, inv_imaginary, inv_unit))?;

            // ln(1/z + sqrt(1/z - 1) * sqrt(1/z + 1))
            ln(sqrt1.mul_without_unit(&sqrt2)?.add_without_unit(&inv)?)
        } else {
            Ok(KalkValue::Number((1f64 / real).acosh(), float!(0), unit))
        }
    }

    pub fn asin(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || !(-1f64..=1f64).contains(&real) {
            // i * ln(sqrt(1 - z²) - iz)
            let root =
                sqrt(KalkValue::from(1f64).sub_without_unit(&x.clone().mul_without_unit(&x)?)?)?;
            let iz = multiply_with_i(x)?;
            let ln = ln(root.sub_without_unit(&iz)?)?;
            multiply_with_i(ln)
        } else {
            Ok(KalkValue::Number(real.asin(), float!(0), unit))
        }
    }

    pub fn asinh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() {
            let (x2_real, x2_imaginary, x2_unit) =
                as_number_or_return!(x.clone().mul_without_unit(&x)?);
            let sqrt = sqrt(KalkValue::Number(x2_real + 1f64, x2_imaginary, x2_unit))?;

            ln(x.add_without_unit(&sqrt)?)
        } else {
            Ok(KalkValue::Number(real.asinh(), float!(0), unit))
        }
    }

    pub fn atan(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() {
            let mul_i = multiply_with_i(x)?;
            let (iz_real, iz_imaginary, iz_unit) = as_number_or_return!(mul_i);

            // 1 - iz
            let neg = KalkValue::Number(
                1f64 - iz_real.clone(),
                -iz_imaginary.clone(),
                iz_unit.clone(),
            );

            // 1 + iz
            let pos = KalkValue::Number(1f64 + iz_real, iz_imaginary, iz_unit);

            // ln(1 - iz) - ln(1 + iz)
            let ln = ln(neg)?.sub_without_unit(&ln(pos)?)?;

            multiply_with_i(ln)?.div_without_unit(&KalkValue::from(2f64))
        } else {
            Ok(KalkValue::Number(real.atan(), float!(0), unit))
        }
    }

    pub fn atanh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let has_imaginary = x.has_imaginary();
        let (real, imaginary, unit) = as_number_or_return!(x);
        if has_imaginary || real >= 1f64 || real <= -1f64 {
            // 1/2 * log(z + 1) - 1/2 * log(-z + 1)
            let log1 = ln(KalkValue::Number(
                1f64 + real.clone(),
                imaginary.clone(),
                unit.clone(),
            ))?;
            let log2 = ln(KalkValue::Number(1f64 - real, -imaginary, unit))?;

            log1.sub_without_unit(&log2)?
                .div_without_unit(&KalkValue::from(2f64))
        } else {
            Ok(KalkValue::Number(real.atanh(), float!(0), unit))
        }
    }

    pub fn average(x: KalkValue) -> Result<KalkValue, KalkError> {
        let values = as_vector_or_return!(x);
        let count = values.len() as i64;
        let mut sum_real = float!(0);
        let mut sum_imaginary = float!(0);
        for value in values {
            let (real, imaginary, _) = as_number_or_return!(value);
            sum_real += real;
            sum_imaginary += imaginary;
        }

        KalkValue::Number(sum_real, sum_imaginary, None).div_without_unit(&KalkValue::from(count))
    }

    pub fn cbrt(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(real.cbrt(), float!(0), unit))
    }

    pub fn ceil(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(real.ceil(), imaginary.ceil(), unit))
    }

    pub fn cos(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);

        Ok(KalkValue::Number(
            real.clone().cos() * imaginary.clone().cosh(),
            -real.sin() * imaginary.sinh(),
            None,
        ))
    }

    pub fn cosh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);

        Ok(KalkValue::Number(
            real.clone().cosh() * imaginary.clone().cos(),
            real.sinh() * imaginary.sin(),
            None,
        ))
    }

    pub fn csc(x: KalkValue) -> Result<KalkValue, KalkError> {
        KalkValue::from(1f64).div_without_unit(&sin(x)?)
    }

    pub fn csch(x: KalkValue) -> Result<KalkValue, KalkError> {
        KalkValue::from(1f64).div_without_unit(&sinh(x)?)
    }

    pub fn cot(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);

        if imaginary == 0f64 {
            return Ok(KalkValue::Number(float!(1) / real.tan(), float!(0), None));
        }

        let sin = real.clone().sin();
        let cos = real.cos();
        let abs_imaginary = imaginary.clone().abs();
        if abs_imaginary <= 1f64 {
            // cos(x + iy) / sin(x + iy) has denominator sin²(x) + sinh²(y).
            // Normalize first so neither square underflows near the poles.
            let sinh = imaginary.sinh();
            let abs_sin = sin.clone().abs();
            let scale = if abs_sin > sinh.clone().abs() {
                abs_sin
            } else {
                sinh.clone().abs()
            };
            let u = sin / scale.clone();
            let v = sinh / scale.clone();
            let sum_squares = u.clone() * u.clone() + v.clone() * v.clone();
            let cosh = abs_imaginary.cosh();
            return Ok(KalkValue::Number(
                (u * cos / sum_squares.clone()) / scale.clone(),
                (-v * cosh / sum_squares) / scale,
                None,
            ));
        }

        // Divide numerator and denominator by exp(2|y|) before evaluating.
        let t = (abs_imaginary * -2f64).exp();
        let one_minus_t = float!(1) - t.clone();
        let denominator =
            one_minus_t.clone() * one_minus_t + t.clone() * 4f64 * sin.clone() * sin.clone();
        let sign = if imaginary < 0f64 { 1f64 } else { -1f64 };
        Ok(KalkValue::Number(
            t.clone() * 4f64 * sin * cos / denominator.clone(),
            (float!(1) - t.clone() * t) * sign / denominator,
            None,
        ))
    }

    pub fn coth(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);
        let a = real * 2f64;
        let b = imaginary * 2f64;
        Ok(KalkValue::Number(
            -a.clone().sinh() / (b.clone().cos() - a.clone().cosh()),
            b.clone().sin() / (b.cos() - a.cosh()),
            None,
        ))
    }

    pub fn diag(x: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Vector(values) = x {
            let mut result = vec![vec![KalkValue::from(0f64); values.len()]; values.len()];
            for (i, value) in values.iter().enumerate() {
                result[i][i] = value.clone();
            }

            Ok(KalkValue::Matrix(result))
        } else {
            Err(KalkError::UnexpectedType(
                x.get_type_name(),
                vec![String::from("vector")],
            ))
        }
    }

    pub fn exp(x: KalkValue) -> Result<KalkValue, KalkError> {
        let has_imaginary = x.has_imaginary();
        let (real, imaginary, unit) = as_number_or_return!(x);
        if has_imaginary {
            // e^a*cos(b) + ie^a*sin(b)
            let exp_a = real.exp();
            let b = imaginary;
            Ok(KalkValue::Number(
                exp_a.clone() * b.clone().cos(),
                exp_a * b.sin(),
                unit,
            ))
        } else {
            Ok(KalkValue::Number(real.exp(), float!(0), unit))
        }
    }

    pub fn floor(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(real.floor(), imaginary.floor(), unit))
    }

    pub fn frac(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(real.fract(), imaginary.fract(), unit))
    }

    type Gaussian = (i128, i128);

    fn gaussian(value: KalkValue) -> Result<Gaussian, KalkError> {
        let (re, im, unit) = as_number_or_return!(value);
        const LIMIT: f64 = 9_007_199_254_740_991.0;
        if unit.is_some() {
            return Err(KalkError::InvalidUnit);
        }
        for part in [&re, &im] {
            if !part.is_finite()
                || part < &-LIMIT
                || part > &LIMIT
                || (*part).clone().fract() != 0.0
            {
                return Err(KalkError::Expected(
                    "a Gaussian integer with components of magnitude <= 2^53 - 1".into(),
                ));
            }
        }
        Ok((crate::primitive!(re) as i128, crate::primitive!(im) as i128))
    }

    fn canonical_gaussian((mut re, mut im): Gaussian) -> Gaussian {
        if re == 0 && im == 0 {
            return (0, 0);
        }
        // Choose the unique associate with positive real and nonnegative
        // imaginary part.
        while re <= 0 || im < 0 {
            (re, im) = (-im, re);
        }
        (re, im)
    }

    fn gaussian_gcd(mut a: Gaussian, mut b: Gaussian) -> Gaussian {
        fn nearest(mut numerator: i128, denominator: i128) -> i128 {
            let sign = numerator.signum();
            numerator = numerator.abs();
            (numerator / denominator + i128::from(2 * (numerator % denominator) >= denominator))
                * sign
        }
        while b != (0, 0) {
            let norm = b.0 * b.0 + b.1 * b.1;
            let qr = nearest(a.0 * b.0 + a.1 * b.1, norm);
            let qi = nearest(a.1 * b.0 - a.0 * b.1, norm);
            let remainder = (a.0 - (b.0 * qr - b.1 * qi), a.1 - (b.0 * qi + b.1 * qr));
            (a, b) = (b, remainder);
        }
        canonical_gaussian(a)
    }

    fn gaussian_value((re, im): Gaussian) -> Result<KalkValue, KalkError> {
        #[cfg(not(feature = "rug"))]
        if re.abs() >= (1_i128 << 53) || im.abs() >= (1_i128 << 53) {
            return Err(KalkError::EvaluationError(
                "Gaussian integer exceeds the exact binary64 range".into(),
            ));
        }
        Ok(KalkValue::Number(float!(re), float!(im), None))
    }

    pub fn gcd(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        gaussian_value(gaussian_gcd(gaussian(x)?, gaussian(y)?))
    }

    pub fn im(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (_, imaginary, unit) = as_number_or_return!(x);

        Ok(KalkValue::Number(imaginary, float!(0), unit))
    }

    pub fn iverson(x: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(KalkValue::from(
            if let KalkValue::Boolean(boolean_value) = x {
                i32::from(boolean_value)
            } else {
                1
            },
        ))
    }

    pub fn append(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Vector(items) = x {
            let mut new_items = items.clone();
            new_items.push(y);

            Ok(KalkValue::Vector(new_items))
        } else {
            Err(KalkError::Expected(String::from("Vector")))
        }
    }

    pub fn lcm(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        let a = gaussian(x)?;
        let b = gaussian(y)?;
        if a == (0, 0) || b == (0, 0) {
            return gaussian_value((0, 0));
        }

        let g = gaussian_gcd(a, b);
        let norm = g.0 * g.0 + g.1 * g.1;
        let qr = (a.0 * g.0 + a.1 * g.1) / norm;
        let qi = (a.1 * g.0 - a.0 * g.1) / norm;
        gaussian_value(canonical_gaussian((
            qr * b.0 - qi * b.1,
            qr * b.1 + qi * b.0,
        )))
    }

    pub fn log(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real < 0f64 {
            // ln(z) / ln(10)
            ln(x)?.div_without_unit(&KalkValue::from(10f64.ln()))
        } else {
            Ok(KalkValue::Number(real.log10(), float!(0), unit))
        }
    }

    pub fn logx(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        let (real_rhs, _, _) = as_number_or_return!(y.clone());
        if x.has_imaginary() || y.has_imaginary() || real < 0f64 || real_rhs < 0f64 {
            // ln(z) / ln(n)
            ln(x)?.div_without_unit(&ln(y)?)
        } else {
            Ok(KalkValue::Number(
                real.log10() / real_rhs.log10(),
                float!(0),
                unit,
            ))
        }
    }

    pub fn ln(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() || real < 0f64 {
            let r = abs(x.clone())?;
            // ln|z| + i * arg z
            ln(r)?.add_without_unit(&multiply_with_i(arg(x)?)?)
        } else {
            Ok(KalkValue::Number(real.ln(), float!(0), unit))
        }
    }

    pub fn length(x: KalkValue) -> Result<KalkValue, KalkError> {
        Ok(match x {
            KalkValue::Vector(values) => KalkValue::from(values.len() as f64),
            KalkValue::Matrix(rows) => KalkValue::from(rows.len() as f64),
            _ => KalkValue::from(0f64),
        })
    }

    pub fn matrix(x: KalkValue) -> Result<KalkValue, KalkError> {
        let rows = as_vector_or_return!(x);
        let column_width =
            if let KalkValue::Vector(first_vec) = rows.first().unwrap_or(&KalkValue::nan()) {
                first_vec.len()
            } else {
                0
            };

        let mut columns = Vec::new();
        for value in rows {
            let column = as_vector_or_return!(value);
            if column.len() != column_width {
                return Err(KalkError::InconsistentColumnWidths);
            }

            columns.push(column);
        }

        Ok(KalkValue::Matrix(columns))
    }

    pub fn max(x: KalkValue) -> Result<KalkValue, KalkError> {
        let values = as_vector_or_return!(x);
        let mut max = &values[0];
        for value in &values {
            if let KalkValue::Boolean(greater) = value.greater_than_without_unit(max)? {
                if greater {
                    max = value;
                }
            }
        }

        Ok(max.clone())
    }

    pub fn min(x: KalkValue) -> Result<KalkValue, KalkError> {
        let values = as_vector_or_return!(x);
        let mut min = &values[0];
        for value in &values {
            if let KalkValue::Boolean(less) = value.less_than_without_unit(min)? {
                if less {
                    min = value;
                }
            }
        }

        Ok(min.clone())
    }

    pub fn nth_root(x: KalkValue, n: KalkValue) -> Result<KalkValue, KalkError> {
        let (re, im, _) = as_number_or_return!(n.clone());
        if re == 0.0 && im == 0.0 {
            return Err(KalkError::EvaluationError(
                "the root index must not be zero".into(),
            ));
        }
        x.pow_without_unit(&KalkValue::from(1f64).div_without_unit(&n)?)
    }

    pub fn perms(x: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Vector(values) = sort(x)? {
            let mut result: Vec<Vec<KalkValue>> = vec![values];

            // Permutations in lexographic order: https://www.baeldung.com/cs/array-generate-all-permutations
            loop {
                let prev_values = result.last().unwrap();
                let mut i = prev_values.len() - 1;
                for _ in (1..prev_values.len()).rev() {
                    if let (KalkValue::Number(real, _, _), KalkValue::Number(real_2, _, _)) =
                        (&prev_values[i - 1], &prev_values[i])
                    {
                        if real >= real_2 {
                            i -= 1;
                        } else {
                            break;
                        }

                        // Needs to be checked inside the loop as well
                        // since the counter is of type usize, which
                        // can't be negative.
                        if i == 0 {
                            return Ok(KalkValue::Matrix(result));
                        }
                    }
                }

                if i == 0 {
                    return Ok(KalkValue::Matrix(result));
                }

                let pivot = if let KalkValue::Number(real, _, _) = &prev_values[i - 1] {
                    real
                } else {
                    return Err(KalkError::UnexpectedType(
                        prev_values[i - 1].get_type_name(),
                        vec![String::from("number")],
                    ));
                };

                let mut j = prev_values.len() - 1;
                while let KalkValue::Number(real, _, _) = &prev_values[j] {
                    if real <= pivot {
                        j -= 1;
                    } else {
                        break;
                    }
                }

                let mut new_values = prev_values.clone();
                new_values.swap(i - 1, j);

                // Reverse the part after new_values[i]
                i += 1;
                j = new_values.len();
                while i < j {
                    new_values.swap(i - 1, j - 1);
                    i += 1;
                    j -= 1;
                }

                result.push(new_values);
            }
        } else {
            Err(KalkError::UnexpectedType(
                String::from("unknown"),
                vec![String::from("vector")],
            ))
        }
    }

    pub fn prod(x: KalkValue) -> Result<KalkValue, KalkError> {
        let values = as_vector_or_return!(x);
        let mut prod = KalkValue::from(1f64);
        for value in values {
            prod = prod.mul_without_unit(&value)?;
        }

        Ok(prod)
    }

    pub fn re(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, _, unit) = as_number_or_return!(x);
        Ok(KalkValue::Number(real, float!(0), unit))
    }

    pub fn round(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);
        Ok(KalkValue::Number(real.round(), imaginary.round(), unit))
    }

    pub fn sec(x: KalkValue) -> Result<KalkValue, KalkError> {
        KalkValue::from(1f64).div_without_unit(&cos(x)?)
    }

    pub fn sech(x: KalkValue) -> Result<KalkValue, KalkError> {
        KalkValue::from(1f64).div_without_unit(&cosh(x)?)
    }

    pub fn sin(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);
        Ok(KalkValue::Number(
            real.clone().sin() * imaginary.clone().cosh(),
            real.cos() * imaginary.sinh(),
            None,
        ))
    }

    pub fn sinh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, _) = as_number_or_return!(x);
        Ok(KalkValue::Number(
            real.clone().sinh() * imaginary.clone().cos(),
            real.cosh() * imaginary.sin(),
            None,
        ))
    }

    pub fn sgn(x: KalkValue) -> Result<KalkValue, KalkError> {
        if x.has_imaginary() {
            x.clone().div_without_unit(&abs(x)?)
        } else {
            let (real, _, unit) = as_number_or_return!(x);
            if real == 0f64 {
                Ok(KalkValue::Number(float!(0), float!(0), unit))
            } else {
                Ok(KalkValue::Number(real.signum(), float!(0), unit))
            }
        }
    }

    pub fn sort(x: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Vector(mut values) = x {
            values.sort_by(|a, b| {
                if let KalkValue::Boolean(true) =
                    a.eq_without_unit(b).unwrap_or_else(|_| KalkValue::nan())
                {
                    Ordering::Equal
                } else if let KalkValue::Boolean(true) = a
                    .greater_than_without_unit(b)
                    .unwrap_or_else(|_| KalkValue::nan())
                {
                    Ordering::Greater
                } else {
                    Ordering::Less
                }
            });

            Ok(KalkValue::Vector(values))
        } else {
            Err(KalkError::UnexpectedType(
                x.get_type_name(),
                vec![String::from("vector")],
            ))
        }
    }

    pub fn sqrt(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x.clone());
        if x.has_imaginary() {
            let abs = abs(x)?;
            let (abs_real, _, abs_unit) = as_number_or_return!(abs);
            let r = abs_real;
            let a = real;
            let b = imaginary;

            // sqrt((|z| + a) / 2) + i * (b / |b|) * sqrt((|z| - a) / 2)
            Ok(KalkValue::Number(
                ((r.clone() + a.clone()) / 2f64).sqrt(),
                (b.clone() / b.abs()) * ((r - a) / 2f64).sqrt(),
                abs_unit,
            ))
        } else if real < 0f64 {
            Ok(KalkValue::Number(float!(0), real.abs().sqrt(), unit))
        } else {
            Ok(KalkValue::Number(real.sqrt(), float!(0), unit))
        }
    }

    pub fn sum(x: KalkValue) -> Result<KalkValue, KalkError> {
        let values = as_vector_or_return!(x);
        let mut sum = KalkValue::from(0f64);
        for value in values {
            sum = sum.add_without_unit(&value)?;
        }

        Ok(sum)
    }

    pub fn tan(x: KalkValue) -> Result<KalkValue, KalkError> {
        let has_imaginary = x.has_imaginary();
        let (real, imaginary, _) = as_number_or_return!(x);
        if has_imaginary {
            let a = real * 2f64;
            let b = imaginary * 2f64;
            Ok(KalkValue::Number(
                a.clone().sin() / (a.clone().cos() + b.clone().cosh()),
                b.clone().sinh() / (a.cos() + b.cosh()),
                None,
            ))
        } else {
            Ok(KalkValue::Number(real.tan(), float!(0), None))
        }
    }

    pub fn tanh(x: KalkValue) -> Result<KalkValue, KalkError> {
        let has_imaginary = x.has_imaginary();
        let (real, imaginary, _) = as_number_or_return!(x);
        if has_imaginary {
            let a = real * 2f64;
            let b = imaginary * 2f64;
            Ok(KalkValue::Number(
                a.clone().sinh() / (a.clone().cosh() + b.clone().cos()),
                b.clone().sin() / (a.cosh() + b.cos()),
                None,
            ))
        } else {
            Ok(KalkValue::Number(real.tanh(), float!(0), None))
        }
    }

    #[allow(clippy::needless_range_loop)]
    pub fn transpose(x: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Matrix(rows) = x {
            let original_row_count = rows.len();
            let original_column_count = rows.first().unwrap().len();
            let mut result =
                vec![vec![KalkValue::from(0f64); original_row_count]; original_column_count];
            for i in 0..original_row_count {
                for j in 0..original_column_count {
                    result[j][i] = rows[i][j].clone();
                }
            }

            Ok(KalkValue::Matrix(result))
        } else {
            Err(KalkError::UnexpectedType(
                x.get_type_name(),
                vec![String::from("matrix")],
            ))
        }
    }

    pub fn trace(x: KalkValue) -> Result<KalkValue, KalkError> {
        if let KalkValue::Matrix(rows) = x {
            if rows.len() != rows.first().unwrap().len() {
                Err(KalkError::IncompatibleVectorsMatrixes)
            } else {
                let mut sum = KalkValue::Number(float!(0), float!(0), None);
                for i in 0..rows.len() {
                    sum = sum.add_without_unit(&rows[i][i])?;
                }
                Ok(sum)
            }
        } else {
            Err(KalkError::UnexpectedType(
                x.get_type_name(),
                vec![String::from("matrix")],
            ))
        }
    }

    // Use fraction-free elimination where small integral inputs allow exact
    // products in i128. Overflow hands control back to the numeric backend.
    fn integral_determinant(a: &[Vec<KalkValue>]) -> Option<i128> {
        let n = a.len();
        let mut m = Vec::with_capacity(n);
        for row in a {
            let mut numbers = Vec::with_capacity(n);
            for entry in row {
                match entry {
                    KalkValue::Number(re, im, None)
                        if *im == 0f64
                            && *re == re.clone().trunc()
                            && re.clone().abs() <= 9_007_199_254_740_991f64 =>
                    {
                        numbers.push(crate::primitive!(re.clone()) as i128);
                    }
                    _ => return None,
                }
            }
            m.push(numbers);
        }

        let mut sign = 1i128;
        let mut previous = 1i128;
        for col in 0..n - 1 {
            let Some(pivot_row) = (col..n).find(|&row| m[row][col] != 0) else {
                return Some(0);
            };
            if pivot_row != col {
                m.swap(pivot_row, col);
                sign = -sign;
            }

            let pivot = m[col][col];
            for row in col + 1..n {
                for j in col + 1..n {
                    let product = m[row][j].checked_mul(pivot)?;
                    let cross_product = m[row][col].checked_mul(m[col][j])?;
                    let numerator = product.checked_sub(cross_product)?;
                    m[row][j] = numerator.checked_div(previous)?;
                }
                m[row][col] = 0;
            }
            previous = pivot;
        }
        m[n - 1][n - 1].checked_mul(sign)
    }

    pub fn determinant(x: KalkValue) -> Result<KalkValue, KalkError> {
        let mut a = match x {
            KalkValue::Matrix(rows) => rows,
            other => {
                return Err(KalkError::UnexpectedType(
                    other.get_type_name(),
                    vec!["matrix".into()],
                ))
            }
        };
        let n = a.len();
        if n == 0 || a.iter().any(|row| row.len() != n) {
            return Err(KalkError::Expected("a nonempty square matrix".into()));
        }
        for entry in a.iter().flatten() {
            match entry {
                KalkValue::Number(re, im, None) if re.is_finite() && im.is_finite() => (),
                KalkValue::Number(_, _, Some(_)) => return Err(KalkError::InvalidUnit),
                _ => return Err(KalkError::Expected("finite numeric matrix entries".into())),
            }
        }
        if let Some(exact) = integral_determinant(&a) {
            return Ok(KalkValue::Number(float!(exact), float!(0), None));
        }
        let mut result = KalkValue::from(1.0);
        let mut negative = false;
        // Partial-pivoted elimination takes cubic work and supports complex entries.
        for col in 0..n {
            let mut pivot_row = col;
            let mut magnitude = abs(a[col][col].clone())?.to_float();
            for row in (col + 1)..n {
                let candidate = abs(a[row][col].clone())?.to_float();
                if candidate > magnitude {
                    pivot_row = row;
                    magnitude = candidate;
                }
            }
            if magnitude == 0.0 {
                return Ok(KalkValue::from(0.0));
            }
            if pivot_row != col {
                a.swap(pivot_row, col);
                negative = !negative;
            }

            let pivot = a[col][col].clone();
            result = result.mul_without_unit(&pivot)?;
            for row in (col + 1)..n {
                let factor = a[row][col].clone().div_without_unit(&pivot)?;
                for j in (col + 1)..n {
                    let updated = a[row][j]
                        .clone()
                        .sub_without_unit(&a[col][j].clone().mul_without_unit(&factor)?)?;
                    a[row][j] = updated;
                }
            }
        }
        if negative {
            KalkValue::from(-1.0).mul_without_unit(&result)
        } else {
            Ok(result)
        }
    }

    pub fn trunc(x: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(x);
        Ok(KalkValue::Number(real.trunc(), imaginary.trunc(), unit))
    }

    fn combination_argument(x: KalkValue) -> Result<u64, KalkError> {
        let (re, im, unit) = as_number_or_return!(x);
        if im != 0.0 {
            return Err(KalkError::ExpectedReal);
        }
        if unit.is_some() {
            return Err(KalkError::InvalidUnit);
        }
        if !re.is_finite() || re < 0.0 || re > 9_007_199_254_740_991.0 || re.clone().fract() != 0.0
        {
            return Err(KalkError::Expected(
                "a nonnegative integer <= 2^53 - 1".into(),
            ));
        }
        Ok(crate::primitive!(re) as u64)
    }

    fn discrete_arrangements(
        x: KalkValue,
        y: KalkValue,
        combinations: bool,
    ) -> Result<KalkValue, KalkError> {
        let (n, k) = (combination_argument(x)?, combination_argument(y)?);
        if k > n {
            return Err(KalkError::Expected(
                "a selection size no greater than the population".into(),
            ));
        }
        let k = if combinations { k.min(n - k) } else { k };
        if k > 1_000_000 {
            return Err(KalkError::Expected(
                "at most 1,000,000 multiplicative factors".into(),
            ));
        }

        let mut exact = Some(1_u128);
        let mut result = float!(1);
        for i in 1..=k {
            let term = n - k + i;
            if let Some(integer) = exact {
                exact = integer.checked_mul(u128::from(term)).map(|product| {
                    if combinations {
                        product / u128::from(i)
                    } else {
                        product
                    }
                });
                if exact.is_some() {
                    continue;
                }
                result = float!(integer);
            }
            result *= if combinations {
                float!(term) / float!(i)
            } else {
                float!(term)
            };
            if !result.is_finite() {
                return Err(KalkError::EvaluationError(
                    "combinatorial result is outside the numeric range".into(),
                ));
            }
        }
        let result = exact.map_or_else(|| result.round(), |integer| float!(integer));
        Ok(KalkValue::Number(result, float!(0), None))
    }

    pub fn ncr(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        discrete_arrangements(x, y, true)
    }

    pub fn npr(x: KalkValue, y: KalkValue) -> Result<KalkValue, KalkError> {
        discrete_arrangements(x, y, false)
    }

    fn multiply_with_i(z: KalkValue) -> Result<KalkValue, KalkError> {
        let (real, imaginary, unit) = as_number_or_return!(z);

        // iz = i(a + bi) = -b + ai
        Ok(KalkValue::Number(-imaginary, real, unit))
    }
}

#[cfg(test)]
mod tests {
    use super::funcs::*;
    use crate::errors::KalkError;
    use crate::float;
    use crate::prelude::KalkValue;
    use crate::test_helpers::cmp;

    fn val(x: f64) -> KalkValue {
        KalkValue::from(x)
    }

    #[test]
    fn test_unary_funcs() {
        let in_out = vec![
            (
                abs as fn(KalkValue) -> Result<KalkValue, KalkError>,
                (3f64, 4f64),
                (5f64, 0f64),
            ),
            (abs, (-3f64, 4f64), (5f64, 0f64)),
            (abs, (3f64, -4f64), (5f64, 0f64)),
            (abs, (-3f64, 0f64), (3f64, 0f64)),
        ];

        for (i, (func, input, expected_output)) in in_out.iter().enumerate() {
            let actual_output =
                func(KalkValue::Number(float!(input.0), float!(input.1), None)).unwrap();

            println!(
                "{} | expected: {}, {}",
                i, expected_output.0, expected_output.1
            );
            println!(
                "{} | got: {}, {}",
                i,
                actual_output.to_f64(),
                actual_output.imaginary_to_f64()
            );
            assert!(cmp(expected_output.0, actual_output.to_f64()));
            assert!(cmp(expected_output.1, actual_output.imaginary_to_f64()));
        }
    }

    #[test]
    fn test_binary_funcs() {
        let in_out = vec![
            (
                gcd as fn(KalkValue, KalkValue) -> Result<KalkValue, KalkError>,
                ((12f64, 0f64), (18f64, 0f64)),
                (6f64, 0f64),
            ),
            (gcd, ((30f64, 0f64), (18f64, 0f64)), (6f64, 0f64)),
            (gcd, ((5f64, 0f64), (2f64, 1f64)), (2f64, 1f64)),
            (gcd, ((18f64, 4f64), (30f64, 0f64)), (4f64, 2f64)),
            (gcd, ((3f64, 1f64), (1f64, -1f64)), (1f64, 1f64)),
            (gcd, ((12f64, -8f64), (6f64, 4f64)), (2f64, 0f64)),
            (lcm, ((12f64, -8f64), (6f64, 4f64)), (52f64, 0f64)),
            (lcm, ((1f64, -2f64), (3f64, 1f64)), (5f64, 5f64)),
        ];

        for (i, (func, input, expected_output)) in in_out.iter().enumerate() {
            let actual_output = func(
                KalkValue::Number(float!(input.0 .0), float!(input.0 .1), None),
                KalkValue::Number(float!(input.1 .0), float!(input.1 .1), None),
            )
            .unwrap();

            println!(
                "{} | expected: {}, {}",
                i, expected_output.0, expected_output.1
            );
            println!(
                "{} | got: {}, {}",
                i,
                actual_output.to_f64(),
                actual_output.imaginary_to_f64()
            );
            assert!(cmp(expected_output.0, actual_output.to_f64()));
            assert!(cmp(expected_output.1, actual_output.imaginary_to_f64()));
        }
    }

    #[test]
    fn test_perms() {
        let vecs = vec![
            (KalkValue::Vector(vec![val(1f64)]), 1),
            (KalkValue::Vector(vec![val(1f64), val(2f64)]), 2),
            (KalkValue::Vector(vec![val(1f64), val(2f64), val(3f64)]), 6),
            (KalkValue::Vector(vec![val(2f64), val(3f64), val(1f64)]), 6),
            (
                KalkValue::Vector(vec![val(2f64), val(3f64), val(1f64), val(3f64)]),
                12,
            ),
        ];
        for (vec, expected_len) in vecs {
            let permutations = if let KalkValue::Matrix(permutations) = perms(vec).unwrap() {
                permutations
            } else {
                unreachable!()
            };
            assert_eq!(permutations.len(), expected_len);

            let mut results = std::collections::HashSet::with_capacity(permutations.len());
            for permutation in permutations {
                let as_str = format!("{:?}", permutation);
                assert!(!results.contains(&as_str));
                results.insert(as_str);
            }
        }
    }

    #[test]
    fn test_transpose() {
        fn to_matrix(rows: Vec<Vec<i32>>) -> KalkValue {
            let mut new_rows = Vec::new();
            for row in rows {
                let mut new_row = Vec::new();
                for value in row {
                    new_row.push(KalkValue::from(value as f64));
                }

                new_rows.push(new_row);
            }

            KalkValue::Matrix(new_rows)
        }

        assert_eq!(
            transpose(to_matrix(vec![vec![1, 2], vec![3, 4]])).unwrap(),
            to_matrix(vec![vec![1, 3], vec![2, 4]])
        );

        assert_eq!(
            transpose(to_matrix(vec![vec![1, 2], vec![3, 4], vec![5, 6]])).unwrap(),
            to_matrix(vec![vec![1, 3, 5], vec![2, 4, 6]])
        );

        assert_eq!(
            transpose(to_matrix(vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]])).unwrap(),
            to_matrix(vec![vec![1, 4, 7], vec![2, 5, 8], vec![3, 6, 9]])
        );
    }

    #[test]
    fn test_trace() -> Result<(), KalkError> {
        fn to_matrix(rows: Vec<Vec<i32>>) -> KalkValue {
            let mut new_rows = Vec::new();
            for row in rows {
                let mut new_row = Vec::new();
                for value in row {
                    new_row.push(KalkValue::from(value as f64));
                }

                new_rows.push(new_row);
            }

            KalkValue::Matrix(new_rows)
        }

        assert!(cmp(
            trace(to_matrix(vec![vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]]))?.to_f64(),
            15f64
        ));

        assert!(cmp(
            trace(to_matrix(vec![
                vec![1, 2, 3, 7],
                vec![4, 5, 6, 12],
                vec![7, 8, 9, 0],
                vec![11, 2, 0, 0]
            ]))?
            .to_f64(),
            15f64
        ));

        assert!(cmp(
            trace(to_matrix(vec![
                vec![7, 7, -9],
                vec![9, -3, -4],
                vec![-4, 2, 5]
            ]))?
            .to_f64(),
            9f64
        ));

        Ok(())
    }

    #[test]
    fn test_determinant() -> Result<(), KalkError> {
        fn to_matrix(rows: Vec<Vec<i32>>) -> KalkValue {
            let mut new_rows = Vec::new();
            for row in rows {
                let mut new_row = Vec::new();
                for value in row {
                    new_row.push(KalkValue::from(value as f64));
                }

                new_rows.push(new_row);
            }

            KalkValue::Matrix(new_rows)
        }

        assert!(cmp(
            determinant(to_matrix(vec![
                vec![9, 10, -4],
                vec![-6, -2, 1],
                vec![-2, -2, 1]
            ]))?
            .to_f64(),
            8f64
        ));

        assert!(cmp(
            determinant(to_matrix(vec![
                vec![3, 1, -4],
                vec![2, 5, 6],
                vec![1, 4, 8]
            ]))?
            .to_f64(),
            26f64
        ));

        assert!(cmp(
            determinant(to_matrix(vec![
                vec![-10, -9, -2, 1],
                vec![-8, 0, -9, 4],
                vec![-9, -7, -10, 9],
                vec![-7, -1, 7, -3]
            ]))?
            .to_f64(),
            4506f64
        ));

        Ok(())
    }

    #[test]
    #[allow(clippy::approx_constant)]
    fn test_trig_funcs() {
        // Auto-generated using kalk/scripts/generate_funcs_test_cases.py
        let in_out = vec![
            (
                arg as fn(KalkValue) -> Result<KalkValue, KalkError>,
                (0.3f64, 0f64),
                (0.0f64, 0.0f64),
            ),
            (arg, (0f64, 0.0f64), (0.0f64, 0.0f64)),
            (arg, (-0.1f64, -0.5f64), (-1.7681919f64, 0.0f64)),
            (arg, (0.6f64, -0.5f64), (-0.6947383f64, 0.0f64)),
            (arg, (2.8f64, 0f64), (0.0f64, 0.0f64)),
            (arg, (-2.6f64, 0f64), (3.1415927f64, 0.0f64)),
            (arg, (0f64, 0f64), (0.0f64, 0.0f64)),
            (ceil, (0.2f64, 0f64), (1.0f64, 0.0f64)),
            (ceil, (0f64, -0.7f64), (0.0f64, 0.0f64)),
            (ceil, (-0.8f64, -0.3f64), (0.0f64, 0.0f64)),
            (ceil, (0.5f64, -0.6f64), (1.0f64, 0.0f64)),
            (ceil, (2.2f64, 0f64), (3.0f64, 0.0f64)),
            (ceil, (-2.7f64, 0f64), (-2.0f64, 0.0f64)),
            (ceil, (0f64, 0f64), (0.0f64, 0.0f64)),
            (exp, (-0.3f64, 0f64), (0.7408182f64, 0.0f64)),
            (exp, (0f64, -1.0f64), (0.5403023f64, -0.841471f64)),
            (exp, (0.5f64, 0.8f64), (1.1486752f64, 1.1827202f64)),
            (exp, (-0.8f64, 0.5f64), (0.3943233f64, 0.2154198f64)),
            (exp, (2.9f64, 0f64), (18.1741454f64, 0.0f64)),
            (exp, (-2.0f64, 0f64), (0.1353353f64, 0.0f64)),
            (exp, (0f64, 0f64), (1.0f64, 0.0f64)),
            (floor, (-0.8f64, 0f64), (-1.0f64, 0.0f64)),
            (floor, (0f64, 0.4f64), (0.0f64, 0.0f64)),
            (floor, (0.1f64, 0.8f64), (0.0f64, 0.0f64)),
            (floor, (0.6f64, -0.4f64), (0.0f64, -1.0f64)),
            (floor, (1.8f64, 0f64), (1.0f64, 0.0f64)),
            (floor, (-1.8f64, 0f64), (-2.0f64, 0.0f64)),
            (floor, (0f64, 0f64), (0.0f64, 0.0f64)),
            (log, (0.4f64, 0f64), (-0.39794f64, 0.0f64)),
            (log, (0f64, -0.6f64), (-0.2218487f64, -0.6821882f64)),
            (log, (0.6f64, 0.1f64), (-0.2158991f64, 0.0717232f64)),
            (log, (-0.7f64, -0.8f64), (0.0265392f64, -0.9943721f64)),
            (log, (2.2f64, 0f64), (0.3424227f64, 0.0f64)),
            (log, (-2.9f64, 0f64), (0.462398f64, 1.3643764f64)),
            (log, (0f64, 0f64), (f64::NEG_INFINITY, 0.0f64)),
            (ln, (0.3f64, 0f64), (-1.2039728f64, 0.0f64)),
            (ln, (0f64, 0.0f64), (f64::NEG_INFINITY, 0.0f64)),
            (ln, (-1.0f64, 0.8f64), (0.2473481f64, 2.4668517f64)),
            (ln, (-0.2f64, 1.0f64), (0.0196104f64, 1.7681919f64)),
            (ln, (1.5f64, 0f64), (0.4054651f64, 0.0f64)),
            (ln, (-2.4f64, 0f64), (0.8754687f64, 3.1415927f64)),
            (ln, (0f64, 0f64), (f64::NEG_INFINITY, 0.0f64)),
            (sqrt, (-0.9f64, 0f64), (0.0f64, 0.9486833f64)),
            (sqrt, (0f64, 0.3f64), (0.3872983f64, 0.3872983f64)),
            (sqrt, (0.6f64, -0.2f64), (0.7850018f64, -0.1273882f64)),
            (sqrt, (0.0f64, 0.4f64), (0.4472136f64, 0.4472136f64)),
            (sqrt, (2.5f64, 0f64), (1.5811388f64, 0.0f64)),
            (sqrt, (-2.5f64, 0f64), (0.0f64, 1.5811388f64)),
            (sqrt, (0f64, 0f64), (0.0f64, 0.0f64)),
            (acos, (-0.8f64, 0f64), (2.4980915f64, 0.0f64)),
            (acos, (0f64, 0.4f64), (1.5707963f64, -0.3900353f64)),
            (acos, (-0.5f64, 0.9f64), (1.9389155f64, -0.8561366f64)),
            (acos, (0.4f64, -1.0f64), (1.2899829f64, 0.9099081f64)),
            (acos, (2.2f64, 0f64), (0.0f64, 1.4254169f64)),
            (acos, (-1.5f64, 0f64), (3.1415927f64, -0.9624237f64)),
            (acos, (0f64, 0f64), (1.5707963f64, 0.0f64)),
            (acosh, (0.6f64, 0f64), (0.0f64, 0.9272952f64)),
            (acosh, (0f64, 0.5f64), (0.4812118f64, 1.5707963f64)),
            (acosh, (1.0f64, -1.0f64), (1.0612751f64, -0.9045569f64)),
            (acosh, (0.5f64, 0.6f64), (0.6197743f64, 1.1403656f64)),
            (acosh, (2.2f64, 0f64), (1.4254169f64, 0.0f64)),
            (acosh, (-2.7f64, 0f64), (1.6501935f64, 3.1415927f64)),
            (acosh, (0f64, 0f64), (0.0f64, 1.5707963f64)),
            (acsc, (-0.9f64, 0f64), (-1.5707963f64, 0.4671453f64)),
            (acsc, (0f64, -0.9f64), (0.0f64, 0.9578004f64)),
            (acsc, (0.8f64, -0.6f64), (0.6847192f64, 0.7127085f64)),
            (acsc, (0.3f64, -0.5f64), (0.4742891f64, 1.2767722f64)),
            (acsc, (2.7f64, 0f64), (0.3794077f64, 0.0f64)),
            (acsc, (-1.7f64, 0f64), (-0.6288749f64, 0.0f64)),
            (acsc, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (acsch, (-0.8f64, 0f64), (-1.047593f64, 0.0f64)),
            (acsch, (0f64, 0.4f64), (-1.5667992f64, -1.5707963f64)),
            (acsch, (-0.1f64, -0.9f64), (-0.5019389f64, 1.335583f64)),
            (acsch, (1.0f64, -0.7f64), (0.6735491f64, 0.3900529f64)),
            (acsch, (2.5f64, 0f64), (0.3900353f64, 0.0f64)),
            (acsch, (-2.4f64, 0f64), (-0.4054651f64, 0.0f64)),
            (acsch, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (acot, (-1.0f64, 0f64), (-0.7853982f64, 0.0f64)),
            (acot, (0f64, -0.5f64), (1.5707963f64, 0.5493061f64)),
            (acot, (-0.4f64, -0.4f64), (-1.1376452f64, 0.3513356f64)),
            (acot, (-0.9f64, -0.7f64), (-0.7028238f64, 0.3534233f64)),
            (acot, (2.3f64, 0f64), (0.4101273f64, 0.0f64)),
            (acot, (-1.7f64, 0f64), (-0.5317241f64, 0.0f64)),
            (acot, (0f64, 0f64), (1.5707963f64, 0.0f64)),
            (acoth, (0.5f64, 0f64), (0.5493061f64, -1.5707963f64)),
            (acoth, (0f64, 0.9f64), (0.0f64, -0.8379812f64)),
            (acoth, (-0.4f64, -0.1f64), (-0.4180715f64, 1.4525683f64)),
            (acoth, (-0.9f64, -0.5f64), (-0.6744352f64, 0.7554341f64)),
            (acoth, (1.7f64, 0f64), (0.6749634f64, 0.0f64)),
            (acoth, (-2.1f64, 0f64), (-0.518046f64, 0.0f64)),
            (acoth, (0f64, 0f64), (0.0f64, 1.5707963f64)),
            (asec, (-0.1f64, 0f64), (3.1415927f64, -2.9932228f64)),
            (asec, (0f64, 0.7f64), (1.5707963f64, 1.1544774f64)),
            (asec, (0.9f64, -0.4f64), (0.6818568f64, -0.6148366f64)),
            (asec, (-0.5f64, 0.9f64), (1.9278638f64, 0.8134796f64)),
            (asec, (1.5f64, 0f64), (0.8410687f64, 0.0f64)),
            (asec, (-2.7f64, 0f64), (1.950204f64, 0.0f64)),
            (asec, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (asech, (0.6f64, 0f64), (1.0986123f64, 0.0f64)),
            (asech, (0f64, -1.0f64), (0.8813736f64, 1.5707963f64)),
            (asech, (0.1f64, -0.7f64), (1.1434743f64, 1.4548078f64)),
            (asech, (-0.4f64, -0.3f64), (1.3742673f64, 2.4355905f64)),
            (asech, (2.3f64, 0f64), (0.0f64, 1.1209995f64)),
            (asech, (-2.2f64, 0f64), (0.0f64, 2.0426582f64)),
            (asech, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (asin, (-0.8f64, 0f64), (-0.9272952f64, 0.0f64)),
            (asin, (0f64, 0.5f64), (0.0f64, 0.4812118f64)),
            (asin, (-0.2f64, -1.0f64), (-0.1411811f64, -0.8884618f64)),
            (asin, (-0.8f64, 0.3f64), (-0.8214537f64, 0.427304f64)),
            (asin, (1.5f64, 0f64), (1.5707963f64, -0.9624237f64)),
            (asin, (-3.0f64, 0f64), (-1.5707963f64, 1.7627472f64)),
            (asin, (0f64, 0f64), (0.0f64, 0.0f64)),
            (asinh, (1.0f64, 0f64), (0.8813736f64, 0.0f64)),
            (asinh, (0f64, 0.1f64), (0.0f64, 0.1001674f64)),
            (asinh, (0.9f64, 1.0f64), (1.0029766f64, 0.7031f64)),
            (asinh, (-0.5f64, 0.8f64), (-0.627368f64, 0.7272513f64)),
            (asinh, (1.8f64, 0f64), (1.3504407f64, 0.0f64)),
            (asinh, (-2.4f64, 0f64), (-1.6094379f64, 0.0f64)),
            (asinh, (0f64, 0f64), (0.0f64, 0.0f64)),
            (atan, (0.0f64, 0f64), (0.0f64, 0.0f64)),
            (atan, (0f64, 0.8f64), (0.0f64, 1.0986123f64)),
            (atan, (0.4f64, 0.2f64), (0.3926991f64, 0.1732868f64)),
            (atan, (0.4f64, -0.3f64), (0.4088225f64, -0.2614921f64)),
            (atan, (1.5f64, 0f64), (0.9827937f64, 0.0f64)),
            (atan, (-1.8f64, 0f64), (-1.0636978f64, 0.0f64)),
            (atan, (0f64, 0f64), (0.0f64, 0.0f64)),
            (atanh, (0.9f64, 0f64), (1.4722195f64, 0.0f64)),
            (atanh, (0f64, -0.1f64), (0.0f64, -0.0996687f64)),
            (atanh, (-1.0f64, -0.3f64), (-0.9541226f64, -0.8598431f64)),
            (atanh, (0.6f64, -0.4f64), (0.5350165f64, -0.5151884f64)),
            (atanh, (1.5f64, 0f64), (0.804719f64, -1.5707963f64)),
            (atanh, (-2.3f64, 0f64), (-0.4657791f64, 1.5707963f64)),
            (atanh, (0f64, 0f64), (0.0f64, 0.0f64)),
            (cos, (0.1f64, 0f64), (0.9950042f64, 0.0f64)),
            (cos, (0f64, -0.2f64), (1.0200668f64, 0.0f64)),
            (cos, (-0.1f64, -0.1f64), (0.9999833f64, -0.01f64)),
            (cos, (0.5f64, -0.4f64), (0.9487303f64, 0.1969252f64)),
            (cos, (2.4f64, 0f64), (-0.7373937f64, 0.0f64)),
            (cos, (-2.2f64, 0f64), (-0.5885011f64, 0.0f64)),
            (cos, (0f64, 0f64), (1.0f64, 0.0f64)),
            (cosh, (0.0f64, 0f64), (1.0f64, 0.0f64)),
            (cosh, (0f64, 0.9f64), (0.62161f64, 0.0f64)),
            (cosh, (0.8f64, -0.4f64), (1.2318592f64, -0.3458448f64)),
            (cosh, (-0.2f64, 1.0f64), (0.5511444f64, -0.1694184f64)),
            (cosh, (2.9f64, 0f64), (9.1145843f64, 0.0f64)),
            (cosh, (-2.7f64, 0f64), (7.4734686f64, 0.0f64)),
            (cosh, (0f64, 0f64), (1.0f64, 0.0f64)),
            (csc, (0.5f64, 0f64), (2.0858296f64, 0.0f64)),
            (csc, (0f64, -0.6f64), (0.0f64, 1.5707129f64)),
            (csc, (-0.9f64, -0.7f64), (-0.8268848f64, 0.3965713f64)),
            (csc, (0.3f64, -0.5f64), (0.9285645f64, 1.3871816f64)),
            (csc, (2.3f64, 0f64), (1.3410125f64, 0.0f64)),
            (csc, (-2.5f64, 0f64), (-1.6709215f64, 0.0f64)),
            (csc, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (csch, (-0.8f64, 0f64), (-1.1259917f64, 0.0f64)),
            (csch, (0f64, 0.7f64), (0.0f64, -1.5522703f64)),
            (csch, (0.6f64, -0.4f64), (1.0528253f64, 0.8288386f64)),
            (csch, (-0.4f64, 0.0f64), (-2.4345571f64, 0.0f64)),
            (csch, (2.7f64, 0f64), (0.1350209f64, 0.0f64)),
            (csch, (-3.0f64, 0f64), (-0.0998216f64, 0.0f64)),
            (csch, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (cot, (-0.3f64, 0f64), (-3.2327281f64, 0.0f64)),
            (cot, (0f64, 0.4f64), (0.0f64, -2.6319324f64)),
            (cot, (-0.9f64, 0.4f64), (-0.6224112f64, -0.5676115f64)),
            (cot, (-0.2f64, 0.8f64), (-0.2350987f64, -1.4341723f64)),
            (cot, (1.7f64, 0f64), (-0.1299275f64, 0.0f64)),
            (cot, (-1.8f64, 0f64), (0.2333035f64, 0.0f64)),
            (cot, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (coth, (0.3f64, 0f64), (3.4327384f64, 0.0f64)),
            (coth, (0f64, 0.9f64), (0.0f64, -0.7935511f64)),
            (coth, (-0.7f64, -0.5f64), (-1.1823582f64, 0.5224593f64)),
            (coth, (-0.8f64, -0.3f64), (-1.3558181f64, 0.3222608f64)),
            (coth, (2.8f64, 0f64), (1.0074232f64, 0.0f64)),
            (coth, (-2.3f64, 0f64), (-1.0203078f64, 0.0f64)),
            (coth, (0f64, 0f64), (f64::NAN, f64::NAN)),
            (sec, (0.4f64, 0f64), (1.0857044f64, 0.0f64)),
            (sec, (0f64, -0.7f64), (0.7967055f64, 0.0f64)),
            (sec, (0.7f64, -0.2f64), (1.2472669f64, -0.2073543f64)),
            (sec, (0.0f64, 0.1f64), (0.9950207f64, 0.0f64)),
            (sec, (1.5f64, 0f64), (14.1368329f64, 0.0f64)),
            (sec, (-1.6f64, 0f64), (-34.2471356f64, 0.0f64)),
            (sec, (0f64, 0f64), (1.0f64, 0.0f64)),
            (sech, (-0.6f64, 0f64), (0.8435507f64, 0.0f64)),
            (sech, (0f64, 1.0f64), (1.8508157f64, 0.0f64)),
            (sech, (0.5f64, -0.9f64), (1.0653621f64, 0.6204037f64)),
            (sech, (-0.8f64, 0.9f64), (0.7074639f64, 0.5919997f64)),
            (sech, (2.0f64, 0f64), (0.2658022f64, 0.0f64)),
            (sech, (-2.0f64, 0f64), (0.2658022f64, 0.0f64)),
            (sech, (0f64, 0f64), (1.0f64, 0.0f64)),
            (sin, (1.0f64, 0f64), (0.841471f64, 0.0f64)),
            (sin, (0f64, -0.3f64), (0.0f64, -0.3045203f64)),
            (sin, (-0.1f64, -0.6f64), (-0.118349f64, -0.633473f64)),
            (sin, (-0.4f64, 0.4f64), (-0.4209894f64, 0.3783279f64)),
            (sin, (2.8f64, 0f64), (0.3349882f64, 0.0f64)),
            (sin, (-2.0f64, 0f64), (-0.9092974f64, 0.0f64)),
            (sin, (0f64, 0f64), (0.0f64, 0.0f64)),
            (sinh, (-0.4f64, 0f64), (-0.4107523f64, 0.0f64)),
            (sinh, (0f64, -1.0f64), (0.0f64, -0.841471f64)),
            (sinh, (-0.9f64, -0.4f64), (-0.9454845f64, -0.5580701f64)),
            (sinh, (0.0f64, 0.9f64), (0.0f64, 0.7833269f64)),
            (sinh, (2.7f64, 0f64), (7.4062631f64, 0.0f64)),
            (sinh, (-1.9f64, 0f64), (-3.2681629f64, 0.0f64)),
            (sinh, (0f64, 0f64), (0.0f64, 0.0f64)),
            (tan, (-0.6f64, 0f64), (-0.6841368f64, 0.0f64)),
            (tan, (0f64, -0.9f64), (0.0f64, -0.7162979f64)),
            (tan, (-0.1f64, 0.1f64), (-0.099328f64, 0.1006613f64)),
            (tan, (0.7f64, -0.1f64), (0.8280854f64, -0.1691851f64)),
            (tan, (2.8f64, 0f64), (-0.3555298f64, 0.0f64)),
            (tan, (-1.6f64, 0f64), (34.2325327f64, 0.0f64)),
            (tan, (0f64, 0f64), (0.0f64, 0.0f64)),
            (tanh, (-0.4f64, 0f64), (-0.379949f64, 0.0f64)),
            (tanh, (0f64, -0.3f64), (0.0f64, -0.3093362f64)),
            (tanh, (-0.8f64, 0.5f64), (-0.7619454f64, 0.2698954f64)),
            (tanh, (-0.3f64, 0.0f64), (-0.2913126f64, 0.0f64)),
            (tanh, (1.5f64, 0f64), (0.9051483f64, 0.0f64)),
            (tanh, (-2.3f64, 0f64), (-0.9800964f64, 0.0f64)),
            (tanh, (0f64, 0f64), (0.0f64, 0.0f64)),
        ];

        for (i, (func, input, expected_output)) in in_out.iter().enumerate() {
            let actual_output =
                func(KalkValue::Number(float!(input.0), float!(input.1), None)).unwrap();

            let expected_has_nan_or_inf = expected_output.0.is_nan()
                || expected_output.0.is_infinite()
                || expected_output.1.is_nan()
                || expected_output.1.is_infinite();
            let actual_has_nan_or_inf = actual_output.to_f64().is_nan()
                || actual_output.to_f64().is_infinite()
                || actual_output.imaginary_to_f64().is_nan()
                || actual_output.imaginary_to_f64().is_infinite();

            if expected_has_nan_or_inf || actual_has_nan_or_inf {
                continue;
            }

            println!(
                "{} | expected: {}, {}",
                i, expected_output.0, expected_output.1
            );
            println!(
                "{} | got: {}, {}",
                i,
                actual_output.to_f64(),
                actual_output.imaginary_to_f64()
            );
            assert!(cmp(expected_output.0, actual_output.to_f64()));
            assert!(cmp(expected_output.1, actual_output.imaginary_to_f64()));
        }
    }
}
