use std::collections::HashSet;

use crate::{
    ast::{ConditionalPiece, Expr, Identifier, RangedVar, Stmt},
    errors::KalkError,
    float, interpreter, inverter,
    lexer::TokenKind,
    parser, prelude,
    symbol_table::SymbolTable,
};

pub(crate) struct Context<'a> {
    pub(crate) symbol_table: &'a mut SymbolTable,
    local_variables: Vec<(String, String)>,
    current_function_name: Option<String>,
    current_function_parameters: Option<Vec<String>>,
    equation_variable: Option<String>,
    in_integral: bool,
    in_unit_decl: bool,
    in_conditional: bool,
    in_equation: bool,
}

pub(crate) fn analyse_stmt(
    symbol_table: &mut SymbolTable,
    statement: Stmt,
) -> Result<Stmt, KalkError> {
    let mut context = Context {
        symbol_table,
        local_variables: Vec::new(),
        current_function_name: None,
        current_function_parameters: None,
        equation_variable: None,
        in_integral: false,
        in_unit_decl: false,
        in_conditional: false,
        in_equation: false,
    };

    Ok(match statement {
        Stmt::VarDecl(identifier, value) => {
            let var_decl = Stmt::VarDecl(identifier, Box::new(analyse_expr(&mut context, *value)?));
            context.symbol_table.insert(var_decl.clone());

            var_decl
        }
        Stmt::FnDecl(identifier, parameters, body) => {
            context.current_function_name = Some(identifier.pure_name.clone());
            context.current_function_parameters = Some(parameters.clone());
            let fn_decl = Stmt::FnDecl(
                identifier,
                parameters,
                Box::new(analyse_expr(&mut context, *body)?),
            );
            context.symbol_table.insert(fn_decl.clone());
            context.current_function_name = None;
            context.current_function_parameters = None;

            fn_decl
        }
        Stmt::UnitDecl(identifier, unit, value) => {
            context.in_unit_decl = true;
            let result = Stmt::UnitDecl(
                identifier,
                unit,
                Box::new(analyse_expr(&mut context, *value)?),
            );
            context.in_unit_decl = false;

            result
        }
        Stmt::Expr(value) => analyse_stmt_expr(&mut context, *value)?,
    })
}

fn analyse_stmt_expr(context: &mut Context, value: Expr) -> Result<Stmt, KalkError> {
    Ok(
        if let Expr::Binary(left, TokenKind::Equals, right) = value {
            match *left {
                Expr::FnCall(identifier, arguments)
                    if !prelude::is_prelude_func(&identifier.full_name) =>
                {
                    // First loop through with a reference
                    // to arguments, to be able to back-track if
                    // one of the arguments can't be made into a parameter.
                    if identifier.prime_count != 0
                        || arguments
                            .iter()
                            .any(|argument| !matches!(argument, Expr::Var(_)))
                    {
                        // Analyse as 0f64 + fn_call = right so that
                        // it won't come here again.
                        return analyse_stmt_expr(
                            context,
                            Expr::Binary(
                                Box::new(Expr::Binary(
                                    Box::new(Expr::Literal(float!(0f64))),
                                    TokenKind::Plus,
                                    Box::new(Expr::FnCall(identifier, arguments)),
                                )),
                                TokenKind::Equals,
                                right,
                            ),
                        );
                    }

                    let mut parameters = Vec::new();
                    for argument in arguments {
                        if let Expr::Var(parameter_identifier) = argument {
                            parameters.push(parameter_identifier.full_name);
                        } else {
                            unreachable!()
                        }
                    }

                    let fn_decl = Stmt::FnDecl(identifier, parameters, right);
                    context.symbol_table.insert(fn_decl.clone());

                    fn_decl
                }
                Expr::Var(identifier) if !context.in_conditional => {
                    if prelude::is_constant(&identifier.full_name) {
                        return Err(KalkError::UnableToOverrideConstant(identifier.pure_name));
                    }
                    // Resolve lexical bindings before checking for recursion: a
                    // same-named loop/comprehension binder is not the declaration.
                    // A not-yet-defined multiletter name would otherwise split
                    // into implicit multiplication before the reference check.
                    let new_name = !context.symbol_table.contains_var(&identifier.full_name);
                    if new_name {
                        context.symbol_table.insert(Stmt::VarDecl(
                            identifier.clone(),
                            Box::new(Expr::Literal(float!(0))),
                        ));
                    }
                    let analysed = analyse_expr(context, *right);
                    if new_name {
                        context
                            .symbol_table
                            .get_and_remove_var(&identifier.full_name);
                    }
                    let analysed = analysed?;
                    if inverter::contains_var(
                        context.symbol_table,
                        &analysed,
                        &identifier.full_name,
                    ) || crate::ast::references_variable(&analysed, &identifier.full_name)
                    {
                        return Err(KalkError::VariableReferencesItself);
                    }
                    let result = Stmt::VarDecl(identifier, Box::new(analysed));
                    context.symbol_table.insert(result.clone());

                    result
                }
                _ => Stmt::Expr(Box::new(analyse_expr(
                    context,
                    Expr::Binary(left, TokenKind::Equals, right),
                )?)),
            }
        } else {
            Stmt::Expr(Box::new(analyse_expr(context, value)?))
        },
    )
}

