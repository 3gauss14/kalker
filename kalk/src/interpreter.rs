use crate::ast::{Expr, Stmt};
use crate::ast::{Identifier, RangedVar};
use crate::calculation_result::CalculationResult;
use crate::errors::KalkError;
use crate::kalk_value::KalkFloat;
use crate::kalk_value::KalkValue;
use crate::lexer::TokenKind;
use crate::numerical;
use crate::parser::DECL_UNIT;
use crate::symbol_table::SymbolTable;
use crate::{float, prelude};
use std::convert::TryFrom;

mod quadrature;

pub(crate) fn quadrature_variable(name: &str, position: usize) -> Option<&'static str> {
    match (name, position) {
        ("gaussquad", 0) => Some("x"),
        ("contourint", 0) => Some("z"),
        ("contourint", 1) => Some("t"),
        _ => None,
    }
}

pub(crate) fn quadrature_binding_name(variable: &str) -> String {
    format!("#quadrature_{}", variable)
}

pub const DEFAULT_MAX_RECURSION_DEPTH: u32 = 256;

pub struct Context<'a> {
    pub symbol_table: &'a mut SymbolTable,
    angle_unit: String,
    #[cfg(feature = "rug")]
    precision: u32,
    sum_variables: Option<Vec<SumVar>>,
    #[cfg(not(target_arch = "wasm32"))]
    timeout: Option<u128>,
    #[cfg(not(target_arch = "wasm32"))]
    start_time: std::time::Instant,
    #[cfg(not(target_arch = "wasm32"))]
    interrupt_check: Option<fn() -> bool>,
    is_approximation: bool,
    recursion_depth: u32,
    max_recursion_depth: u32,
    equation_variable: Option<String>,
    equation_system_vars: Option<Vec<String>>,
    pub(crate) trace: Option<(String, String)>,
}

