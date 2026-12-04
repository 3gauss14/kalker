//! Bounded exact arithmetic for real rational expressions.
use std::convert::TryFrom;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::{
    ast::Expr,
    kalk_value::KalkValue,
    lexer::{Token, TokenKind},
};

const MAX_BITS: u64 = 16_384;
const MAX_NODES: usize = 256;
const MAX_EXPONENT: u32 = 4096;
const MAX_FACTORIAL: u32 = 1500;

fn bounded(q: BigRational) -> Option<BigRational> {
    (q.numer().bits() <= MAX_BITS && q.denom().bits() <= MAX_BITS).then_some(q)
}

fn source_literal(raw: &str) -> Option<BigRational> {
    if raw.len() > MAX_BITS as usize {
        return None;
    }
    let raw: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    let (mantissa, radix) = match raw.split_once('_') {
        Some((digits, base)) => (digits, base.parse::<u32>().ok()?),
        None => (raw.as_str(), 10),
    };
    if !(2..=36).contains(&radix) {
        return None;
    }

    let (mantissa, exponent) = if radix == 10 {
        match mantissa.find(['e', 'E']) {
            Some(i) => (&mantissa[..i], mantissa[i + 1..].parse::<i32>().ok()?),
            None => (mantissa, 0),
        }
    } else {
        (mantissa, 0)
    };

    let (whole, fractional) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fractional}");
    let mut numerator = BigInt::parse_bytes(digits.as_bytes(), radix)?;
    if numerator.is_zero() {
        return Some(BigRational::zero());
    }
    let scale = i32::try_from(fractional.len())
        .ok()?
        .checked_sub(exponent)?;
    if scale.unsigned_abs() > MAX_EXPONENT {
        return None;
    }
    let power = BigInt::from(radix).pow(scale.unsigned_abs());
    let denominator = if scale < 0 {
        numerator *= power;
        BigInt::one()
    } else {
        power
    };
    bounded(BigRational::new(numerator, denominator))
}

fn power(base: BigRational, exponent: BigRational) -> Option<BigRational> {
    if !exponent.is_integer() {
        return None;
    }
    let exponent = exponent.numer().to_i32()?;
    if exponent.unsigned_abs() > MAX_EXPONENT || (base.is_zero() && exponent <= 0) {
        return None;
    }
    // Reject oversized powers before allocating their numerator/denominator.
    let bits = base.numer().bits().max(base.denom().bits());
    if bits.saturating_sub(1) * u64::from(exponent.unsigned_abs()) > MAX_BITS {
        return None;
    }
    bounded(base.pow(exponent))
}