pub fn is_fn_decl(expr: &Expr) -> Result<Option<(Identifier, Vec<String>)>, KalkError> {
    let Expr::Binary(left, TokenKind::Star, right) = expr else {
        return Ok(None);
    };
    let Expr::Var(identifier) = &**left else {
        return Ok(None);
    };
    if identifier.prime_count != 0 || prelude::is_prelude_func(&identifier.full_name) {
        return Ok(None);
    }
    let expressions: Vec<_> = match &**right {
        Expr::Vector(expressions) => expressions.iter().collect(),
        Expr::Group(expr) => vec![&**expr],
        _ => return Ok(None),
    };
    let mut parameters = Vec::new();
    for expression in expressions {
        let Expr::Var(argument) = expression else {
            return Err(KalkError::Expected(
                "a variable for each function parameter".into(),
            ));
        };
        let parameter = Identifier::parameter_from_name(&argument.full_name, &identifier.pure_name);
        if argument.prime_count != 0 || parameters.contains(&parameter.full_name) {
            return Err(KalkError::Expected(
                "distinct, unprimed function parameters".into(),
            ));
        }
        parameters.push(parameter.full_name);
    }
    Ok(Some((identifier.clone(), parameters)))
}

fn analyse_expr(context: &mut Context, expr: Expr) -> Result<Expr, KalkError> {
    Ok(match expr {
        Expr::Binary(left, op, right) => analyse_binary(context, *left, op, *right)?,
        Expr::Unary(op, value) => Expr::Unary(op, Box::new(analyse_expr(context, *value)?)),
        Expr::Unit(name, value) => Expr::Unit(name, Box::new(analyse_expr(context, *value)?)),
        Expr::Var(identifier) => analyse_var(context, identifier, None, None)?,
        Expr::Group(value) => Expr::Group(Box::new(analyse_expr(context, *value)?)),
        Expr::FnCall(identifier, arguments) => analyse_fn(context, identifier, arguments)?,
        Expr::Literal(_) | Expr::Boolean(_) => expr,
        Expr::Piecewise(pieces) => {
            let mut analysed_pieces = Vec::new();
            for piece in pieces {
                context.in_conditional = true;
                let condition = analyse_expr(context, piece.condition)?;
                context.in_conditional = false;

                analysed_pieces.push(ConditionalPiece {
                    condition,
                    expr: analyse_expr(context, piece.expr)?,
                });
            }

            Expr::Piecewise(analysed_pieces)
        }
        Expr::Vector(values) => {
            let mut analysed_values = Vec::new();
            for value in values {
                analysed_values.push(analyse_expr(context, value)?);
            }

            if analysed_values.len() == 1
                && matches!(analysed_values[0], Expr::Comprehension(_, _, _))
            {
                analysed_values.pop().unwrap()
            } else if is_equation_or_binary_equation(&analysed_values) {
                let mut equations = Vec::new();
                let mut variables = Vec::new();
                let mut seen_vars = std::collections::HashSet::new();

                for value in analysed_values {
                    match value {
                        Expr::Equation(left, right, _) => {
                            extract_equation_vars(&left, &mut seen_vars, context);
                            extract_equation_vars(&right, &mut seen_vars, context);
                            equations.push((left.clone(), right.clone()));
                        }
                        Expr::Binary(left, TokenKind::Equals, right) => {
                            context.in_equation = true;
                            let left_analyzed = analyse_expr(context, *left)?;
                            let right_analyzed = analyse_expr(context, *right)?;
                            context.in_equation = false;

                            extract_equation_vars(&left_analyzed, &mut seen_vars, context);
                            extract_equation_vars(&right_analyzed, &mut seen_vars, context);

                            equations.push((Box::new(left_analyzed), Box::new(right_analyzed)));
                        }
                        _ => {}
                    }
                }

                let mut sorted_vars: Vec<_> = seen_vars.into_iter().collect();
                sorted_vars.sort();
                for var_name in sorted_vars {
                    variables.push(Identifier::from_full_name(&var_name));
                }

                Expr::EquationSystem(equations, variables)
            } else {
                Expr::Vector(analysed_values)
            }
        }
        Expr::Matrix(rows) => {
            let mut analysed_rows = Vec::new();
            for row in rows {
                let mut analysed_values = Vec::new();
                for value in row {
                    analysed_values.push(analyse_expr(context, value)?);
                }

                analysed_rows.push(analysed_values);
            }

            Expr::Matrix(analysed_rows)
        }
        Expr::Indexer(value, indexes) => {
            let mut analysed_indexes = Vec::new();
            for index in indexes {
                analysed_indexes.push(analyse_expr(context, index)?);
            }

            Expr::Indexer(Box::new(analyse_expr(context, *value)?), analysed_indexes)
        }
        Expr::Comprehension(left, right, vars) => Expr::Comprehension(left, right, vars),
        Expr::Equation(left, right, identifier) => Expr::Equation(left, right, identifier),
        Expr::EquationSystem(_, _) => expr,
        Expr::Preevaluated(_) => expr,
    })
}