impl<'a> Context<'a> {
    pub fn new(
        symbol_table: &'a mut SymbolTable,
        angle_unit: &str,
        #[cfg(feature = "rug")] precision: u32,
        _timeout: Option<u128>,
    ) -> Self {
        Context {
            angle_unit: angle_unit.into(),
            symbol_table,
            #[cfg(feature = "rug")]
            precision,
            sum_variables: None,
            #[cfg(not(target_arch = "wasm32"))]
            timeout: _timeout,
            #[cfg(not(target_arch = "wasm32"))]
            start_time: std::time::Instant::now(),
            #[cfg(not(target_arch = "wasm32"))]
            interrupt_check: None,
            is_approximation: false,
            recursion_depth: 0,
            max_recursion_depth: DEFAULT_MAX_RECURSION_DEPTH,
            equation_variable: None,
            equation_system_vars: None,
            trace: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_interrupt_check(mut self, check: fn() -> bool) -> Self {
        self.interrupt_check = Some(check);
        self
    }

    pub fn set_max_recursion_depth(mut self, depth: u32) -> Self {
        self.max_recursion_depth = depth;

        self
    }

    #[cfg(test)]
    pub fn interpret(
        &mut self,
        statements: Vec<Stmt>,
    ) -> Result<Option<CalculationResult>, KalkError> {
        self.interpret_with_exact(statements, Vec::new())
    }

    pub(crate) fn interpret_with_exact(
        &mut self,
        statements: Vec<Stmt>,
        plans: Vec<Option<std::sync::Arc<crate::exact::ExactExpr>>>,
    ) -> Result<Option<CalculationResult>, KalkError> {
        for (i, stmt) in statements.iter().enumerate() {
            self.is_approximation = false;
            self.equation_variable = None;
            self.equation_system_vars = None;
            self.trace = None;

            let plan = plans.get(i).and_then(Option::as_ref);
            let interval = if let (Stmt::Expr(_), Some(plan)) = (stmt, plan) {
                plan.evaluate_interval(self.symbol_table)?
            } else {
                None
            };
            let rational = if let (Stmt::Expr(_), Some(plan)) = (stmt, plan) {
                plan.evaluate(self.symbol_table)?
            } else {
                None
            };
            #[cfg(feature = "rug")]
            let precision = self.precision;
            #[cfg(not(feature = "rug"))]
            let precision = 53;
            let passed_exact = if let (Stmt::Expr(_), Some(plan)) = (stmt, plan) {
                plan.evaluate_comparison(self.symbol_table)?
            } else {
                None
            };
            let num = if let Some(range) = &interval {
                eval_expr_stmt(self, &Expr::Preevaluated(range.to_value()?))?
            } else if let Some(truth) = passed_exact {
                KalkValue::Boolean(truth)
            } else if let Some(value) = rational
                .as_ref()
                .and_then(|q| crate::exact::numeric_value(q, precision))
            {
                eval_expr_stmt(self, &Expr::Preevaluated(value))?
            } else {
                eval_stmt(self, stmt)?
            };
            if let (Stmt::VarDecl(identifier, _), Some(plan)) = (stmt, plan) {
                self.symbol_table
                    .set_exact_var(&identifier.full_name, plan.clone());
            }

            // Insert the last value into the `ans` variable.
            self.symbol_table.set(Stmt::VarDecl(
                Identifier::from_full_name("ans"),
                Box::new(Expr::Preevaluated(num.clone())),
            ));

            if let Some(q) = &rational {
                self.symbol_table.set_exact_var(
                    "ans",
                    std::sync::Arc::new(crate::exact::ExactExpr::Value(q.clone())),
                );
            }

            if let Some(interval) = interval {
                self.symbol_table.set_exact_var(
                    "ans",
                    std::sync::Arc::new(crate::exact::ExactExpr::FrozenRange(interval)),
                );
            }

            if i == statements.len() - 1 {
                if let Stmt::Expr(expr) = stmt {
                    let mut top = expr.as_ref();
                    while let Expr::Group(inner) = top {
                        top = inner.as_ref();
                    }
                    if let (Expr::EquationSystem(_, _), Some(vars)) =
                        (top, &self.equation_system_vars)
                    {
                        let eq_var = if vars.len() == 1 {
                            vars.first().cloned()
                        } else {
                            None
                        };
                        let mut result = CalculationResult::new(
                            num,
                            10,
                            self.is_approximation,
                            eq_var,
                            vars.clone(),
                        );
                        result.set_trace(self.trace.take());
                        return Ok(Some(result));
                    }
                    let mut result = CalculationResult::new(
                        num,
                        10,
                        self.is_approximation,
                        if matches!(top, Expr::Equation(_, _, _)) {
                            self.equation_variable.clone()
                        } else {
                            None
                        },
                        vec![],
                    );
                    result.set_trace(self.trace.take());
                    if let Some(q) = &rational {
                        result.set_exact_rational(q);
                    }
                    return Ok(Some(result));
                }
            }
        }

        Ok(None)
    }
}

struct SumVar {
    name: String,
    value: i128,
}

fn eval_stmt(context: &mut Context, stmt: &Stmt) -> Result<KalkValue, KalkError> {
    match stmt {
        Stmt::VarDecl(_, _) => eval_var_decl_stmt(context, stmt),
        Stmt::FnDecl(_, _, _) => eval_fn_decl_stmt(),
        Stmt::UnitDecl(_, _, _) => eval_unit_decl_stmt(),
        Stmt::Expr(expr) => eval_expr_stmt(context, expr),
    }
}

fn eval_var_decl_stmt(context: &mut Context, stmt: &Stmt) -> Result<KalkValue, KalkError> {
    context.symbol_table.insert(stmt.clone());
    Ok(KalkValue::from(1))
}

fn eval_fn_decl_stmt() -> Result<KalkValue, KalkError> {
    Ok(KalkValue::from(1)) // Nothing needs to happen here, since the parser will already have added the FnDecl's to the symbol table.
}

fn eval_unit_decl_stmt() -> Result<KalkValue, KalkError> {
    Ok(KalkValue::from(1))
}

fn eval_expr_stmt(context: &mut Context, expr: &Expr) -> Result<KalkValue, KalkError> {
    eval_expr(context, expr, None)
}

pub(crate) fn eval_expr(
    context: &mut Context,
    expr: &Expr,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if context.interrupt_check.is_some_and(|check| check()) {
            return Err(KalkError::Interrupted);
        }
        if context
            .timeout
            .is_some_and(|timeout| context.start_time.elapsed().as_millis() >= timeout)
        {
            return Err(KalkError::TimedOut);
        }
    }

    match expr {
        Expr::Binary(left, op, right) => eval_binary_expr(context, left, op, right, unit),
        Expr::Unary(op, expr) => eval_unary_expr(context, op, expr, unit),
        Expr::Unit(identifier, expr) => eval_unit_expr(context, identifier, expr),
        Expr::Var(identifier) => eval_var_expr(context, identifier, unit),
        // copy trait for Float?
        Expr::Literal(value) => eval_literal_expr(context, value.clone(), unit),
        Expr::Boolean(value) => Ok(KalkValue::Boolean(*value)),
        Expr::Group(expr) => eval_group_expr(context, expr, unit),
        Expr::FnCall(identifier, expressions) => {
            context.recursion_depth += 1;
            let res = eval_fn_call_expr(context, identifier, expressions, unit);
            context.recursion_depth -= 1;
            res
        }
        Expr::Piecewise(pieces) => eval_piecewise(context, pieces, unit),
        Expr::Vector(values) => eval_vector(context, values),
        Expr::Matrix(rows) => eval_matrix(context, rows),
        Expr::Indexer(var, indexes) => eval_indexer(context, var, indexes, unit),
        Expr::Comprehension(left, conditions, vars) => Ok(KalkValue::Vector(eval_comprehension(
            context, left, conditions, vars,
        )?)),
        Expr::Equation(left, right, identifier) => eval_equation(context, left, right, identifier),
        Expr::EquationSystem(equations, variables) => {
            eval_equation_system(context, equations.clone(), variables.clone())
        }
        Expr::Preevaluated(KalkValue::Number(real, imaginary, value_unit))
            if unit.is_some() && value_unit.is_none() =>
        {
            Ok(KalkValue::Number(
                real.clone(),
                imaginary.clone(),
                unit.cloned(),
            ))
        }
        Expr::Preevaluated(value) => Ok(value.clone()),
    }
}

fn eval_binary_expr(
    context: &mut Context,
    left_expr: &Expr,
    op: &TokenKind,
    right_expr: &Expr,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    if let TokenKind::ToKeyword = op {
        if let Expr::Var(right_unit) = right_expr {
            let left = eval_expr(context, left_expr, None)?;
            let KalkValue::Number(real, imaginary, Some(from)) = left else {
                return Err(KalkError::InvalidUnit);
            };
            let to = &right_unit.full_name;
            if &from == to {
                return Ok(KalkValue::Number(real, imaginary, Some(from)));
            }
            return convert_unit(
                context,
                &Expr::Preevaluated(KalkValue::Number(real, imaginary, None)),
                Some(&from),
                Some(to),
            );
        }
        return Err(KalkError::InvalidUnit);
    }

    let left = eval_expr(context, left_expr, None)?;
    if matches!(
        (op, &left),
        (TokenKind::And, KalkValue::Boolean(false)) | (TokenKind::Or, KalkValue::Boolean(true))
    ) {
        return Ok(left);
    }
    let mut right = eval_expr(context, right_expr, None)?;
    if matches!(op, TokenKind::Plus | TokenKind::Minus)
        && matches!(right_expr, Expr::Unary(TokenKind::Percent, _))
    {
        right = right.mul(context, left.clone())?;
    }

    let dimensions = match (&left, &right) {
        (
            KalkValue::Vector(_) | KalkValue::Matrix(_),
            KalkValue::Vector(_) | KalkValue::Matrix(_),
        ) => Some((shape(&left), shape(&right))),
        _ => None,
    };
    let result = match op {
        TokenKind::Plus => left.add(context, right),
        TokenKind::Minus => left.sub(context, right),
        TokenKind::Star => left.mul(context, right),
        TokenKind::Slash => left.div(context, right),
        TokenKind::ShiftLeft => left.shl(context, right),
        TokenKind::ShiftRight => left.shr(context, right),
        TokenKind::Percent => left.rem(context, right),
        TokenKind::Power => left.pow(context, right),
        TokenKind::Equals => left.eq(context, right),
        TokenKind::NotEquals => left.not_eq(context, right),
        TokenKind::GreaterThan => left.greater_than(context, right),
        TokenKind::LessThan => left.less_than(context, right),
        TokenKind::GreaterOrEquals => left.greater_or_equals(context, right),
        TokenKind::LessOrEquals => left.less_or_equals(context, right),
        TokenKind::And => left.and(&right),
        TokenKind::Or => left.or(&right),
        _ => Ok(KalkValue::from(1f64)),
    }
    .map_err(|error| {
        if matches!(error, KalkError::IncompatibleVectorsMatrixes) {
            if let Some((a, b)) = dimensions {
                return KalkError::IncompatibleDimensions(a, b);
            }
        }
        error
    })?;

    if unit.is_some() {
        if let KalkValue::Number(real, imaginary, _) = result {
            return Ok(KalkValue::Number(real, imaginary, unit.cloned()));
        }
    };

    Ok(result)
}

fn shape(value: &KalkValue) -> String {
    match value {
        KalkValue::Vector(items) => format!("vector of length {}", items.len()),
        KalkValue::Matrix(rows) => {
            format!("{}×{} matrix", rows.len(), rows.first().map_or(0, Vec::len))
        }
        _ => "scalar".into(),
    }
}

fn eval_unary_expr(
    context: &mut Context,
    op: &TokenKind,
    expr: &Expr,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    let num = eval_expr(context, expr, unit)?;

    match op {
        TokenKind::Minus => num.mul(context, KalkValue::from(-1f64)),
        TokenKind::Not => match num {
            KalkValue::Boolean(boolean) => Ok(KalkValue::Boolean(!boolean)),
            _ => Err(KalkError::InvalidOperator),
        },
        TokenKind::Percent => num.div(context, KalkValue::from(100)),
        TokenKind::Exclamation => prelude::special_funcs::factorial(num),
        _ => Err(KalkError::InvalidOperator),
    }
}

fn eval_unit_expr(
    context: &mut Context,
    identifier: &str,
    expr: &Expr,
) -> Result<KalkValue, KalkError> {
    if crate::dimensions::tagged(identifier) {
        #[cfg(feature = "rug")]
        let precision = context.precision;
        #[cfg(not(feature = "rug"))]
        let precision = 53;
        return crate::dimensions::attach(eval_expr(context, expr, None)?, identifier, precision);
    }
    let angle_unit = &context.angle_unit.clone();
    if (identifier == "rad" || identifier == "deg") && angle_unit != identifier {
        return convert_unit(
            context,
            expr,
            Some(&identifier.to_string()),
            Some(angle_unit),
        );
    }

    eval_expr(context, expr, Some(&identifier.to_string()))
}

pub fn convert_unit(
    context: &mut Context,
    expr: &Expr,
    from_unit: Option<&String>,
    to_unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    let (from_unit, to_unit) = if let (Some(from_unit), Some(to_unit)) = (from_unit, to_unit) {
        (from_unit, to_unit)
    } else {
        return Err(KalkError::InvalidUnit);
    };

    if crate::dimensions::tagged(to_unit) {
        return crate::dimensions::convert(eval_expr(context, expr, None)?, from_unit, to_unit);
    }
    if let Some(Stmt::UnitDecl(_, _, unit_def)) =
        context.symbol_table.get_unit(to_unit, from_unit).cloned()
    {
        let saved = context.symbol_table.get_and_remove_var(DECL_UNIT);
        context.symbol_table.insert(Stmt::VarDecl(
            Identifier::from_full_name(DECL_UNIT),
            Box::new(expr.clone()),
        ));
        let result = eval_expr(context, &unit_def, None);
        context.symbol_table.get_and_remove_var(DECL_UNIT);
        if let Some(saved) = saved {
            context.symbol_table.insert(saved);
        }
        if let KalkValue::Number(real, imaginary, _) = result? {
            Ok(KalkValue::Number(real, imaginary, Some(to_unit.clone())))
        } else {
            Err(KalkError::InvalidUnit)
        }
    } else {
        Err(KalkError::InvalidUnit)
    }
}

fn eval_var_expr(
    context: &mut Context,
    identifier: &Identifier,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    #[cfg(feature = "rug")]
    let precision = context.precision;
    #[cfg(not(feature = "rug"))]
    let precision = 0;
    if let Some(value) = prelude::constant_value(&identifier.full_name, precision) {
        return eval_expr(context, &Expr::Preevaluated(value), unit);
    }

    if let Some(sum_variables) = &context.sum_variables {
        let sum_variable = sum_variables
            .iter()
            .rev()
            .find(|x| x.name == identifier.full_name);
        if let Some(sum_variable) = sum_variable {
            return Ok(KalkValue::from(sum_variable.value));
        }
    }

    // Look for the variable in the symbol table
    let var_decl = context
        .symbol_table
        .get_var(identifier.full_name.as_ref() as &str)
        .cloned();
    if let Some(Stmt::VarDecl(_, expr)) = var_decl {
        eval_expr(context, &expr, unit)
    } else {
        Err(KalkError::UndefinedVar(identifier.full_name.clone()))
    }
}

#[allow(unused_variables)]
fn eval_literal_expr(
    context: &mut Context,
    value: KalkFloat,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    #[allow(unused_mut)]
    let mut float = float!(value);
    #[cfg(feature = "rug")]
    float.set_prec(context.precision);

    Ok(KalkValue::Number(float, float!(0), unit.cloned()))
}

fn eval_group_expr(
    context: &mut Context,
    expr: &Expr,
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    eval_expr(context, expr, unit)
}

// Numerical agreement at a higher working precision is a diagnostic only.
fn verify_precision(context: &mut Context, expressions: &[Expr]) -> Result<KalkValue, KalkError> {
    if expressions.is_empty() || expressions.len() > 3 {
        return Err(KalkError::IncorrectAmountOfArguments(
            1,
            "verify_precision".into(),
            expressions.len(),
        ));
    }
    #[cfg(not(feature = "rug"))]
    {
        let _ = context;
        Err(KalkError::EvaluationError(
            "Precision comparison requires the adjustable-precision desktop backend".into(),
        ))
    }
    #[cfg(feature = "rug")]
    {
        use KalkValue::Number;
        let error = |s: &str| KalkError::EvaluationError(s.into());
        if context.precision >= 16_384 {
            return Err(error(
                "Precision comparison requires working precision below 16384 bits",
            ));
        }
        let uint = |ctx: &mut Context, at: usize, default: u32, max: u32| {
            let Some(expr) = expressions.get(at) else {
                return Ok(default);
            };
            let v = eval_expr(ctx, expr, None)?;
            let n = v.to_float();
            if !matches!(&v, Number(_, _, None))
                || v.has_imaginary()
                || !n.is_finite()
                || n < 1.
                || n > max as f64
                || n.clone().fract() != 0.
            {
                return Err(error("Precision options must be positive bounded integers"));
            }
            Ok(n.to_f64() as u32)
        };
        let digits = uint(context, 1, 16, 128)?;
        let attempts = uint(context, 2, 6, 12)?;
        let sample = |precision| {
            let mut symbols = context.symbol_table.clone();
            let mut child = Context::new(&mut symbols, &context.angle_unit, precision, {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    context.timeout
                }
                #[cfg(target_arch = "wasm32")]
                {
                    None
                }
            })
            .set_max_recursion_depth(context.max_recursion_depth);
            #[cfg(not(target_arch = "wasm32"))]
            {
                child.start_time = context.start_time;
                child.interrupt_check = context.interrupt_check;
            }
            child.recursion_depth = context.recursion_depth;
            eval_expr(&mut child, &expressions[0], None)
        };
        let first = sample(context.precision)?;
        let mut previous = first.clone();
        let mut bits = context.precision;
        let mut hops = 0;
        let mut last_distance = None;
        let mut stable = false;
        for _ in 0..attempts {
            if bits >= 16384 {
                break;
            }
            bits = bits.saturating_mul(2).min(16_384);
            let current = sample(bits)?;
            let (Number(a, b, u), Number(c, d, v)) = (&previous, &current) else {
                return Err(error("Precision comparison requires a scalar result"));
            };
            if u != v || !previous.is_finite() || !current.is_finite() {
                return Err(error(
                    "Precision comparison requires finite results with matching units",
                ));
            }
            let delta = (c.clone() - a).hypot(&(d.clone() - b));
            let scale = c.clone().hypot(d).max(&a.clone().hypot(b)).clone();
            let threshold = scale * 10f64.powi(-(digits as i32));
            stable = bits >= digits.saturating_mul(4) && delta <= threshold;
            last_distance = Some(Number(delta, crate::float!(0), u.clone()));
            previous = current;
            hops += 1;
            if stable {
                break;
            }
        }
        let stopping = if stable {
            "successive values agree at the requested relative scale"
        } else {
            "precision or attempt budget exhausted without stability"
        };
        let why = if stable {
            "соседние результаты согласуются в заданном относительном масштабе"
        } else {
            "достигнут лимит точности или числа повторов без стабилизации"
        };
        context.trace=Some((
            format!("Precision verification: {hops} reruns, {bits} bits; {stopping}. Agreement is not a certified error bound."),
            format!("Сравнение точности: повторов {hops}, {bits} бит; {why}. Совпадение не доказывает границу ошибки.")
        ));
        let difference = last_distance.ok_or_else(|| error("Precision comparison did not run"))?;
        Ok(KalkValue::Vector(vec![
            first,
            previous,
            difference,
            KalkValue::from(bits as i64),
        ]))
    }
}