pub(crate) fn read_literal(
    value: &crate::kalk_value::KalkFloat,
    token: &Token,
) -> Option<BigRational> {
    // Match each source occurrence by order and by its parsed value, not
    // a map keyed by rounding (distinct decimals can share a float).
    if crate::parser::string_to_num(&token.value).ok()?.ne(value) {
        return None;
    }
    source_literal(&token.value)
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExactExpr {
    Value(BigRational),
    Var(String),
    Unary(TokenKind, Box<ExactExpr>),
    Binary(Box<ExactExpr>, TokenKind, Box<ExactExpr>),
    Compare(Box<ExactExpr>, TokenKind, Box<ExactExpr>),
    RelativePercent(Box<ExactExpr>, TokenKind, Box<ExactExpr>),
    Assert(Box<ExactExpr>),
    Boolean(bool),
    Logic(Box<ExactExpr>, TokenKind, Box<ExactExpr>),
    Not(Box<ExactExpr>),
    Vector(Vec<ExactExpr>),
    Matrix(Vec<Vec<ExactExpr>>),
    MatrixIndex(Box<ExactExpr>, Box<ExactExpr>, Box<ExactExpr>),
    Index(Box<ExactExpr>, Box<ExactExpr>),
    ExactCall(String, Box<ExactExpr>),
    Conditional(Vec<(ExactExpr, ExactExpr)>),
    Range(Box<ExactExpr>, Box<ExactExpr>, bool),
    FrozenRange(crate::intervals::Interval),
}

fn parse<'a>(
    expr: &Expr,
    literals: &mut impl Iterator<Item = &'a Token>,
    fuel: &mut usize,
) -> Option<ExactExpr> {
    *fuel = fuel.checked_sub(1)?;
    Some(match expr {
        Expr::Literal(value) => ExactExpr::Value(read_literal(value, literals.next()?)?),
        Expr::Boolean(value) => ExactExpr::Boolean(*value),
        Expr::Unary(TokenKind::Not, e) => ExactExpr::Not(Box::new(parse(e, literals, fuel)?)),
        Expr::Binary(a, op @ (TokenKind::And | TokenKind::Or), b) => ExactExpr::Logic(
            Box::new(parse(a, literals, fuel)?),
            op.clone(),
            Box::new(parse(b, literals, fuel)?),
        ),
        Expr::Group(inner) => parse(inner, literals, fuel)?,
        Expr::Var(identifier) if identifier.parameter_of_function.is_none() => {
            ExactExpr::Var(identifier.full_name.clone())
        }
        Expr::Unary(
            op @ (TokenKind::Minus | TokenKind::Percent | TokenKind::Exclamation),
            inner,
        ) => ExactExpr::Unary(op.clone(), Box::new(parse(inner, literals, fuel)?)),
        Expr::Binary(lhs, op @ (TokenKind::Plus | TokenKind::Minus), rhs)
            if matches!(rhs.as_ref(), Expr::Unary(TokenKind::Percent, _)) =>
        {
            ExactExpr::RelativePercent(
                Box::new(parse(lhs, literals, fuel)?),
                op.clone(),
                Box::new(parse(rhs, literals, fuel)?),
            )
        }
        Expr::Binary(
            lhs,
            op @ (TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Power),
            rhs,
        ) => ExactExpr::Binary(
            Box::new(parse(lhs, literals, fuel)?),
            op.clone(),
            Box::new(parse(rhs, literals, fuel)?),
        ),
        Expr::Binary(
            lhs,
            op @ (TokenKind::Equals
            | TokenKind::NotEquals
            | TokenKind::GreaterThan
            | TokenKind::LessThan
            | TokenKind::GreaterOrEquals
            | TokenKind::LessOrEquals),
            rhs,
        ) => ExactExpr::Compare(
            Box::new(parse(lhs, literals, fuel)?),
            op.clone(),
            Box::new(parse(rhs, literals, fuel)?),
        ),
        Expr::Vector(values) => ExactExpr::Vector(
            values
                .iter()
                .map(|value| parse(value, literals, fuel))
                .collect::<Option<_>>()?,
        ),
        Expr::Matrix(rows) => ExactExpr::Matrix(
            rows.iter()
                .map(|row| {
                    row.iter()
                        .map(|value| parse(value, literals, fuel))
                        .collect()
                })
                .collect::<Option<_>>()?,
        ),
        Expr::Indexer(value, keys) if keys.len() == 2 => ExactExpr::MatrixIndex(
            Box::new(parse(value, literals, fuel)?),
            Box::new(parse(&keys[0], literals, fuel)?),
            Box::new(parse(&keys[1], literals, fuel)?),
        ),
        Expr::Indexer(value, keys) if keys.len() == 1 => ExactExpr::Index(
            Box::new(parse(value, literals, fuel)?),
            Box::new(parse(&keys[0], literals, fuel)?),
        ),
        Expr::Piecewise(pieces) => ExactExpr::Conditional(
            pieces
                .iter()
                .map(|piece| {
                    Some((
                        parse(&piece.expr, literals, fuel)?,
                        parse(&piece.condition, literals, fuel)?,
                    ))
                })
                .collect::<Option<_>>()?,
        ),
        Expr::FnCall(id, args)
            if args.len() == 1
                && id.prime_count == 0
                && matches!(id.full_name.as_str(), "abs" | "floor" | "ceil" | "sqrt") =>
        {
            ExactExpr::ExactCall(
                id.full_name.clone(),
                Box::new(parse(&args[0], literals, fuel)?),
            )
        }
        Expr::FnCall(id, args)
            if args.len() == 2
                && id.prime_count == 0
                && matches!(id.full_name.as_str(), "interval" | "uncertainty") =>
        {
            ExactExpr::Range(
                Box::new(parse(&args[0], literals, fuel)?),
                Box::new(parse(&args[1], literals, fuel)?),
                id.full_name == "uncertainty",
            )
        }
        Expr::FnCall(id, args) if id.full_name == "assert" && args.len() == 1 => {
            ExactExpr::Assert(Box::new(parse(&args[0], literals, fuel)?))
        }
        _ => return None,
    })
}