/// Check if all expressions in the slice are equations or binary equations
fn is_equation_or_binary_equation(values: &[Expr]) -> bool {
    values.iter().any(|v| matches!(v, Expr::Equation(_, _, _)))
        && values.iter().all(|v| match v {
            Expr::Equation(_, _, _) => true,
            Expr::Binary(_, TokenKind::Equals, _) => true,
            _ => false,
        })
}

/// Recursively extract variable names from an expression
/// Variables that are not already defined in the symbol table are collected
fn extract_equation_vars(expr: &Expr, vars: &mut HashSet<String>, context: &mut Context) {
    match expr {
        Expr::Var(identifier) => {
            if !context.symbol_table.contains_var(&identifier.full_name)
                && !context.symbol_table.contains_fn(&identifier.full_name)
                && !prelude::is_constant(&identifier.full_name)
            {
                vars.insert(identifier.full_name.clone());
            }
        }
        Expr::Binary(left, _, right) => {
            extract_equation_vars(left, vars, context);
            extract_equation_vars(right, vars, context);
        }
        Expr::Unary(_, value) => {
            extract_equation_vars(value, vars, context);
        }
        Expr::FnCall(_, args) => {
            for arg in args {
                extract_equation_vars(arg, vars, context);
            }
        }
        Expr::Group(value) => {
            extract_equation_vars(value, vars, context);
        }
        Expr::Vector(values) => {
            for v in values {
                extract_equation_vars(v, vars, context);
            }
        }
        _ => {}
    }
}