pub(crate) fn eval_fn_call_expr(
    context: &mut Context,
    identifier: &Identifier,
    expressions: &[Expr],
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    if context.recursion_depth > context.max_recursion_depth {
        return Err(KalkError::StackOverflow);
    }

    if identifier.prime_count > 0 {
        context.is_approximation = true;
    }

    if numerical::extensions::supports(&identifier.full_name) {
        context.is_approximation = true;
        let name = identifier.full_name.as_str();
        let value = numerical::extensions::call(context, name, expressions)?;
        if let KalkValue::Vector(fields) = &value {
            let raw = |idx: usize| {
                fields
                    .get(idx)
                    .map(KalkValue::to_string_big)
                    .unwrap_or_default()
            };
            if name == "ode_info" && fields.len() == 5 {
                let (err, eval, accepted, rejected) = (raw(1), raw(2), raw(3), raw(4));
                context.trace=Some((
                    format!("Adaptive Runge–Kutta: RHS evaluations {eval}, accepted steps {accepted}, rejected steps {rejected}; estimated accumulated local error {err}. Target endpoint reached."),
                    format!("Адаптивный метод Рунге — Кутты: вычислений правой части {eval}, принятых шагов {accepted}, отклонённых {rejected}; оценка суммарной локальной ошибки {err}. Конечная точка достигнута.")
                ));
            } else if name == "integrate_info" && fields.len() == 4 {
                let (err, eval) = (raw(1), raw(2));
                context.trace=Some((
                    format!("Adaptive quadrature: {eval} evaluations; estimated absolute error {err}. Stopped at the numerical tolerance."),
                    format!("Адаптивная квадратура: вычислений {eval}; оценка абсолютной ошибки {err}. Остановка по численному допуску.")
                ));
            }
        }
        return Ok(value);
    }

    if let Some(builtin) = prelude::everyday::lookup(&identifier.full_name) {
        let n = builtin.arity();
        if expressions.len() != n {
            return Err(KalkError::IncorrectAmountOfArguments(
                n,
                identifier.full_name.clone(),
                expressions.len(),
            ));
        }
        context.is_approximation |= matches!(
            identifier.full_name.as_str(),
            "lu" | "qr"
                | "cholesky"
                | "svd"
                | "pinv"
                | "charpoly"
                | "matnorms"
                | "matcond"
                | "leastsq"
                | "linsolve_method"
                | "eigencheck"
                | "eigh"
                | "sparsemv"
                | "tridisolve"
                | "linregress"
                | "polyroots"
                | "normal_pdf"
                | "normal_cdf"
                | "normal_quantile"
                | "binomial_pmf"
                | "binomial_cdf"
                | "seeded_uniform"
        );
        return builtin.call(|index| eval_expr(context, &expressions[index], None));
    }

    // Special functions
    match identifier.full_name.as_ref() {
        "sum" | "prod" => {
            // If loop, eg. sum(k=1, 100, k)
            if let Some(Expr::Binary(left, TokenKind::Equals, right)) = expressions.first() {
                if let Expr::Var(var_identifier) = &**left {
                    // Make sure exactly 3 arguments were supplied.
                    if expressions.len() != 3 {
                        return Err(KalkError::IncorrectAmountOfArguments(
                            3,
                            "sum/prod".into(),
                            expressions.len(),
                        ));
                    }

                    //(var_identifier.pure_name.as_ref(), &**right);
                    return eval_loop(
                        context,
                        identifier,
                        &var_identifier.full_name,
                        right,
                        &expressions[1],
                        &expressions[2],
                        unit.cloned(),
                    );
                }
            }
        }
        "roots" | "rootcheck" | "integratecheck" => {
            context.is_approximation = true;
            return match identifier.full_name.as_str() {
                "roots" => numerical::roots(context, expressions),
                "rootcheck" => numerical::root_check(context, expressions),
                _ => numerical::integrate_check(context, expressions),
            };
        }
        "verify_precision" => {
            context.is_approximation = true;
            return verify_precision(context, expressions);
        }
        "assert" => {
            if expressions.len() != 1 {
                return Err(KalkError::IncorrectAmountOfArguments(
                    1,
                    "assert".into(),
                    expressions.len(),
                ));
            }
            return match eval_expr(context, &expressions[0], None)? {
                KalkValue::Boolean(true) => Ok(KalkValue::Boolean(true)),
                KalkValue::Boolean(false) => {
                    Err(KalkError::EvaluationError("Assertion failed.".into()))
                }
                _ => Err(KalkError::EvaluationError(
                    "assert expects a Boolean condition.".into(),
                )),
            };
        }
        "linresidual" => {
            if expressions.len() != 3 {
                return Err(KalkError::IncorrectAmountOfArguments(
                    3,
                    "linresidual".into(),
                    expressions.len(),
                ));
            }
            context.is_approximation = true;
            let matrix = eval_expr(context, &expressions[0], None)?;
            let solution = eval_expr(context, &expressions[1], None)?;
            let rhs = eval_expr(context, &expressions[2], None)?;
            return prelude::matrix_methods::linresidual(matrix, solution, rhs);
        }
        "gaussquad" => {
            context.is_approximation = true;
            return quadrature::gaussquad(context, expressions);
        }
        "contourint" => {
            context.is_approximation = true;
            return quadrature::contourint(context, expressions);
        }
        "integrate" => {
            context.is_approximation = true;

            return match expressions.len() {
                3 => numerical::integrate_with_unknown_variable(
                    context,
                    &expressions[0],
                    &expressions[1],
                    &expressions[2],
                ),
                4 => numerical::integrate(
                    context,
                    &expressions[0],
                    &expressions[1],
                    &expressions[2],
                    if let Expr::Var(integration_variable) = &expressions[3] {
                        integration_variable
                            .full_name
                            .strip_prefix('d')
                            .filter(|name| !name.is_empty())
                            .ok_or(KalkError::ExpectedDx)?
                    } else {
                        return Err(KalkError::ExpectedDx);
                    },
                ),
                _ => Err(KalkError::IncorrectAmountOfArguments(
                    3,
                    "integrate".into(),
                    expressions.len(),
                )),
            };
        }
        _ => (),
    }

    // Prelude vector function
    if prelude::is_vector_func(&identifier.full_name) {
        let mut values = Vec::new();
        for expression in expressions {
            let value = eval_expr(context, expression, None)?;
            if expressions.len() == 1 {
                if let KalkValue::Vector(internal_values) = value {
                    values = internal_values;
                    break;
                }
            }

            values.push(value);
        }

        return prelude::call_vector_func(&identifier.full_name, KalkValue::Vector(values))
            .unwrap_or_else(|| Ok(KalkValue::nan()));
    }

    // Prelude
    let prelude_func = match expressions.len() {
        1 => {
            let x = eval_expr(context, &expressions[0], None)?;
            if identifier.prime_count > 0 {
                return numerical::derive_func(context, identifier, x);
            } else {
                prelude::call_unary_func(
                    context,
                    &identifier.full_name,
                    x,
                    &context.angle_unit.clone(),
                )
            }
        }
        2 => {
            let x = eval_expr(context, &expressions[0], None)?;
            let y = eval_expr(context, &expressions[1], None)?;
            prelude::call_binary_func(
                context,
                &identifier.full_name,
                x,
                y,
                &context.angle_unit.clone(),
            )
        }
        _ => None,
    };

    if let Some((result, _)) = prelude_func {
        context.is_approximation |= matches!(
            identifier.full_name.as_str(),
            "lambertw"
                | "polylog"
                | "beta_dirichlet"
                | "zetazero"
                | "loggamma"
                | "erf"
                | "erfc"
                | "erfinv"
                | "rref"
                | "rref_steps"
                | "linsolve_info"
                | "rref_ops"
                | "orthogonalize"
        );
        let takes_matrix = matches!(
            identifier.full_name.as_str(),
            "rref" | "rref_steps" | "rref_ops" | "orthogonalize"
        );
        if result.is_err() && expressions.len() == 1 && !takes_matrix {
            let x = eval_expr(context, &expressions[0], None)?;

            // If a vector/matrix was given, call the function on every item
            // in the vector/matrix.
            if let KalkValue::Vector(values) = x {
                let mut new_values = Vec::new();
                let mut success = true;
                for value in values {
                    if let Some(result) = prelude::call_unary_func(
                        context,
                        &identifier.full_name,
                        value,
                        &context.angle_unit.clone(),
                    ) {
                        new_values.push(result.0?);
                    } else {
                        success = false;
                        break;
                    }
                }

                if success {
                    return Ok(KalkValue::Vector(new_values));
                }
            } else if let KalkValue::Matrix(rows) = x {
                let mut new_rows = Vec::new();
                let mut success = true;
                for row in rows {
                    let mut new_row = Vec::new();
                    for value in row {
                        if let Some(result) = prelude::call_unary_func(
                            context,
                            &identifier.full_name,
                            value,
                            &context.angle_unit.clone(),
                        ) {
                            new_row.push(result.0?);
                        } else {
                            success = false;
                            break;
                        }
                    }

                    new_rows.push(new_row);
                }

                if success {
                    return Ok(KalkValue::Matrix(new_rows));
                }
            }
        }

        return result;
    }

    // Symbol Table
    let stmt_definition = context.symbol_table.get_fn(&identifier.full_name).cloned();

    match stmt_definition {
        Some(Stmt::FnDecl(_, arguments, fn_body)) => {
            if arguments.len() != expressions.len() {
                return Err(KalkError::IncorrectAmountOfArguments(
                    arguments.len(),
                    identifier.full_name.clone(),
                    expressions.len(),
                ));
            }

            // Initialise the arguments as their own variables.
            let mut new_argument_values = Vec::new();
            for (i, argument) in arguments.iter().enumerate() {
                let argument_identifier = if argument.contains('-') {
                    let identifier_parts: Vec<&str> = argument.split('-').collect();
                    Identifier::parameter_from_name(identifier_parts[1], identifier_parts[0])
                } else {
                    Identifier::from_full_name(argument)
                };
                let var_decl = Stmt::VarDecl(
                    argument_identifier,
                    Box::new(Expr::Preevaluated(eval_expr(
                        context,
                        &expressions[i],
                        None,
                    )?)),
                );

                // Don't set these values just yet,
                // to avoid affecting the value of arguments
                // during recursion.
                new_argument_values.push((argument, var_decl));
            }

            let mut old_argument_values = Vec::new();
            for (name, value) in new_argument_values {
                // Save the original argument values,
                // so that they can be reverted to after
                // the function call is evaluated.
                // This is necessary since recursive
                // function calls have the same argument names.
                old_argument_values.push((name, context.symbol_table.get_and_remove_var(name)));

                // Now set the new variable value
                eval_stmt(context, &value)?;
            }

            let fn_value = eval_expr(context, &fn_body, unit);

            // Revert to original argument values
            for (name, old_argument_value) in old_argument_values {
                context.symbol_table.get_and_remove_var(name);
                if let Some(old_argument_value) = old_argument_value {
                    context.symbol_table.insert(old_argument_value);
                }
            }

            fn_value
        }
        _ => Err(KalkError::UndefinedFn(identifier.full_name.clone())),
    }
}