pub(crate) fn plan(expr: &Expr, tokens: &[Token]) -> Option<ExactExpr> {
    let mut literals = tokens.iter().filter(|t| t.kind == TokenKind::Literal);
    let mut fuel = MAX_NODES;
    let expression = parse(expr, &mut literals, &mut fuel)?;
    literals.next().is_none().then_some(expression)
}

impl ExactExpr {
    /// Resolve lazy declarations against the interpreter's live bindings. A
    /// single budget covers all referenced declarations, including cycles and
    /// repeated dependencies; an unproven dependency forces numeric fallback.
    pub(crate) fn evaluate(
        &self,
        symbols: &crate::symbol_table::SymbolTable,
    ) -> Result<Option<BigRational>, crate::errors::KalkError> {
        let mut fuel = MAX_NODES;
        let mut violation = None;
        let result = self.visit(symbols, &mut fuel, &mut violation);
        if let Some(message) = violation {
            Err(crate::errors::KalkError::EvaluationError(message.into()))
        } else {
            Ok(result)
        }
    }

    pub(crate) fn evaluate_comparison(
        &self,
        symbols: &crate::symbol_table::SymbolTable,
    ) -> Result<Option<bool>, crate::errors::KalkError> {
        if let Self::Compare(left, op, right) = self {
            let a = left.evaluate_interval(symbols)?;
            let b = right.evaluate_interval(symbols)?;
            if a.is_some() || b.is_some() {
                let into_range = |range: Option<crate::intervals::Interval>, expr: &ExactExpr| {
                    if range.is_some() {
                        return Ok(range);
                    }
                    Ok(expr
                        .evaluate(symbols)?
                        .map(crate::intervals::Interval::point))
                };
                if let (Some(a), Some(b)) = (into_range(a, left)?, into_range(b, right)?) {
                    return match op {
                        TokenKind::Equals => Ok(Some(a == b)),
                        TokenKind::NotEquals => Ok(Some(a != b)),
                        _ => Err(crate::errors::KalkError::EvaluationError(
                            "Intervals have no total ordering".into(),
                        )),
                    };
                }
            }
        }
        let mut fuel = MAX_NODES;
        let mut violation = None;
        let result = self.truth(symbols, &mut fuel, &mut violation);
        if let Some(message) = violation {
            return Err(crate::errors::KalkError::EvaluationError(message.into()));
        }
        Ok(result)
    }

    pub(crate) fn evaluate_interval(
        &self,
        symbols: &crate::symbol_table::SymbolTable,
    ) -> Result<Option<crate::intervals::Interval>, crate::errors::KalkError> {
        let mut fuel = MAX_NODES;
        self.interval_visit(symbols, &mut fuel)
    }

    fn interval_visit(
        &self,
        syms: &crate::symbol_table::SymbolTable,
        fuel: &mut usize,
    ) -> Result<Option<crate::intervals::Interval>, crate::errors::KalkError> {
        use crate::intervals::Interval;
        let Some(remaining) = fuel.checked_sub(1) else {
            return Ok(None);
        };
        *fuel = remaining;
        let point = |expr: &ExactExpr, fuel: &mut usize| {
            let mut violation = None;
            let ans = expr.visit(syms, fuel, &mut violation);
            match violation {
                Some(e) => Err(crate::errors::KalkError::EvaluationError(e.into())),
                None => Ok(ans),
            }
        };
        Ok(match self {
            Self::FrozenRange(range) => Some(range.clone()),
            Self::Var(id) => match syms.get_exact_var(id) {
                Some(expr) => expr.interval_visit(syms, fuel)?,
                None => None,
            },
            Self::Range(a, b, radius) => match (point(a, fuel)?, point(b, fuel)?) {
                (Some(a), Some(b)) if *radius => Some(Interval::radius(a, b)?),
                (Some(a), Some(b)) => Some(Interval::new(a, b)?),
                _ => None,
            },
            Self::Unary(TokenKind::Minus, inner) => {
                inner.interval_visit(syms, fuel)?.map(Interval::negate)
            }
            Self::Unary(TokenKind::Percent, inner) => inner
                .interval_visit(syms, fuel)?
                .map(|range| {
                    range.binary(
                        &TokenKind::Slash,
                        Interval::point(BigRational::from_integer(100.into())),
                    )
                })
                .transpose()?,
            Self::RelativePercent(lhs, op, rhs) => {
                match (lhs.interval_visit(syms, fuel)?, point(rhs, fuel)?) {
                    (Some(range), Some(pct)) => {
                        let scale = if *op == TokenKind::Plus {
                            BigRational::one() + pct
                        } else {
                            BigRational::one() - pct
                        };
                        Some(range.binary(&TokenKind::Star, Interval::point(scale))?)
                    }
                    _ => None,
                }
            }
            Self::Binary(a, op, b) => {
                match (a.interval_visit(syms, fuel)?, b.interval_visit(syms, fuel)?) {
                    (Some(a), Some(b)) => Some(a.binary(op, b)?),
                    (Some(a), None) => Some(a.binary(op, interval_point(point(b, fuel)?)?)?),
                    (None, Some(b)) => Some(interval_point(point(a, fuel)?)?.binary(op, b)?),
                    (None, None) => None,
                }
            }
            _ => None,
        })
    }