fn analyse_binary(
    context: &mut Context,
    left: Expr,
    op: TokenKind,
    right: Expr,
) -> Result<Expr, KalkError> {
    let previous_in_conditional = context.in_conditional;
    if op == TokenKind::And || op == TokenKind::Or {
        context.in_conditional = true;
    }

    let result = match (&left, &op, &right) {
        (_, TokenKind::ToKeyword, _) => Ok(Expr::Binary(
            Box::new(analyse_expr(context, left)?),
            op,
            Box::new(right),
        )),
        (_, TokenKind::Equals, _) if !context.in_conditional => {
            // Equation
            context.in_equation = true;
            let left = analyse_expr(context, left)?;
            let right = analyse_expr(context, right)?;

            // If it has already been set to false manually somewhere else
            // or if there is no equation variable,
            // abort and analyse as a comparison instead.
            if !context.in_equation || context.equation_variable.is_none() {
                context.in_conditional = true;
                let result = analyse_binary(context, left, op, right);
                context.in_conditional = previous_in_conditional;

                return result;
            }

            context.in_equation = false;

            let var_name = context.equation_variable.as_ref().unwrap();
            let identifier = Identifier::from_full_name(var_name);
            context.equation_variable = None;

            Ok(Expr::Equation(Box::new(left), Box::new(right), identifier))
        }
        (Expr::Var(_), TokenKind::Star, _) => {
            if let Expr::Var(identifier) = left {
                analyse_var(context, identifier, Some(right), None)
            } else {
                unreachable!()
            }
        }
        (_, TokenKind::Power, _) => match (left, right) {
            (left, Expr::Var(identifier))
                if identifier.full_name == "T"
                    && local_binding(context, "T").is_none()
                    && !context.symbol_table.contains_var("T")
                    && !context
                        .current_function_parameters
                        .as_ref()
                        .is_some_and(|params| params.iter().any(|param| param.ends_with("-T"))) =>
            {
                Ok(Expr::FnCall(
                    Identifier::from_full_name("transpose"),
                    vec![analyse_expr(context, left)?],
                ))
            }
            (Expr::Var(identifier), right) => {
                let right = analyse_expr(context, right)?;
                analyse_var(context, identifier, None, Some(right))
            }
            (left, right) => Ok(Expr::Binary(
                Box::new(analyse_expr(context, left)?),
                TokenKind::Power,
                Box::new(analyse_expr(context, right)?),
            )),
        },
        (_, TokenKind::Colon, _) => analyse_comprehension(context, left, right),
        _ => Ok(Expr::Binary(
            Box::new(analyse_expr(context, left)?),
            op,
            Box::new(analyse_expr(context, right)?),
        )),
    };

    context.in_conditional = previous_in_conditional;

    result
}

fn flatten_comprehension_conditions(expr: Expr, clauses: &mut Vec<Expr>) {
    if let Expr::Binary(left, TokenKind::Comma, right) = expr {
        flatten_comprehension_conditions(*left, clauses);
        flatten_comprehension_conditions(*right, clauses);
    } else {
        clauses.push(expr);
    }
}

fn collect_comprehension_bounds<'a>(
    expr: &'a Expr,
    bounds: &mut Vec<(&'a str, TokenKind, &'a Expr)>,
) {
    if let Expr::Group(expr) = expr {
        collect_comprehension_bounds(expr, bounds);
        return;
    }
    let Expr::Binary(left, operator, right) = expr else {
        return;
    };
    if *operator == TokenKind::And {
        collect_comprehension_bounds(left, bounds);
        collect_comprehension_bounds(right, bounds);
        return;
    }
    let reversed = match operator {
        TokenKind::GreaterThan => TokenKind::LessThan,
        TokenKind::LessThan => TokenKind::GreaterThan,
        TokenKind::GreaterOrEquals => TokenKind::LessOrEquals,
        TokenKind::LessOrEquals => TokenKind::GreaterOrEquals,
        _ => return,
    };
    if let Expr::Var(identifier) = &**left {
        bounds.push((&identifier.full_name, *operator, right));
    }
    if let Expr::Var(identifier) = &**right {
        bounds.push((&identifier.full_name, reversed, left));
    }
}

fn analyse_comprehension(
    context: &mut Context,
    body: Expr,
    condition: Expr,
) -> Result<Expr, KalkError> {
    let mut clauses = Vec::new();
    flatten_comprehension_conditions(condition, &mut clauses);
    let mut vars = Vec::new();
    let mut names = HashSet::new();
    let previous_scope_size = context.local_variables.len();
    let previous_conditional = context.in_conditional;
    let previous_equation = context.in_equation;
    context.in_conditional = true;
    context.in_equation = false;
    let result = (|| {
        for clause in &clauses {
            let mut bounds = Vec::new();
            collect_comprehension_bounds(clause, &mut bounds);
            for (name, lower_op, lower) in &bounds {
                if names.contains(name)
                    || !matches!(
                        lower_op,
                        TokenKind::GreaterThan | TokenKind::GreaterOrEquals
                    )
                {
                    continue;
                }
                let Some((_, upper_op, upper)) = bounds.iter().find(|(upper_name, op, _)| {
                    name == upper_name
                        && matches!(op, TokenKind::LessThan | TokenKind::LessOrEquals)
                }) else {
                    continue;
                };
                let min = analyse_expr(context, (*lower).clone())?;
                let max = analyse_expr(context, (*upper).clone())?;
                let binding = format!("$comprehension.{}.{}", context.local_variables.len(), name);
                context
                    .local_variables
                    .push(((*name).into(), binding.clone()));
                names.insert(*name);
                vars.push(RangedVar {
                    name: binding,
                    min,
                    max,
                    strict_min: *lower_op == TokenKind::GreaterThan,
                    strict_max: *upper_op == TokenKind::LessThan,
                });
            }
        }
        if vars.is_empty() {
            return Err(KalkError::InvalidComprehension(
                "expected a finite lower and upper bound for at least one variable".into(),
            ));
        }
        let conditions = clauses
            .iter()
            .map(|condition| analyse_expr(context, condition.clone()))
            .collect::<Result<_, _>>()?;
        context.in_conditional = previous_conditional;
        let body = analyse_expr(context, body)?;
        Ok(Expr::Comprehension(Box::new(body), conditions, vars))
    })();
    context.local_variables.truncate(previous_scope_size);
    context.in_conditional = previous_conditional;
    context.in_equation = previous_equation;
    result
}

