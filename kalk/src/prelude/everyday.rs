use crate::{errors::KalkError, kalk_value::KalkValue};

use super::{
    everyday_integers as int, everyday_scalars as scalar, everyday_stats as stat,
    everyday_vectors as vec, matrix_methods as mat, project_algebra as alg, project_stats as stats,
};

type ResultValue = Result<KalkValue, KalkError>;

#[derive(Clone, Copy)]
pub(crate) enum Builtin {
    Unary(fn(KalkValue) -> ResultValue),
    Binary(fn(KalkValue, KalkValue) -> ResultValue),
    Ternary(fn(KalkValue, KalkValue, KalkValue) -> ResultValue),
    Quaternary(fn(KalkValue, KalkValue, KalkValue, KalkValue) -> ResultValue),
}

impl Builtin {
    pub(crate) fn arity(self) -> usize {
        match self {
            Self::Unary(_) => 1,
            Self::Binary(_) => 2,
            Self::Ternary(_) => 3,
            Self::Quaternary(_) => 4,
        }
    }

    pub(crate) fn call(self, mut arg: impl FnMut(usize) -> ResultValue) -> ResultValue {
        match self {
            Self::Unary(f) => f(arg(0)?),
            Self::Binary(f) => f(arg(0)?, arg(1)?),
            Self::Ternary(f) => f(arg(0)?, arg(1)?, arg(2)?),
            Self::Quaternary(f) => f(arg(0)?, arg(1)?, arg(2)?, arg(3)?),
        }
    }
}

pub(crate) fn lookup(name: &str) -> Option<Builtin> {
    use Builtin::{Binary, Quaternary, Ternary, Unary};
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
        "lu" => Unary(mat::lu),
        "qr" => Unary(mat::qr),
        "cholesky" => Unary(mat::cholesky),
        "svd" => Unary(mat::svd),
        "pinv" => Unary(mat::pinv),
        "charpoly" => Unary(mat::charpoly),
        "matnorms" => Unary(mat::matnorms),
        "matcond" => Unary(mat::matcond),
        "leastsq" => Binary(mat::leastsq),
        "rrefq" => Binary(mat::rrefq),
        "detq" => Binary(mat::detq),
        "invq" => Binary(mat::invq),
        "linsolve_method" => Ternary(mat::linsolve_method),
        "eigencheck" => Ternary(mat::eigencheck),
        "eig" => Unary(mat::eig),
        "rowop" => Binary(mat::rowop),
        "rowverify" => Ternary(mat::rowverify),
        "eigh" => Unary(mat::eigh),
        "sparsemv" => Ternary(mat::sparsemv),
        "linsolveq" => Quaternary(mat::linsolveq),
        "tridisolve" => Quaternary(mat::tridisolve),
        "polyfactor" => Unary(alg::polyfactor),
        "quadexact" => Unary(alg::quadexact),
        "polyroots" => Unary(alg::polyroots),
        "polyisolate" => Unary(alg::polyisolate),
        "partitions" => Unary(alg::partitions),
        "sieve" => Unary(alg::sieve),
        "totient" => Unary(alg::totient),
        "convergents" => Unary(alg::convergents),
        "polydiv" => Binary(alg::polydiv),
        "polyrem" => Binary(alg::polyrem),
        "polygcd" => Binary(alg::polygcd),
        "combinations" => Binary(alg::combinations),
        "kperms" => Binary(alg::permutations),
        "xgcd" => Binary(alg::xgcd),
        "crt" => Binary(alg::crt),
        "continued_fraction" => Binary(alg::continued_fraction),
        "congruence" => Ternary(alg::congruence),
        "normal_pdf" => Unary(stats::normal_pdf),
        "normal_cdf" => Unary(stats::normal_cdf),
        "normal_quantile" => Unary(stats::normal_quantile),
        "linregress" => Binary(stats::linregress),
        "seeded_uniform" => Binary(stats::seeded_uniform),
        "binomial_pmf" => Ternary(stats::binomial_pmf),
        "binomial_cdf" => Ternary(stats::binomial_cdf),
        "interval" => Binary(alg::interval_construct),
        "interval_pow" => Binary(alg::interval_pow),
        "uncertainty_linear" => Binary(alg::uncertainty_linear),
        "interval_add" => Binary(alg::interval_add),
        "interval_sub" => Binary(alg::interval_sub),
        "interval_mul" => Binary(alg::interval_mul),
        "interval_div" => Binary(alg::interval_div),
        "uncertainty" => Binary(alg::uncertainty),
        "log_branch" => Binary(alg::log_branch),
        "qty" => Binary(alg::qty),
        "qty_add" => Binary(alg::qty_add),
        "qty_mul" => Binary(alg::qty_mul),
        "qty_div" => Binary(alg::qty_div),
        "qty_check" => Binary(alg::qty_check),
        "pow_branch" => Ternary(alg::pow_branch),
        "root_branch" => Ternary(alg::root_branch),
        "tempconvert" => Ternary(alg::tempconvert),
        "tempdelta" => Ternary(alg::tempdelta),
        _ => return None,
    })
}