    fn list<'a>(
        &'a self,
        symbols: &'a crate::symbol_table::SymbolTable,
        fuel: &mut usize,
    ) -> Option<&'a [ExactExpr]> {
        *fuel = fuel.checked_sub(1)?;
        match self {
            Self::Vector(items) => Some(items),
            Self::Var(id) => symbols.get_exact_var(id)?.list(symbols, fuel),
            _ => None,
        }
    }

    fn matrix<'a>(
        &'a self,
        symbols: &'a crate::symbol_table::SymbolTable,
        fuel: &mut usize,
    ) -> Option<&'a [Vec<ExactExpr>]> {
        *fuel = fuel.checked_sub(1)?;
        match self {
            Self::Matrix(rows) => Some(rows),
            Self::Var(id) => symbols.get_exact_var(id)?.matrix(symbols, fuel),
            _ => None,
        }
    }

    fn truth(
        &self,
        symbols: &crate::symbol_table::SymbolTable,
        fuel: &mut usize,
        violation: &mut Option<&'static str>,
    ) -> Option<bool> {
        *fuel = fuel.checked_sub(1)?;
        match self {
            Self::Boolean(v) => Some(*v),
            Self::Var(id) => symbols.get_exact_var(id)?.truth(symbols, fuel, violation),
            Self::Not(inner) => Some(!inner.truth(symbols, fuel, violation)?),
            Self::Logic(a, op, b) => {
                let lhs = a.truth(symbols, fuel, violation)?;
                match op {
                    TokenKind::And if !lhs => Some(false),
                    TokenKind::Or if lhs => Some(true),
                    TokenKind::And | TokenKind::Or => b.truth(symbols, fuel, violation),
                    _ => None,
                }
            }
            Self::Assert(inner) => {
                let truth = inner.truth(symbols, fuel, violation)?;
                if !truth {
                    *violation = Some("Assertion failed.");
                    return None;
                }
                Some(true)
            }
            Self::Compare(lhs, op, rhs) => {
                let a = lhs.visit(symbols, fuel, violation)?;
                let b = rhs.visit(symbols, fuel, violation)?;
                Some(match op {
                    TokenKind::Equals => a == b,
                    TokenKind::NotEquals => a != b,
                    TokenKind::GreaterThan => a > b,
                    TokenKind::LessThan => a < b,
                    TokenKind::GreaterOrEquals => a >= b,
                    TokenKind::LessOrEquals => a <= b,
                    _ => return None,
                })
            }
            _ => None,
        }
    }

    fn visit(
        &self,
        symbols: &crate::symbol_table::SymbolTable,
        fuel: &mut usize,
        violation: &mut Option<&'static str>,
    ) -> Option<BigRational> {
        *fuel = fuel.checked_sub(1)?;
        let result = match self {
            Self::RelativePercent(lhs, op, rhs) => {
                let lhs = lhs.visit(symbols, fuel, violation)?;
                let pct = rhs.visit(symbols, fuel, violation)?;
                let change = &lhs * pct;
                if *op == TokenKind::Plus {
                    lhs + change
                } else {
                    lhs - change
                }
            }
            Self::MatrixIndex(matrix, row, col) => {
                let row = index_value(row.visit(symbols, fuel, violation)?)?;
                let col = index_value(col.visit(symbols, fuel, violation)?)?;
                let mut selected = None;
                for (i, values) in matrix.matrix(symbols, fuel)?.iter().enumerate() {
                    for (j, element) in values.iter().enumerate() {
                        let evaluated = element.visit(symbols, fuel, violation)?;
                        if (i, j) == (row, col) {
                            selected = Some(evaluated);
                        }
                    }
                }
                selected?
            }
            Self::Index(array, index) => {
                let index = index_value(index.visit(symbols, fuel, violation)?)?;
                let values = array.list(symbols, fuel)?;
                let mut selected = None;
                for (i, element) in values.iter().enumerate() {
                    let evaluated = element.visit(symbols, fuel, violation)?;
                    if i == index {
                        selected = Some(evaluated);
                    }
                }
                selected?
            }
            Self::Conditional(pieces) => {
                for (value, condition) in pieces {
                    if condition.truth(symbols, fuel, violation)? {
                        return value.visit(symbols, fuel, violation);
                    }
                }
                return None;
            }
            Self::ExactCall(name, expr) => {
                let value = expr.visit(symbols, fuel, violation)?;
                match name.as_str() {
                    "abs" => value.abs(),
                    "floor" => value.floor(),
                    "ceil" => value.ceil(),
                    "sqrt" if !value.is_negative() => {
                        let n = value.numer().sqrt();
                        let d = value.denom().sqrt();
                        if &n * &n != *value.numer() || &d * &d != *value.denom() {
                            return None;
                        }
                        BigRational::new(n, d)
                    }
                    _ => return None,
                }
            }
            Self::Range(..) | Self::FrozenRange(_) | Self::Vector(_) | Self::Matrix(_) => {
                return None
            }
            Self::Compare(..)
            | Self::Assert(_)
            | Self::Boolean(_)
            | Self::Logic(..)
            | Self::Not(_) => return None,
            Self::Value(value) => value.clone(),
            Self::Var(identifier) => symbols
                .get_exact_var(identifier)?
                .visit(symbols, fuel, violation)?,
            Self::Unary(op, inner) => {
                let arg = inner.visit(symbols, fuel, violation)?;
                match op {
                    TokenKind::Minus => -arg,
                    TokenKind::Percent => arg / BigInt::from(100),
                    TokenKind::Exclamation if arg.is_integer() && !arg.is_negative() => {
                        let n = arg.numer().to_u32()?;
                        if n > MAX_FACTORIAL {
                            return None;
                        }
                        BigRational::from_integer((1..=n).map(BigInt::from).product())
                    }
                    _ => return None,
                }
            }
            Self::Binary(lhs, op, rhs) => {
                let lhs = lhs.visit(symbols, fuel, violation)?;
                let rhs = rhs.visit(symbols, fuel, violation)?;
                match op {
                    TokenKind::Plus => lhs + rhs,
                    TokenKind::Minus => lhs - rhs,
                    TokenKind::Star => lhs * rhs,
                    TokenKind::Slash => {
                        if rhs.is_zero() {
                            *violation = Some("Division by zero in exact arithmetic");
                            return None;
                        }
                        lhs / rhs
                    }
                    TokenKind::Power => power(lhs, rhs)?,
                    _ => return None,
                }
            }
        };
        bounded(result)
    }
}