fn local_binding(context: &Context, name: &str) -> Option<Identifier> {
    context
        .local_variables
        .iter()
        .rev()
        .find_map(|(source, binding)| (source == name).then(|| Identifier::from_full_name(binding)))
}

fn analyse_var(
    context: &mut Context,
    identifier: Identifier,
    adjacent_factor: Option<Expr>,
    adjacent_exponent: Option<Expr>,
) -> Result<Expr, KalkError> {
    let adjacent_factor = if let Some(adjacent_factor) = adjacent_factor {
        Some(analyse_expr(context, adjacent_factor)?)
    } else {
        None
    };

    if let Some(binding) = local_binding(context, &identifier.full_name) {
        return with_adjacent(Expr::Var(binding), adjacent_factor, adjacent_exponent);
    }

    if adjacent_factor.is_some() && context.symbol_table.contains_fn(&identifier.full_name) {
        if let Some(Expr::Group(arg)) = adjacent_factor {
            return Ok(Expr::FnCall(identifier, vec![*arg]));
        }

        if let Some(Expr::Vector(args)) = adjacent_factor {
            return Ok(Expr::FnCall(identifier, args));
        }

        return Ok(Expr::FnCall(identifier, vec![adjacent_factor.unwrap()]));
    }

    if context.symbol_table.contains_var(&identifier.pure_name)
        || (identifier.pure_name.len() == 1 && !context.in_equation)
        || context.current_function_parameters.is_some()
            && context
                .current_function_parameters
                .as_ref()
                .unwrap()
                .iter()
                .any(|param| {
                    param
                        .split_once('-')
                        .is_some_and(|(_, name)| name == identifier.full_name)
                })
    {
        with_adjacent(
            build_var(context, &identifier.full_name),
            adjacent_factor,
            adjacent_exponent,
        )
    } else if context
        .symbol_table
        .contains_var(identifier.get_name_without_lowered())
    {
        with_adjacent(
            build_indexed_var(context, identifier)?,
            adjacent_factor,
            adjacent_exponent,
        )
    } else if context.in_unit_decl {
        with_adjacent(
            build_var(context, parser::DECL_UNIT),
            adjacent_factor,
            adjacent_exponent,
        )
    } else {
        if let Some(equation_var) = &context.equation_variable {
            if &identifier.full_name == equation_var {
                return with_adjacent(
                    build_var(context, &identifier.full_name),
                    adjacent_factor,
                    adjacent_exponent,
                );
            }
        }

        if context.in_equation {
            let is_parameter = if let (Some(fn_name), Some(parameters)) = (
                &context.current_function_name,
                &context.current_function_parameters,
            ) {
                parameters.contains(&identifier.full_name)
                    || parameters.contains(
                        &Identifier::parameter_from_name(&identifier.full_name, fn_name).full_name,
                    )
            } else {
                false
            };

            if !is_parameter {
                context.equation_variable = Some(identifier.full_name.clone());

                return with_adjacent(
                    build_var(context, &identifier.full_name),
                    adjacent_factor,
                    adjacent_exponent,
                );
            }
        }

        let mut identifier_without_dx: Vec<char> = identifier.full_name.chars().collect();
        let last_char = identifier_without_dx.pop().unwrap_or_default();
        let second_last_char = identifier_without_dx.pop().unwrap_or_default();

        if context.in_integral && second_last_char == 'd' && identifier.pure_name.len() >= 2 {
            let new_identifier: String = identifier_without_dx.iter().collect();
            with_adjacent(
                build_dx(context, &new_identifier, last_char)?,
                adjacent_factor,
                adjacent_exponent,
            )
        } else {
            build_split_up_vars(context, identifier, adjacent_factor, adjacent_exponent)
        }
    }
}