fn eval_loop(
    context: &mut Context,
    identifier: &Identifier,
    var_name: &str,
    start_expr: &Expr,
    end_expr: &Expr,
    expression: &Expr,
    unit: Option<String>,
) -> Result<KalkValue, KalkError> {
    let description = "a finite, unitless integer loop bound between −(2^53−1) and 2^53−1";
    let start = integer_loop_bound(eval_expr(context, start_expr, None)?, description)?;
    let end = integer_loop_bound(eval_expr(context, end_expr, None)?, description)?;
    let is_sum = identifier.full_name == "sum";
    if start > end {
        return Ok(KalkValue::Number(
            float!(if is_sum { 0 } else { 1 }),
            float!(0),
            unit,
        ));
    }

    context
        .sum_variables
        .get_or_insert_with(Vec::new)
        .push(SumVar {
            name: var_name.into(),
            value: start,
        });
    let result = (|| {
        let mut total: Option<KalkValue> = None;
        for n in start..=end {
            context
                .sum_variables
                .as_mut()
                .unwrap()
                .last_mut()
                .unwrap()
                .value = n;
            let value = eval_expr(context, expression, None)?;
            if matches!(value, KalkValue::Boolean(_)) {
                return Err(KalkError::Expected("a numeric sum/product term".into()));
            }
            total = Some(match total {
                Some(previous) if is_sum => previous.add(context, value)?,
                Some(previous) => previous.mul(context, value)?,
                None => value,
            });
        }
        Ok(match total.unwrap() {
            KalkValue::Number(real, imaginary, existing) => {
                KalkValue::Number(real, imaginary, unit.or(existing))
            }
            value => value,
        })
    })();
    context.sum_variables.as_mut().unwrap().pop();
    result
}