fn index_value(q: BigRational) -> Option<usize> {
    if !q.is_integer() {
        return None;
    }
    q.numer().to_usize()?.checked_sub(1)
}

fn interval_point(
    q: Option<BigRational>,
) -> Result<crate::intervals::Interval, crate::errors::KalkError> {
    q.map(crate::intervals::Interval::point).ok_or_else(|| {
        crate::errors::KalkError::EvaluationError(
            "Interval arithmetic requires a proven rational scalar or a typed interval".into(),
        )
    })
}

pub(crate) fn numeric_value(q: &BigRational, _precision: u32) -> Option<KalkValue> {
    #[cfg(feature = "rug")]
    let value = {
        let n =
            rug::Integer::from_digits(&q.numer().abs().to_bytes_le().1, rug::integer::Order::Lsf);
        let n = if q.is_negative() { -n } else { n };
        let d = rug::Integer::from_digits(&q.denom().to_bytes_le().1, rug::integer::Order::Lsf);
        rug::Float::with_val(_precision.max(2), rug::Rational::from((n, d)))
    };
    #[cfg(not(feature = "rug"))]
    let value = q.to_f64()?;
    Some(KalkValue::Number(value, crate::float!(0), None))
}

/// Reduce the exact value to a single display label even when the numeric
/// backend cannot represent its magnitude.
pub(crate) fn display(q: &BigRational) -> String {
    if q.is_integer() {
        q.numer().to_string()
    } else {
        format!("{}/{}", q.numer(), q.denom())
    }
}