fn with_adjacent(
    expr: Expr,
    factor: Option<Expr>,
    exponent: Option<Expr>,
) -> Result<Expr, KalkError> {
    if let Some(factor) = factor {
        Ok(Expr::Binary(
            Box::new(expr),
            TokenKind::Star,
            Box::new(factor),
        ))
    } else if let Some(exponent) = exponent {
        Ok(Expr::Binary(
            Box::new(expr),
            TokenKind::Power,
            Box::new(exponent),
        ))
    } else {
        Ok(expr)
    }
}

#[cfg(feature = "rug")]
fn parse_float_from_str(s: &str) -> rug::Float {
    rug::Float::parse(s).map_or(float!(f64::NAN), |valid| float!(valid))
}

#[cfg(not(feature = "rug"))]
fn parse_float_from_str(s: &str) -> f64 {
    s.parse::<f64>().unwrap_or(f64::NAN)
}

fn build_indexed_var(context: &mut Context, identifier: Identifier) -> Result<Expr, KalkError> {
    let underscore_pos = identifier.pure_name.find('_').unwrap();
    let var_name = &identifier.pure_name[0..underscore_pos];
    let lowered = &identifier.pure_name[underscore_pos + 1..];
    let lowered_expr =
        if !lowered.is_empty() && lowered.chars().next().unwrap_or('\0').is_ascii_digit() {
            Expr::Literal(parse_float_from_str(lowered))
        } else {
            build_var(context, lowered)
        };

    Ok(Expr::Indexer(
        Box::new(build_var(context, var_name)),
        vec![lowered_expr],
    ))
}

fn build_dx(
    context: &mut Context,
    name_without_dx: &str,
    char_after_d: char,
) -> Result<Expr, KalkError> {
    if name_without_dx.is_empty() {
        Ok(Expr::Var(Identifier::from_full_name(&format!(
            "d{}",
            char_after_d
        ))))
    } else {
        Ok(Expr::Binary(
            Box::new(analyse_var(
                context,
                Identifier::from_full_name(name_without_dx),
                None,
                None,
            )?),
            TokenKind::Star,
            Box::new(Expr::Var(Identifier::from_full_name(&format!(
                "d{}",
                char_after_d
            )))),
        ))
    }
}

fn build_split_up_vars(
    context: &mut Context,
    identifier: Identifier,
    adjacent_factor: Option<Expr>,
    adjacent_exponent: Option<Expr>,
) -> Result<Expr, KalkError> {
    let mut chars: Vec<char> = identifier.pure_name.chars().collect();
    let last_char = chars.pop().unwrap_or_default();
    let identifier_without_last: String = chars.iter().collect();

    // Temporarily remove the last character and check if a function
    // without that character exists. If it does,
    // create a function call expression, where that last character
    // is the argument.
    if context.symbol_table.contains_fn(&identifier_without_last) {
        return with_adjacent(
            Expr::FnCall(
                Identifier::from_full_name(&identifier_without_last),
                vec![build_var(context, &last_char.to_string())],
            ),
            adjacent_factor,
            adjacent_exponent,
        );
    } else {
        // Otherwise, re-add the character.
        chars.push(last_char);
    }

    // Turn each individual character into its own variable reference.
    // This parses eg `xy` as `x*y` instead of *one* variable.
    let mut left = build_var(context, &chars.first().unwrap().to_string());
    let mut chars_iter = chars.iter().skip(1).peekable();
    let mut adjacent_exponent = adjacent_exponent;
    while let Some(c) = chars_iter.next() {
        let mut right = build_var(context, &c.to_string());

        // If last iteration
        if chars_iter.peek().is_none() {
            if let Some(exponent) = adjacent_exponent {
                right = Expr::Binary(Box::new(right), TokenKind::Power, Box::new(exponent));
                adjacent_exponent = None;
            }
        }

        left = Expr::Binary(Box::new(left), TokenKind::Star, Box::new(right))
    }

    with_adjacent(left, adjacent_factor, adjacent_exponent)
}