fn real_loop_bound(value: KalkValue, description: &str) -> Result<KalkFloat, KalkError> {
    match value {
        KalkValue::Number(real, imaginary, None)
            if imaginary == 0.0
                && real.is_finite()
                && real >= -9_007_199_254_740_991.0
                && real <= 9_007_199_254_740_991.0 =>
        {
            Ok(real)
        }
        _ => Err(KalkError::Expected(description.into())),
    }
}

fn integer_loop_bound(value: KalkValue, description: &str) -> Result<i128, KalkError> {
    let real = real_loop_bound(value, description)?;
    if real.clone().fract() != 0.0 {
        return Err(KalkError::Expected(description.into()));
    }
    #[cfg(feature = "rug")]
    let real = real.to_f64();
    Ok(real as i128)
}

fn eval_piecewise(
    context: &mut Context,
    pieces: &[crate::ast::ConditionalPiece],
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    for piece in pieces {
        if let KalkValue::Boolean(condition_is_true) = eval_expr(context, &piece.condition, unit)? {
            if condition_is_true {
                return eval_expr(context, &piece.expr, unit);
            }
        }
    }

    Err(KalkError::PiecewiseConditionsAreFalse)
}

fn eval_vector(context: &mut Context, values: &[Expr]) -> Result<KalkValue, KalkError> {
    let mut eval_values = Vec::new();
    for value in values {
        eval_values.push(eval_expr(context, value, None)?);
    }

    Ok(KalkValue::Vector(eval_values))
}

