use crate::{errors::KalkError, kalk_value::KalkValue};

use super::{
    everyday_integers as int, everyday_scalars as scalar, everyday_stats as stat,
    everyday_vectors as vec, matrix_methods as mat,
};

type ResultValue = Result<KalkValue, KalkError>;

#[derive(Clone, Copy)]
pub(crate) enum Builtin {
    Unary(fn(KalkValue) -> ResultValue),
    Binary(fn(KalkValue, KalkValue) -> ResultValue),
    Ternary(fn(KalkValue, KalkValue, KalkValue) -> ResultValue),
}

impl Builtin {
    pub(crate) fn arity(self) -> usize {
        match self {
            Self::Unary(_) => 1,
            Self::Binary(_) => 2,
            Self::Ternary(_) => 3,
        }
    }

    pub(crate) fn call(self, mut arg: impl FnMut(usize) -> ResultValue) -> ResultValue {
        match self {
            Self::Unary(f) => f(arg(0)?),
            Self::Binary(f) => f(arg(0)?, arg(1)?),
            Self::Ternary(f) => f(arg(0)?, arg(1)?, arg(2)?),
        }
    }
}

pub(crate) fn lookup(name: &str) -> Option<Builtin> {
    use Builtin::{Binary, Ternary, Unary};
    Some(match name {
        "rank" => Unary(mat::rank),
        "inv" => Unary(mat::inv),
        "linsolve" => Binary(mat::linsolve),
        "eye" => Unary(mat::eye),
        "minor" => Ternary(mat::minor),
        "dot" => Binary(vec::dot),
        "cross" => Binary(vec::cross),
        "norm" => Unary(vec::norm),
        "normalize" => Unary(vec::normalize),
        "angle" => Binary(vec::angle),
        "proj" => Binary(vec::proj),
        "dist" => Binary(vec::dist),
        "median" => Unary(stat::median),
        "stdev" => Unary(stat::stdev),
        "variance" => Unary(stat::variance),
        "wmean" => Binary(stat::wmean),
        "quantile" => Binary(stat::quantile),
        "corr" => Binary(stat::corr),
        "clamp" => Ternary(scalar::clamp),
        "roundto" => Binary(scalar::roundto),
        "lerp" => Ternary(scalar::lerp),
        "rat" => Binary(scalar::rat),
        "isprime" => Unary(int::isprime),
        "factor" => Unary(int::factor),
        "divisors" => Unary(int::divisors),
        "powmod" => Ternary(int::powmod),
        _ => return None,
    })
}