fn build_var(context: &mut Context, name: &str) -> Expr {
    if let Some(binding) = local_binding(context, name) {
        return Expr::Var(binding);
    }
    if let (Some(function_name), Some(params)) = (
        context.current_function_name.as_ref(),
        context.current_function_parameters.as_ref(),
    ) {
        let identifier = Identifier::parameter_from_name(name, function_name);
        if params.contains(&identifier.full_name) {
            return Expr::Var(identifier);
        }
    }

    let var_exists = context.symbol_table.contains_var(name);
    let fn_exists = context.symbol_table.contains_fn(name);
    if context.in_equation && !var_exists && !fn_exists {
        context.equation_variable = Some(name.to_string());
    }

    Expr::Var(Identifier::from_full_name(name))
}

fn analyse_fn(
    context: &mut Context,
    identifier: Identifier,
    arguments: Vec<Expr>,
) -> Result<Expr, KalkError> {
    let name = &identifier.full_name;
    let identifier = if let Some(canonical) = crate::text_utils::canonical_function_glyph(name) {
        if context.symbol_table.contains_fn(name) {
            identifier
        } else {
            let is_parameter = context.current_function_name.as_ref().is_some_and(|function| {
                context.current_function_parameters.as_ref().is_some_and(|parameters| {
                    parameters.contains(&Identifier::parameter_from_name(name, function).full_name)
                })
            });
            if is_parameter || local_binding(context, name).is_some()
                || context.symbol_table.contains_var(name) || context.symbol_table.contains_unit(name)
            {
                let mut arguments = arguments;
                let factor = if arguments.len() == 1 {
                    Expr::Group(Box::new(arguments.remove(0)))
                } else {
                    Expr::Vector(arguments)
                };
                return analyse_var(context, identifier, Some(factor), None);
            }
            Identifier::from_full_name(canonical)
        }
    } else {
        identifier
    };
    let bindings = crate::numerical::extensions::bindings(&identifier.full_name);
    if !bindings.is_empty() {
        let saved_in_equation = context.in_equation;
        context.in_equation = false;
        let result = (|| {
            let mapped = bindings
                .iter()
                .filter_map(|&(body, parameter)| {
                    let Expr::Var(id) = arguments.get(parameter)? else {
                        return None;
                    };
                    if crate::prelude::is_constant(&id.full_name)
                        || matches!(id.full_name.as_str(), "i" | "ans")
                    {
                        return None;
                    }
                    let alias = format!(
                        "$extension.{}.{}.{}",
                        context.local_variables.len(),
                        parameter,
                        id.full_name
                    );
                    Some((body, parameter, id.full_name.clone(), alias))
                })
                .collect::<Vec<_>>();
            for (i, (body, _, bind, _)) in mapped.iter().enumerate() {
                if mapped[i + 1..]
                    .iter()
                    .any(|(b, _, name, _)| b == body && name == bind)
                {
                    return Err(KalkError::EvaluationError(
                        "Local binder names must differ".into(),
                    ));
                }
            }
            let mut args = Vec::new();
            for (position, argument) in arguments.into_iter().enumerate() {
                if bindings.iter().any(|&(_, parameter)| parameter == position) {
                    if let Some((_, _, _, alias)) = mapped
                        .iter()
                        .find(|(_, parameter, _, _)| *parameter == position)
                    {
                        args.push(Expr::Var(Identifier::from_full_name(alias)));
                    } else {
                        // A non-variable or reserved name must not become a runtime binding.
                        args.push(Expr::Boolean(false));
                    }
                } else {
                    let before = context.local_variables.len();
                    for (_, _, name, alias) in
                        mapped.iter().filter(|(body, _, _, _)| *body == position)
                    {
                        context.local_variables.push((name.clone(), alias.clone()));
                    }
                    let analysed = analyse_expr(context, argument);
                    context.local_variables.truncate(before);
                    args.push(analysed?);
                }
            }
            Ok(Expr::FnCall(identifier, args))
        })();
        context.in_equation = saved_in_equation;
        return result;
    }

    if matches!(
        identifier.full_name.as_str(),
        "roots" | "rootcheck" | "integratecheck"
    ) {
        let integral = identifier.full_name == "integratecheck";
        let (body, binder) = if integral { (2, 3) } else { (0, 1) };
        let name = match arguments.get(binder) {
            Some(Expr::Var(id)) if integral => id.full_name.strip_prefix('d'),
            Some(Expr::Var(id)) => Some(id.full_name.as_str()),
            _ => None,
        }
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
        let binding = name
            .as_ref()
            .map(|name| format!("$diagnostic.{}.{}", context.local_variables.len(), name));
        let old_eq = context.in_equation;
        context.in_equation = false;
        let result = (|| {
            let mut args = Vec::new();
            for (index, expression) in arguments.into_iter().enumerate() {
                if index == body {
                    if let (Some(name), Some(binding)) = (&name, &binding) {
                        context
                            .local_variables
                            .push((name.clone(), binding.clone()));
                        let result = analyse_expr(context, expression);
                        context.local_variables.pop();
                        args.push(result?);
                        continue;
                    }
                }
                if index == binder {
                    if let Some(binding) = &binding {
                        let binder_name = if integral {
                            format!("d{binding}")
                        } else {
                            binding.clone()
                        };
                        args.push(Expr::Var(Identifier::from_full_name(&binder_name)));
                    } else {
                        args.push(expression);
                    }
                } else {
                    args.push(analyse_expr(context, expression)?);
                }
            }
            Ok(Expr::FnCall(identifier, args))
        })();
        context.in_equation = old_eq;
        return result;
    }

    if interpreter::quadrature_variable(&identifier.full_name, 0).is_some() {
        let saved_in_equation = context.in_equation;
        context.in_equation = false;
        let result = (|| {
            let mut analysed = Vec::new();
            for (position, argument) in arguments.into_iter().enumerate() {
                if let Some(variable) =
                    interpreter::quadrature_variable(&identifier.full_name, position)
                {
                    if matches!(&argument, Expr::Var(name) if name.full_name != variable
                        && context.symbol_table.contains_fn(&name.full_name))
                    {
                        analysed.push(argument);
                        continue;
                    }
                    context.local_variables.push((
                        variable.into(),
                        interpreter::quadrature_binding_name(variable),
                    ));
                    let result = analyse_expr(context, argument);
                    context.local_variables.pop();
                    analysed.push(result?);
                } else {
                    analysed.push(analyse_expr(context, argument)?);
                }
            }
            Ok(Expr::FnCall(identifier, analysed))
        })();
        context.in_equation = saved_in_equation;
        return result;
    }

    let is_integral = identifier.pure_name == "integrate";
    let is_sum_prod = matches!(identifier.pure_name.as_str(), "sum" | "prod");
    let previous_integral = context.in_integral;
    let previous_equation = context.in_equation;
    let previous_conditional = context.in_conditional;
    context.in_integral |= is_integral;
    if identifier.full_name == "assert" {
        context.in_conditional = true;
        context.in_equation = false;
    }
    if is_integral || is_sum_prod {
        context.in_equation = false;
    }
    let result = (|| {
        if is_sum_prod {
            if let [Expr::Binary(var, TokenKind::Equals, start), end, body] = arguments.as_slice() {
                if let Expr::Var(var) = &**var {
                    let start = analyse_expr(context, *start.clone())?;
                    let end = analyse_expr(context, end.clone())?;
                    let binding =
                        format!("$loop.{}.{}", context.local_variables.len(), var.full_name);
                    context
                        .local_variables
                        .push((var.full_name.clone(), binding.clone()));
                    let body = analyse_expr(context, body.clone());
                    context.local_variables.pop();
                    return Ok(Expr::FnCall(
                        identifier,
                        vec![
                            Expr::Binary(
                                Box::new(Expr::Var(Identifier::from_full_name(&binding))),
                                TokenKind::Equals,
                                Box::new(start),
                            ),
                            end,
                            body?,
                        ],
                    ));
                }
            }
        }
        let analysed_arguments = arguments
            .into_iter()
            .map(|argument| analyse_expr(context, argument))
            .collect::<Result<_, _>>()?;
        Ok(Expr::FnCall(identifier, analysed_arguments))
    })();
    context.in_integral = previous_integral;
    context.in_equation = previous_equation;
    context.in_conditional = previous_conditional;
    result
}

// #[cfg(test)]
// mod test {
//     use test_case::test_case;
//     #[test_case("1")]
//     #[test_case("500000000000000002")]
//     #[test_case("-5000000000000000002")]
//     fn test_float_from_str(s: &str) {
//         // failing assertion to test this
//         assert_eq!(crate::analysis::parse_float_from_str(s), crate::float!(1f64));
//     }
// }