fn eval_matrix(context: &mut Context, rows: &[Vec<Expr>]) -> Result<KalkValue, KalkError> {
    let mut eval_rows = Vec::new();
    for row in rows {
        let mut eval_row = Vec::new();
        for value in row {
            eval_row.push(eval_expr(context, value, None)?)
        }

        eval_rows.push(eval_row);
    }

    Ok(KalkValue::Matrix(eval_rows))
}

fn eval_indexer(
    context: &mut Context,
    var: &Expr,
    index_expressions: &[Expr],
    unit: Option<&String>,
) -> Result<KalkValue, KalkError> {
    let var_value = eval_expr(context, var, unit)?;
    match var_value {
        KalkValue::Vector(values) => {
            if index_expressions.len() != 1 {
                return Err(KalkError::IncorrectAmountOfIndexes(
                    index_expressions.len(),
                    1,
                ));
            }

            let index = as_indices(context, index_expressions)?[0];
            if let Some(value) = values.get(index - 1) {
                Ok(value.clone())
            } else {
                Err(KalkError::ItemOfIndexDoesNotExist(vec![index]))
            }
        }
        KalkValue::Matrix(rows) => {
            let indices = as_indices(context, index_expressions)?;
            if indices.len() == 1 {
                let row_index = indices[0];
                return if let Some(row) = rows.get(row_index - 1) {
                    Ok(KalkValue::Vector(row.clone()))
                } else {
                    Err(KalkError::ItemOfIndexDoesNotExist(vec![row_index]))
                };
            }

            if indices.len() != 2 {
                return Err(KalkError::IncorrectAmountOfIndexes(indices.len(), 2));
            }

            let row_index = indices[0];
            let column_index = indices[1];
            if row_index == 0 || column_index == 0 {
                return Err(KalkError::ItemOfIndexDoesNotExist(vec![
                    row_index,
                    column_index,
                ]));
            }

            if let Some(row) = rows.get(row_index - 1) {
                if let Some(value) = row.get(column_index - 1) {
                    return Ok(value.clone());
                }
            }

            Err(KalkError::ItemOfIndexDoesNotExist(vec![
                row_index,
                column_index,
            ]))
        }
        _ => Err(KalkError::CanOnlyIndexX),
    }
}

fn as_indices(context: &mut Context, expressions: &[Expr]) -> Result<Vec<usize>, KalkError> {
    let mut indices = Vec::new();
    for expr in expressions {
        let value = eval_expr(context, expr, None)?;
        if value.has_imaginary() {
            return Err(KalkError::CannotIndexByImaginary);
        }

        let index = integer_loop_bound(value, "a positive, unitless integer index")?;
        let index = usize::try_from(index)
            .ok()
            .filter(|&index| index > 0)
            .ok_or_else(|| KalkError::Expected("a positive, unitless integer index".into()))?;
        indices.push(index);
    }

    Ok(indices)
}

fn eval_comprehension(
    context: &mut Context,
    left: &Expr,
    conditions: &[Expr],
    vars: &[RangedVar],
) -> Result<Vec<KalkValue>, KalkError> {
    let mut values = Vec::new();
    let mut all_requirements = Vec::new();
    for condition in conditions {
        let needed = vars
            .iter()
            .rposition(|var| crate::ast::references_variable(condition, &var.name));
        all_requirements.push(needed.map_or(0, |index| index + 1));
    }
    eval_comprehension_at(
        context,
        left,
        conditions,
        vars,
        &all_requirements,
        0,
        &mut values,
    )?;
    Ok(values)
}

fn eval_comprehension_at(
    context: &mut Context,
    left: &Expr,
    mut conditions: &[Expr],
    vars: &[RangedVar],
    mut requirements: &[usize],
    depth: usize,
    values: &mut Vec<KalkValue>,
) -> Result<(), KalkError> {
    while requirements
        .first()
        .is_some_and(|&required| required <= depth)
    {
        match eval_expr(context, &conditions[0], None)? {
            KalkValue::Boolean(true) => {}
            KalkValue::Boolean(false) => return Ok(()),
            _ => {
                return Err(KalkError::InvalidComprehension(
                    "all conditions must be Boolean".into(),
                ))
            }
        }
        conditions = &conditions[1..];
        requirements = &requirements[1..];
    }
    let Some((var, remaining)) = vars.split_first() else {
        values.push(eval_expr(context, left, None)?);
        return Ok(());
    };

    let description = "finite, real, unitless comprehension bounds within ±(2^53−1)";
    let min = real_loop_bound(eval_expr(context, &var.min, None)?, description)?;
    let max = real_loop_bound(eval_expr(context, &var.max, None)?, description)?;
    let min = if var.strict_min {
        min.floor() + 1.0
    } else {
        min.ceil()
    };
    let max = if var.strict_max {
        max.ceil()
    } else {
        max.floor() + 1.0
    };
    #[cfg(feature = "rug")]
    let (min, max) = (min.to_f64(), max.to_f64());

    let saved = context.symbol_table.get_and_remove_var(&var.name);
    let result = (|| {
        for index in (min as i128)..(max as i128) {
            context.symbol_table.set(Stmt::VarDecl(
                Identifier::from_full_name(&var.name),
                Box::new(Expr::Preevaluated(KalkValue::from(index))),
            ));
            eval_comprehension_at(
                context,
                left,
                conditions,
                remaining,
                requirements,
                depth + 1,
                values,
            )?;
        }
        Ok(())
    })();

    context.symbol_table.get_and_remove_var(&var.name);
    if let Some(saved) = saved {
        context.symbol_table.insert(saved);
    }
    result
}

fn eval_equation(
    context: &mut Context,
    left: &Expr,
    right: &Expr,
    unknown_var: &Identifier,
) -> Result<KalkValue, KalkError> {
    context.is_approximation = true;
    context.equation_variable = Some(unknown_var.full_name.clone());

    let expr = Expr::Binary(
        Box::new(left.clone()),
        TokenKind::Minus,
        Box::new(right.clone()),
    );
    numerical::find_root(context, &expr, &unknown_var.full_name)
}

/// Solve a system of equations using the Newton-Raphson method
///
/// # Arguments
/// * `context` - The evaluation context
/// * `equations` - Vector of equation pairs (left side, right side)
/// * `variables` - Vector of variables to solve for
///
/// # Returns
/// * Ok(KalkValue::Vector) containing the solution values
/// * Err(KalkError::UnableToSolveEquation) if solving fails
fn eval_equation_system(
    context: &mut Context,
    equations: Vec<(Box<Expr>, Box<Expr>)>,
    variables: Vec<Identifier>,
) -> Result<KalkValue, KalkError> {
    context.is_approximation = true;
    context.equation_system_vars = Some(variables.iter().map(|v| v.full_name.clone()).collect());

    numerical::solve_equation_system(context, equations, variables)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::TokenKind::*;
    use crate::test_helpers::*;
    use test_case::test_case;

    lazy_static::lazy_static! {
        static ref DEG_RAD_UNIT: Stmt = unit_decl(
            "deg",
            "rad",
            binary(
                binary(
                    var(crate::parser::DECL_UNIT),
                    TokenKind::Star,
                    f64_to_float_literal(180f64),
                ),
                TokenKind::Slash,
                var("pi"),
            ),
        );
        static ref RAD_DEG_UNIT: Stmt = unit_decl(
            "rad",
            "deg",
            binary(
                binary(var(crate::parser::DECL_UNIT), TokenKind::Star, var("pi")),
                TokenKind::Slash,
                f64_to_float_literal(180f64),
            ),
        );
    }

    fn interpret_with_unit(stmt: Stmt) -> Result<Option<CalculationResult>, KalkError> {
        let mut symbol_table = SymbolTable::new();
        symbol_table
            .insert(DEG_RAD_UNIT.clone())
            .insert(RAD_DEG_UNIT.clone());

        context(&mut symbol_table, "rad").interpret(vec![stmt])
    }

    fn interpret(stmt: Stmt) -> Result<Option<KalkValue>, KalkError> {
        if let Some(result) = interpret_with_unit(stmt)? {
            Ok(Some(result.get_value()))
        } else {
            Ok(None)
        }
    }

    #[cfg(feature = "rug")]
    fn context<'a>(symbol_table: &'a mut SymbolTable, angle_unit: &str) -> Context<'a> {
        Context::new(symbol_table, angle_unit, 63, None)
    }

    #[cfg(not(feature = "rug"))]
    fn context<'a>(symbol_table: &'a mut SymbolTable, angle_unit: &str) -> Context<'a> {
        Context::new(symbol_table, angle_unit, None)
    }

    fn cmp(x: KalkValue, y: f64) -> bool {
        (x.to_f64() - y).abs() < 0.0001
    }

    fn bool(x: &KalkValue) -> bool {
        if let KalkValue::Boolean(boolean_value) = x {
            *boolean_value
        } else {
            false
        }
    }

    #[test]
    fn test_literal() {
        let stmt = Stmt::Expr(f64_to_float_literal(1f64));

        assert_eq!(interpret(stmt).unwrap().unwrap().to_f64(), 1f64);
    }

    #[test]
    fn test_binary() {
        let add = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Plus,
            f64_to_float_literal(3f64),
        ));
        let sub = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Minus,
            f64_to_float_literal(3f64),
        ));
        let mul = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Star,
            f64_to_float_literal(3f64),
        ));
        let div = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Slash,
            f64_to_float_literal(4f64),
        ));
        let pow = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Power,
            f64_to_float_literal(3f64),
        ));
        let equals = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            Equals,
            f64_to_float_literal(3f64),
        ));
        let not_equals = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            NotEquals,
            f64_to_float_literal(3f64),
        ));
        let greater_than = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            GreaterThan,
            f64_to_float_literal(3f64),
        ));
        let less_than = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            LessThan,
            f64_to_float_literal(3f64),
        ));
        let greater_or_equals = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            GreaterOrEquals,
            f64_to_float_literal(3f64),
        ));
        let less_or_equals = Stmt::Expr(binary(
            f64_to_float_literal(2f64),
            LessOrEquals,
            f64_to_float_literal(3f64),
        ));

        assert_eq!(interpret(add).unwrap().unwrap().to_f64(), 5f64);
        assert_eq!(interpret(sub).unwrap().unwrap().to_f64(), -1f64);
        assert_eq!(interpret(mul).unwrap().unwrap().to_f64(), 6f64);
        assert_eq!(interpret(div).unwrap().unwrap().to_f64(), 0.5f64);
        assert_eq!(interpret(pow).unwrap().unwrap().to_f64(), 8f64);

        let result = interpret(equals).unwrap().unwrap();
        assert!(!bool(&result));
        assert!(result.to_f64().is_nan());

        let result = interpret(not_equals).unwrap().unwrap();
        assert!(bool(&result));
        assert!(result.to_f64().is_nan());

        let result = interpret(greater_than).unwrap().unwrap();
        assert!(!bool(&result));
        assert!(result.to_f64().is_nan());

        let result = interpret(less_than).unwrap().unwrap();
        assert!(bool(&result));
        assert!(result.to_f64().is_nan());

        let result = interpret(greater_or_equals).unwrap().unwrap();
        assert!(!bool(&result));
        assert!(result.to_f64().is_nan());

        let result = interpret(less_or_equals).unwrap().unwrap();
        assert!(bool(&result));
        assert!(result.to_f64().is_nan());
    }

    #[test]
    fn test_percent() {
        let stmt = Stmt::Expr(binary(
            f64_to_float_literal(5f64),
            Percent,
            group(binary(
                f64_to_float_literal(3f64),
                Plus,
                unary(Percent, f64_to_float_literal(2f64)),
            )),
        ));

        assert!(cmp(interpret(stmt).unwrap().unwrap(), 1.94f64));
    }

    #[test]
    fn test_unary() {
        let neg = Stmt::Expr(unary(Minus, f64_to_float_literal(1f64)));
        let fact = Stmt::Expr(unary(Exclamation, f64_to_float_literal(5f64)));

        assert_eq!(interpret(neg).unwrap().unwrap().to_f64(), -1f64);
        assert_eq!(interpret(fact).unwrap().unwrap().to_f64(), 120f64);
    }

    #[test]
    fn test_angle_units() {
        let rad_explicit = Stmt::Expr(fn_call(
            "sin",
            vec![*unit("rad", f64_to_float_literal(1f64))],
        ));
        let deg_explicit = Stmt::Expr(fn_call(
            "sin",
            vec![*unit("deg", f64_to_float_literal(1f64))],
        ));
        let implicit = Stmt::Expr(fn_call("sin", vec![*f64_to_float_literal(1f64)]));

        assert!(cmp(interpret(rad_explicit).unwrap().unwrap(), 0.84147098));
        assert!(cmp(interpret(deg_explicit).unwrap().unwrap(), 0.01745240));

        let mut rad_symbol_table = SymbolTable::new();
        rad_symbol_table
            .insert(DEG_RAD_UNIT.clone())
            .insert(RAD_DEG_UNIT.clone());
        let mut deg_symbol_table = SymbolTable::new();
        deg_symbol_table
            .insert(DEG_RAD_UNIT.clone())
            .insert(RAD_DEG_UNIT.clone());
        let mut rad_context = context(&mut rad_symbol_table, "rad");
        let mut deg_context = context(&mut deg_symbol_table, "deg");

        assert!(cmp(
            rad_context
                .interpret(vec![implicit.clone()])
                .unwrap()
                .unwrap()
                .get_value(),
            0.84147098
        ));
        assert!(cmp(
            deg_context
                .interpret(vec![implicit])
                .unwrap()
                .unwrap()
                .get_value(),
            0.01745240
        ));
    }

    #[test]
    fn test_var() {
        let stmt = Stmt::Expr(var("x"));

        // Prepare by inserting a variable declaration in the symbol table.
        let mut symbol_table = SymbolTable::new();
        symbol_table.insert(var_decl("x", f64_to_float_literal(1f64)));

        let mut context = context(&mut symbol_table, "rad");
        assert_eq!(
            context.interpret(vec![stmt]).unwrap().unwrap().to_f64(),
            1f64
        );
    }

    #[test]
    fn test_undefined_var() {
        let stmt = Stmt::Expr(var("x"));

        assert_eq!(
            interpret(stmt),
            Err(KalkError::UndefinedVar(String::from("x")))
        );
    }

    #[test]
    fn test_var_decl() {
        let stmt = var_decl("x", f64_to_float_literal(1f64));
        let mut symbol_table = SymbolTable::new();
        context(&mut symbol_table, "rad")
            .interpret(vec![stmt])
            .unwrap();

        assert!(symbol_table.contains_var("x"));
    }

    #[test]
    fn test_fn() {
        let stmt = Stmt::Expr(fn_call("f", vec![*f64_to_float_literal(1f64)]));

        // Prepare by inserting a variable declaration in the symbol table.
        let mut symbol_table = SymbolTable::new();
        symbol_table.insert(fn_decl(
            "f",
            vec![String::from("x")],
            binary(var("x"), TokenKind::Plus, f64_to_float_literal(2f64)),
        ));

        let mut context = context(&mut symbol_table, "rad");
        assert_eq!(
            context.interpret(vec![stmt]).unwrap().unwrap().to_f64(),
            3f64
        );
    }

    #[test]
    fn test_undefined_fn() {
        let stmt = Stmt::Expr(fn_call("f", vec![*f64_to_float_literal(1f64)]));

        assert_eq!(
            interpret(stmt),
            Err(KalkError::UndefinedFn(String::from("f")))
        );
    }

    #[test_case(1f64, 2f64, 9f64)]
    fn test_sum_fn(start: f64, to: f64, result: f64) {
        let stmt = Stmt::Expr(fn_call(
            "sum",
            vec![
                *binary(var("n"), TokenKind::Equals, f64_to_float_literal(start)),
                *f64_to_float_literal(to),
                *binary(var("n"), TokenKind::Plus, f64_to_float_literal(3f64)),
            ],
        ));

        assert_eq!(interpret(stmt).unwrap().unwrap().to_f64(), result);
    }

    #[test]
    fn test_integrate_fn() {
        let stmt = Stmt::Expr(fn_call(
            "integrate",
            vec![
                *f64_to_float_literal(2f64),
                *f64_to_float_literal(4f64),
                *binary(
                    binary(var("x"), TokenKind::Power, f64_to_float_literal(3f64)),
                    TokenKind::Star,
                    var("dx"),
                ),
            ],
        ));

        assert!((interpret(stmt).unwrap().unwrap().to_f64() - 60f64).abs() < 0.001f64);
    }
}
