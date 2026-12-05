use std::cell::Cell;

use crate::analysis;
use crate::ast::Identifier;
use crate::calculation_result::CalculationResult;
use crate::errors::KalkError;
use crate::kalk_value::KalkFloat;
use crate::{
    ast::{Expr, Stmt},
    interpreter,
    lexer::{Lexer, Token, TokenKind},
    symbol_table::SymbolTable,
};
use wasm_bindgen::prelude::*;

pub const DECL_UNIT: &str = ".u";
pub const DEFAULT_ANGLE_UNIT: &str = "rad";

/// Struct containing the current state of the parser. It stores user-defined functions and variables.
#[wasm_bindgen]
pub struct Context {
    tokens: Vec<Token>,
    pos: usize,
    symbol_table: Cell<SymbolTable>,
    angle_unit: String,
    timeout: Option<u32>,
    #[cfg(not(target_arch = "wasm32"))]
    interrupt_check: Option<fn() -> bool>,
    /// This is true whenever the parser is currently parsing a unit declaration.
    /// It is necessary to keep track of this in order to know when to find (figure out) units that haven't been defined yet.
    /// Unit names are instead treated as variables.
    parsing_unit_decl: bool,
    /// When a unit declaration is being parsed, this value will be set
    /// whenever a unit in the expression is found. Eg. unit a = 3b, it will be set to Some("b")
    unit_decl_base_unit: Option<String>,
    other_radix: Option<u8>,
    current_stmt_start_pos: usize,
    quadrature_variables: Vec<&'static str>,
    max_recursion_depth: Option<u32>,
}

#[wasm_bindgen]
impl Context {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        let mut context = Self {
            tokens: Vec::new(),
            pos: 0,
            symbol_table: Cell::from(SymbolTable::new()),
            angle_unit: DEFAULT_ANGLE_UNIT.into(),
            timeout: None,
            #[cfg(not(target_arch = "wasm32"))]
            interrupt_check: None,
            parsing_unit_decl: false,
            unit_decl_base_unit: None,
            other_radix: None,
            current_stmt_start_pos: 0,
            quadrature_variables: Vec::new(),
            max_recursion_depth: None,
        };

        parse(&mut context, crate::prelude::INIT).unwrap();

        context
    }

    pub fn has_variable(&mut self, name: &str) -> bool {
        self.symbol_table.get_mut().contains_var(name)
    }

    pub fn set_angle_unit(mut self, unit: &str) -> Self {
        self.angle_unit = unit.into();

        self
    }

    /// Set the timeout in milliseconds.
    /// The calculation will stop after this amount of time has passed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_timeout(mut self, timeout: Option<u32>) -> Self {
        self.timeout = timeout;

        self
    }

    pub fn set_max_recursion_depth(mut self, depth: u32) -> Self {
        self.max_recursion_depth = Some(depth);

        self
    }

    #[wasm_bindgen(js_name = evaluate)]
    #[cfg(not(feature = "rug"))]
    pub fn js_eval(&mut self, input: &str) -> Result<Option<CalculationResult>, JsValue> {
        self.js_eval_language(input, "en")
    }

    #[wasm_bindgen(js_name = evaluateLocalized)]
    #[cfg(not(feature = "rug"))]
    pub fn js_eval_language(
        &mut self,
        input: &str,
        tag: &str,
    ) -> Result<Option<CalculationResult>, JsValue> {
        let locale = crate::locale::Locale::from_tag(tag).unwrap_or_default();
        let mut trial = self.fork();
        match eval(&mut trial, input) {
            Ok(result) => {
                *self = trial;
                Ok(result)
            }
            Err(err) => {
                let candidate = match &err {
                    KalkError::UndefinedFn(name) => crate::help::suggest(name),
                    KalkError::UndefinedVar(name) => unresolved_call(input, name)
                        .and_then(|(name, _)| crate::help::suggest(&name)),
                    _ => None,
                };
                let mut message = err.localized(locale);
                if let Some(name) = candidate {
                    message.push(' ');
                    message.push_str(&crate::locale::suggestion(locale, name));
                }
                Err(message.into())
            }
        }
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

/// Evaluate expressions/declarations and return the answer.
///
/// `None` will be returned if the last statement is a declaration.
pub fn eval(
    context: &mut Context,
    input: &str,
    #[cfg(feature = "rug")] precision: u32,
) -> Result<Option<CalculationResult>, KalkError> {
    let (statements, exact) = parse_with_exact(context, input)?;
    let symbolic = if let Some(Stmt::Expr(expr)) = statements.last() {
        crate::symbolic::exact_form(
            expr,
            context.symbol_table.get_mut(),
            &context.angle_unit,
            &context.tokens[context.current_stmt_start_pos..],
        )
    } else {
        None
    };

    let symbol_table = context.symbol_table.get_mut();
    let mut interpreter = interpreter::Context::new(
        symbol_table,
        &context.angle_unit,
        #[cfg(feature = "rug")]
        precision,
        context.timeout.map(|timeout| timeout as u128),
    );

    if let Some(max_recursion_depth) = context.max_recursion_depth {
        interpreter = interpreter.set_max_recursion_depth(max_recursion_depth);
    }

    #[cfg(not(target_arch = "wasm32"))]
    if let Some(check) = context.interrupt_check {
        interpreter = interpreter.set_interrupt_check(check);
    }

    let result = interpreter.interpret_with_exact(statements, exact);
    if let Ok(Some(mut num)) = result {
        if !num.set_radix(context.other_radix.unwrap_or(10)) {
            Err(KalkError::InvalidBase)
        } else {
            if num.is_approximation() {
                if let Some((form, expected, explanation)) = symbolic {
                    num.set_exact_form(form, expected, explanation);
                }
            }
            Ok(Some(num))
        }
    } else {
        result
    }
}

/// Parse expressions/declarations and return a syntax tree.
///
/// `None` will be returned if the last statement is a declaration.
pub fn parse(context: &mut Context, input: &str) -> Result<Vec<Stmt>, KalkError> {
    parse_with_exact(context, input).map(|(statements, _)| statements)
}

type ExactPlans = Vec<Option<std::sync::Arc<crate::exact::ExactExpr>>>;

fn parse_with_exact(
    context: &mut Context,
    input: &str,
) -> Result<(Vec<Stmt>, ExactPlans), KalkError> {
    let original = context.symbol_table.get_mut().clone();
    let result = parse_inner(context, input);
    if result.is_err() {
        *context.symbol_table.get_mut() = original;
    }
    result
}

fn parse_inner(context: &mut Context, input: &str) -> Result<(Vec<Stmt>, ExactPlans), KalkError> {
    let mut lexer = Lexer::new(input);
    context.tokens = lexer.lex();
    context.pos = 0;
    context.parsing_unit_decl = false;
    context.unit_decl_base_unit = None;
    context.other_radix = lexer.get_other_radix();

    let mut statements: Vec<Stmt> = Vec::new();
    let mut exact = Vec::new();
    skip_newlines(context);
    while !is_at_end(context) {
        context.current_stmt_start_pos = context.pos;
        let parsed = match parse_stmt(context) {
            Ok(stmt) => stmt,
            Err(KalkError::WasStmt(stmt)) => stmt,
            Err(err) => return Err(err),
        };
        let symbol_table = context.symbol_table.get_mut();
        let analysed = analysis::analyse_stmt(symbol_table, parsed)?;
        let tokens = &context.tokens[context.current_stmt_start_pos..context.pos];
        let plan = match &analysed {
            Stmt::VarDecl(_, expr) | Stmt::Expr(expr) => crate::exact::plan(expr, tokens),
            _ => None,
        }
        .map(std::sync::Arc::new);
        if let (Stmt::VarDecl(identifier, _), Some(plan)) = (&analysed, &plan) {
            symbol_table.set_exact_var(&identifier.full_name, plan.clone());
        }
        exact.push(plan);
        statements.push(analysed);

        if match_token(context, TokenKind::Semicolon) {
            advance(context);
        }

        skip_newlines(context);
    }

    Ok((statements, exact))
}

fn parse_stmt(context: &mut Context) -> Result<Stmt, KalkError> {
    if match_token(context, TokenKind::UnitKeyword) {
        parse_unit_decl_stmt(context)
    } else {
        Ok(Stmt::Expr(Box::new(parse_expr(context)?)))
    }
}

fn parse_piecewise(context: &mut Context) -> Result<Expr, KalkError> {
    advance(context);
    skip_newlines(context);

    let mut pieces = Vec::new();
    let mut reached_otherwise = false;
    // Parse `expr if condition`
    // do-while loop
    while {
        let left_expr = parse_expr(context)?;
        if match_token(context, TokenKind::IfKeyword) {
            advance(context);
            pieces.push(crate::ast::ConditionalPiece {
                expr: left_expr,
                condition: parse_expr(context)?,
            });
        } else if match_token(context, TokenKind::OtherwiseKeyword) {
            advance(context);
            // Yeah, a bit hacky, but there's no `true` keyword...
            let true_expr = Expr::Binary(
                Box::new(Expr::Literal(crate::float!(1f64))),
                TokenKind::Equals,
                Box::new(Expr::Literal(crate::float!(1f64))),
            );
            pieces.push(crate::ast::ConditionalPiece {
                expr: left_expr,
                condition: true_expr,
            });

            reached_otherwise = true;
        } else {
            return Err(KalkError::ExpectedIf);
        }

        if match_token(context, TokenKind::Semicolon) {
            advance(context);
        }
        skip_newlines(context);

        (previous(context).kind == TokenKind::Semicolon
            || previous(context).kind == TokenKind::Newline)
            && !reached_otherwise
            && !match_token(context, TokenKind::ClosedBrace)
    } {}

    advance(context);

    Ok(Expr::Piecewise(pieces))
}

fn parse_unit_decl_stmt(context: &mut Context) -> Result<Stmt, KalkError> {
    advance(context); // Unit keyword
    let identifier = advance(context).clone();
    consume(context, TokenKind::Equals)?;

    // Parse the mut definition
    context.unit_decl_base_unit = None;
    context.parsing_unit_decl = true;
    let def = parse_expr(context)?;
    context.parsing_unit_decl = false;

    let base_unit = if let Some(base_unit) = &context.unit_decl_base_unit {
        base_unit.clone()
    } else {
        return Err(KalkError::InvalidUnit);
    };

    // Automatically create a second unit decl with the expression inverted.
    // This will turn eg. unit a = 3b, into unit b = a/3
    // This is so that you only have to define `a`, and it will figure out the formula for `b` since it is used in the formula for `a`.
    let stmt_inv = Stmt::UnitDecl(
        base_unit.clone(),
        identifier.value.clone(),
        Box::new(def.invert(context.symbol_table.get_mut(), DECL_UNIT)?),
    );
    let stmt = Stmt::UnitDecl(identifier.value, base_unit, Box::new(def));

    context.symbol_table.get_mut().insert(stmt.clone());
    context.symbol_table.get_mut().insert(stmt_inv);

    Ok(stmt)
}

fn parse_expr(context: &mut Context) -> Result<Expr, KalkError> {
    parse_or(context)
}

fn parse_comprehension(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_or(context)?;

    if match_token(context, TokenKind::Colon) {
        let op = advance(context).kind;
        skip_newlines(context);
        let right = Box::new(parse_comprehension_comma(context)?);
        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_comprehension_comma(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_or(context)?;

    if match_token(context, TokenKind::Comma) {
        let op = advance(context).kind;
        skip_newlines(context);
        let right = Box::new(parse_comprehension_comma(context)?);
        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_or(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_and(context)?;

    if match_token(context, TokenKind::Or) {
        let op = advance(context).kind;
        skip_newlines(context);
        let right = Box::new(parse_or(context)?);
        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_and(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_comparison(context)?;

    if match_token(context, TokenKind::And) {
        let op = advance(context).kind;
        skip_newlines(context);
        let right = Box::new(parse_and(context)?);
        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_comparison(context: &mut Context) -> Result<Expr, KalkError> {
    let at_start_of_line = context.current_stmt_start_pos == context.pos;
    let mut operand = parse_shift(context)?;
    let mut comparisons = None;

    while matches!(
        peek(context).kind,
        TokenKind::Equals
            | TokenKind::NotEquals
            | TokenKind::GreaterThan
            | TokenKind::LessThan
            | TokenKind::GreaterOrEquals
            | TokenKind::LessOrEquals
    ) {
        let op = advance(context).kind;
        if at_start_of_line
            && comparisons.is_none()
            && op == TokenKind::Equals
            && context
                .tokens
                .get(context.current_stmt_start_pos + 1)
                .is_some_and(|token| token.kind == TokenKind::OpenParenthesis)
        {
            if let Some((identifier, parameters)) = analysis::is_fn_decl(&operand)? {
                context.symbol_table.get_mut().set(Stmt::FnDecl(
                    identifier.clone(),
                    parameters.clone(),
                    Box::new(Expr::Literal(crate::float!(1f64))),
                ));
                let right = if match_token(context, TokenKind::OpenBrace) {
                    parse_piecewise(context)?
                } else {
                    parse_expr(context)?
                };
                return Err(KalkError::WasStmt(Stmt::FnDecl(
                    identifier,
                    parameters,
                    Box::new(right),
                )));
            }
        }

        let right = parse_shift(context)?;
        let comparison = Expr::Binary(Box::new(operand), op, Box::new(right.clone()));
        comparisons = Some(match comparisons {
            Some(left) => Expr::Binary(Box::new(left), TokenKind::And, Box::new(comparison)),
            None => comparison,
        });
        operand = right;
    }

    Ok(comparisons.unwrap_or(operand))
}

fn parse_shift(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_to(context)?;

    if match_token(context, TokenKind::ShiftLeft) || match_token(context, TokenKind::ShiftRight) {
        let op = advance(context).kind;
        skip_newlines(context);
        let right = Box::new(parse_shift(context)?); // right associative like "and" and or
        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_to(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_term(context)?;

    if match_token(context, TokenKind::ToKeyword) {
        advance(context);
        let target_name = peek(context).value.clone();
        let target = if !context.symbol_table.get_mut().contains_unit(&target_name) {
            crate::dimensions::parse_suffix(&context.tokens, context.pos)?
        } else {
            None
        };
        let name = match target {
            Some((label, end)) => {
                context.pos = end;
                label
            }
            None => consume(context, TokenKind::Identifier)?.value.clone(),
        };
        let right = Expr::Var(Identifier::from_full_name(&name));

        return Ok(Expr::Binary(
            Box::new(left),
            TokenKind::ToKeyword,
            Box::new(right),
        ));
    }

    Ok(left)
}

fn parse_term(context: &mut Context) -> Result<Expr, KalkError> {
    let mut left = parse_factor(context)?;

    while match_token(context, TokenKind::Plus) || match_token(context, TokenKind::Minus) {
        let op = peek(context).kind;
        advance(context);
        let right = parse_factor(context)?;

        left = Expr::Binary(Box::new(left), op, Box::new(right));
    }

    Ok(left)
}

fn parse_factor(context: &mut Context) -> Result<Expr, KalkError> {
    let mut left = parse_unit(context)?;

    while match_token(context, TokenKind::Star)
        || match_token(context, TokenKind::Slash)
        || match_token(context, TokenKind::Percent)
        || match_token(context, TokenKind::Identifier)
        || match_token(context, TokenKind::Literal)
        || match_token(context, TokenKind::OpenParenthesis)
        || match_token(context, TokenKind::OpenCeil)
        || match_token(context, TokenKind::OpenFloor)
        || match_token(context, TokenKind::OpenBracket)
    {
        // If the token is an identifier, literal, or open parenthesis,
        // assume it's multiplication. Eg. 3y or (3x + 2)(2 + 3)
        let op = match peek(context).kind {
            TokenKind::Identifier
            | TokenKind::Literal
            | TokenKind::OpenParenthesis
            | TokenKind::OpenCeil
            | TokenKind::OpenFloor
            | TokenKind::OpenBracket => TokenKind::Star,
            _ => advance(context).kind,
        };

        let right = parse_unit(context)?;

        left = Expr::Binary(Box::new(left), op, Box::new(right));
    }

    Ok(left)
}

fn parse_unit(context: &mut Context) -> Result<Expr, KalkError> {
    let expr = parse_unary(context)?;

    if match_token(context, TokenKind::Identifier) {
        let peek = &peek(context).value.clone();
        if context.symbol_table.get_mut().contains_unit(peek) {
            return Ok(Expr::Unit(
                advance(context).value.to_string(),
                Box::new(expr),
            ));
        }
    }

    if !context.parsing_unit_decl && match_token(context, TokenKind::Identifier) {
        let suffix = peek(context).clone();
        let previous = previous(context);
        let spaced =
            suffix.span.0 > previous.span.1 || previous.value.ends_with(char::is_whitespace);
        // Keep 2m as implicit multiplication when m is a math identifier.
        // Explicit whitespace distinguishes a single-letter SI suffix.
        if (spaced || suffix.value.chars().count() > 1)
            && !context.symbol_table.get_mut().contains_var(&suffix.value)
        {
            if let Some((label, end)) =
                crate::dimensions::parse_suffix(&context.tokens, context.pos)?
            {
                context.pos = end;
                return Ok(Expr::Unit(label, Box::new(expr)));
            }
        }
    }

    Ok(expr)
}

fn parse_exponent(context: &mut Context) -> Result<Expr, KalkError> {
    let left = parse_postfix(context)?;

    if match_token(context, TokenKind::Power) {
        let op = advance(context).kind;
        let right = Box::new(parse_unary(context)?);

        return Ok(Expr::Binary(Box::new(left), op, right));
    }

    Ok(left)
}

fn parse_unary(context: &mut Context) -> Result<Expr, KalkError> {
    if match_token(context, TokenKind::Minus) || match_token(context, TokenKind::Not) {
        let op = advance(context).kind;
        let expr = Box::new(parse_unary(context)?);

        return Ok(Expr::Unary(op, expr));
    }

    parse_exponent(context)
}

fn parse_postfix(context: &mut Context) -> Result<Expr, KalkError> {
    let mut value = parse_factorial(context)?;
    loop {
        if match_token(context, TokenKind::OpenDoubleBracket) {
            advance(context);
            let mut indexes = vec![parse_expr(context)?];
            while match_token(context, TokenKind::Comma) {
                advance(context);
                indexes.push(parse_expr(context)?);
            }
            consume(context, TokenKind::ClosedDoubleBracket)?;
            value = Expr::Indexer(Box::new(value), indexes);
        } else if match_token(context, TokenKind::Transpose) {
            advance(context);
            value = Expr::FnCall(Identifier::from_full_name("transpose"), vec![value]);
        } else if match_token(context, TokenKind::Percent)
            && peek(context).value != "mod"
            && !matches!(
                peek_next(context).kind,
                TokenKind::Identifier
                    | TokenKind::Literal
                    | TokenKind::OpenParenthesis
                    | TokenKind::OpenBracket
                    | TokenKind::OpenFloor
                    | TokenKind::OpenCeil
                    | TokenKind::OpenBrace
                    | TokenKind::True
                    | TokenKind::False
            )
        {
            advance(context);
            value = Expr::Unary(TokenKind::Percent, Box::new(value));
        } else {
            return Ok(value);
        }
    }
}

fn parse_factorial(context: &mut Context) -> Result<Expr, KalkError> {
    let expr = parse_primary(context)?;

    Ok(if match_token(context, TokenKind::Exclamation) {
        advance(context);
        Expr::Unary(TokenKind::Exclamation, Box::new(expr))
    } else {
        expr
    })
}

fn parse_primary(context: &mut Context) -> Result<Expr, KalkError> {
    let expr = match peek(context).kind {
        TokenKind::OpenParenthesis | TokenKind::OpenBracket => parse_vector(context)?,
        TokenKind::OpenBrace => parse_equation_system(context)?,
        TokenKind::Pipe | TokenKind::OpenCeil | TokenKind::OpenFloor => parse_group_fn(context)?,
        TokenKind::Identifier => parse_identifier(context)?,
        TokenKind::Literal => Expr::Literal(string_to_num(&advance(context).value)?),
        TokenKind::True => {
            advance(context);
            Expr::Boolean(true)
        }
        TokenKind::False => {
            advance(context);
            Expr::Boolean(false)
        }
        _ => return Err(KalkError::UnexpectedToken(peek(context).kind, None)),
    };

    Ok(expr)
}

fn parse_group_fn(context: &mut Context) -> Result<Expr, KalkError> {
    let name = match &peek(context).kind {
        TokenKind::Pipe => "abs",
        TokenKind::OpenCeil => "ceil",
        TokenKind::OpenFloor => "floor",
        _ => unreachable!(),
    };

    match parse_vector(context)? {
        Expr::Vector(arguments) => Ok(Expr::FnCall(Identifier::from_full_name(name), arguments)),
        Expr::Group(argument) => Ok(Expr::FnCall(
            Identifier::from_full_name(name),
            vec![*argument],
        )),
        _ => unreachable!(),
    }
}

fn parse_vector(context: &mut Context) -> Result<Expr, KalkError> {
    let kind = advance(context).kind;
    let closing = match kind {
        TokenKind::OpenBracket => TokenKind::ClosedBracket,
        TokenKind::OpenParenthesis => TokenKind::ClosedParenthesis,
        TokenKind::OpenCeil => TokenKind::ClosedCeil,
        TokenKind::OpenFloor => TokenKind::ClosedFloor,
        TokenKind::Pipe => TokenKind::Pipe,
        _ => unreachable!(),
    };
    if matches!(kind, TokenKind::OpenBracket | TokenKind::OpenParenthesis)
        && match_token(context, closing)
    {
        advance(context);
        return Ok(Expr::Vector(vec![]));
    }

    if kind == TokenKind::OpenBracket {
        skip_newlines(context);
    }

    let first_expr = if kind == TokenKind::OpenBracket {
        parse_comprehension(context)?
    } else {
        parse_expr(context)?
    };
    let mut rows = vec![vec![first_expr]];
    let mut column_count = None;
    let mut items_in_row = 1;
    while match_token(context, TokenKind::Comma)
        || match_token(context, TokenKind::Semicolon)
        || (match_token(context, TokenKind::Newline)
            && peek_next(context).kind != TokenKind::ClosedBracket)
    {
        if kind == TokenKind::OpenBracket
            && (match_token(context, TokenKind::Newline)
                || match_token(context, TokenKind::Semicolon))
        {
            if let Some(columns) = column_count {
                if columns != items_in_row {
                    return Err(KalkError::InconsistentColumnWidths);
                }
            } else {
                column_count = Some(items_in_row);
            }

            rows.push(Vec::new());
            items_in_row = 0;
        }

        advance(context);
        rows.last_mut().unwrap().push(parse_expr(context)?);
        items_in_row += 1;
    }

    if kind == TokenKind::OpenBracket {
        skip_newlines(context);
    }
    consume(context, closing)?;

    if rows.len() == 1 {
        let mut values = rows.pop().unwrap();
        if values.len() == 1 && kind == TokenKind::OpenParenthesis {
            Ok(Expr::Group(Box::new(values.pop().unwrap())))
        } else {
            Ok(Expr::Vector(values))
        }
    } else {
        Ok(Expr::Matrix(rows))
    }
}

fn parse_equation_system(context: &mut Context) -> Result<Expr, KalkError> {
    advance(context); // Open brace
    skip_newlines(context);
    let first_eq = parse_expr(context)?;
    let mut equations = vec![first_eq];

    while match_token(context, TokenKind::Semicolon) {
        advance(context);
        skip_newlines(context);
        let eq = parse_expr(context)?;
        skip_newlines(context);
        equations.push(eq);
    }

    skip_newlines(context);
    if match_token(context, TokenKind::ClosedBrace) {
        //Will maybe choose to close with a dot instead of a `}`
        advance(context);
    }

    Ok(Expr::Vector(equations))
}

// Only these built-ins accept function names as arguments; do not make a bare
// function a first-class value in the rest of Kalker.
fn parse_quadrature_call(context: &mut Context, identifier: Identifier) -> Result<Expr, KalkError> {
    let ending = match advance(context).kind {
        TokenKind::OpenParenthesis => TokenKind::ClosedParenthesis,
        TokenKind::OpenBrace => TokenKind::ClosedBrace,
        _ => unreachable!(),
    };
    let mut args = Vec::new();
    skip_newlines(context);
    while !match_token(context, ending) {
        if let Some(variable) = interpreter::quadrature_variable(&identifier.full_name, args.len())
        {
            let next_name = peek(context).value.clone();
            let is_named_function = match_token(context, TokenKind::Identifier)
                && next_name != variable
                && matches!(peek_next(context).kind, TokenKind::Comma)
                && context.symbol_table.get_mut().contains_fn(&next_name);
            if is_named_function {
                args.push(Expr::Var(Identifier::from_full_name(
                    &advance(context).value,
                )));
            } else {
                context.quadrature_variables.push(variable);
                let result = parse_expr(context);
                context.quadrature_variables.pop();
                args.push(result?);
            }
        } else {
            args.push(parse_expr(context)?);
        }
        skip_newlines(context);
        if match_token(context, ending) {
            break;
        }
        consume(context, TokenKind::Comma)?;
        skip_newlines(context);
    }
    consume(context, ending)?;
    Ok(Expr::FnCall(identifier, args))
}

fn parse_identifier(context: &mut Context) -> Result<Expr, KalkError> {
    let at_start_of_line = context.current_stmt_start_pos == context.pos;
    let identifier = Identifier::from_full_name(&advance(context).value);
    let explicit_call = match_token(context, TokenKind::OpenParenthesis)
        || match_token(context, TokenKind::OpenBrace);
    if explicit_call && interpreter::quadrature_variable(&identifier.full_name, 0).is_some() {
        return parse_quadrature_call(context, identifier);
    }
    if !explicit_call
        && context
            .quadrature_variables
            .contains(&identifier.full_name.as_str())
    {
        return Ok(Expr::Var(identifier));
    }

    let mut log_base = None;
    if identifier.full_name.starts_with("log") {
        if let Some(lowered) = identifier.get_lowered_part() {
            #[cfg(feature = "rug")]
            fn parse_float_from_str(s: &str) -> Option<rug::Float> {
                rug::Float::parse(s).map(|valid| crate::float!(valid)).ok()
            }

            #[cfg(not(feature = "rug"))]
            fn parse_float_from_str(s: &str) -> Option<f64> {
                s.parse::<f64>().ok()
            }
            if let Some(lowered_float) = parse_float_from_str(lowered) {
                log_base = Some(Expr::Literal(lowered_float));
            }
        }
    }

    if context.parsing_unit_decl
        && !context
            .symbol_table
            .get_mut()
            .contains_var(&identifier.full_name)
    {
        context.unit_decl_base_unit = Some(identifier.full_name);
        Ok(Expr::Var(Identifier::from_full_name(DECL_UNIT)))
    } else if log_base.is_some()
        || (explicit_call
            && crate::text_utils::canonical_function_glyph(&identifier.full_name).is_some())
        || context
            .symbol_table
            .get_mut()
            .contains_fn(&identifier.pure_name)
    {
        let identifier_pos = context.pos;

        // Function call
        // If there is a parenthesis/brace, parse that as a
        // vector/group, otherwise it's an expression like sqrt4,
        // which should be parsed as a factor, to allow eg. sqrt2x.
        let mut arguments = if match_token(context, TokenKind::OpenBrace)
            || match_token(context, TokenKind::OpenParenthesis)
        {
            match parse_primary(context)? {
                Expr::Vector(arguments) => arguments,
                Expr::Group(argument) => vec![*argument],
                argument => vec![argument],
            }
        } else {
            vec![parse_factor(context)?]
        };

        // If it's a re-definition, revert and parse as a declaration
        if at_start_of_line
            && match_token(context, TokenKind::Equals)
            && arguments.iter().all(|x| matches!(x, Expr::Var(_)))
        {
            for argument in &arguments {
                let mut all_vars_exist = true;
                if let Expr::Var(argument_identifier) = argument {
                    if !context
                        .symbol_table
                        .get_mut()
                        .contains_var(&argument_identifier.full_name)
                    {
                        all_vars_exist = false;
                    }
                }

                if !all_vars_exist {
                    context
                        .symbol_table
                        .get_mut()
                        .get_and_remove_fn(&identifier.full_name);
                    context.pos = identifier_pos;

                    return Ok(Expr::Var(identifier));
                }
            }
        }

        if let Some(log_base) = log_base {
            if arguments.len() != 1 {
                return Err(KalkError::IncorrectAmountOfArguments(
                    1,
                    identifier.full_name,
                    arguments.len(),
                ));
            }
            let log_arg = arguments.remove(0);
            Ok(Expr::FnCall(
                Identifier::from_full_name("log"),
                vec![log_arg, log_base],
            ))
        } else {
            Ok(Expr::FnCall(identifier, arguments))
        }
    } else {
        Ok(Expr::Var(identifier))
    }
}

fn peek(context: &Context) -> &Token {
    if context.pos >= context.tokens.len() {
        context.tokens.last().unwrap() // Eof
    } else {
        &context.tokens[context.pos]
    }
}

fn peek_next(context: &Context) -> &Token {
    &context.tokens[context.pos + 1]
}

fn previous(context: &Context) -> &Token {
    &context.tokens[context.pos - 1]
}

fn match_token(context: &Context, kind: TokenKind) -> bool {
    if is_at_end(context) {
        return false;
    }

    peek(context).kind == kind
}

fn advance(context: &mut Context) -> &Token {
    context.pos += 1;
    previous(context)
}

fn consume(context: &mut Context, kind: TokenKind) -> Result<&Token, KalkError> {
    if match_token(context, kind) {
        return Ok(advance(context));
    }

    Err(KalkError::UnexpectedToken(peek(context).kind, Some(kind)))
}

fn is_at_end(context: &Context) -> bool {
    context.pos >= context.tokens.len() || peek(context).kind == TokenKind::Eof
}

fn skip_newlines(context: &mut Context) {
    while match_token(context, TokenKind::Newline) {
        advance(context);
    }
}

pub(crate) fn string_to_num(value: &str) -> Result<KalkFloat, KalkError> {
    let normalized: String = value.chars().filter(|c| !c.is_whitespace()).collect();
    let (digits, base) = if let Some((digits, base)) = normalized.split_once('_') {
        (
            digits,
            base.parse::<u8>()
                .map_err(|_| KalkError::UnrecognizedBase)?,
        )
    } else {
        (normalized.as_str(), 10)
    };

    let valid = if base == 10 {
        !digits.is_empty()
    } else {
        (2..=36).contains(&base)
            && digits.chars().any(|c| c.is_digit(base as u32))
            && digits.chars().filter(|&c| c == '.').count() <= 1
            && digits.chars().all(|c| c == '.' || c.is_digit(base as u32))
    };
    if valid {
        if let Some(result) = crate::radix::parse_float_radix(digits, base) {
            return Ok(crate::float!(result));
        }
    }
    Err(KalkError::InvalidNumberLiteral(value.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Identifier;
    use crate::lexer::{Token, TokenKind::*};
    use crate::test_helpers::*;
    use wasm_bindgen_test::*;

    fn parse_with_context(context: &mut Context, tokens: Vec<Token>) -> Result<Stmt, KalkError> {
        context.tokens = tokens;
        context.pos = 0;

        let parsed = parse_stmt(context)?;
        let symbol_table = context.symbol_table.get_mut();
        analysis::analyse_stmt(symbol_table, parsed)
    }

    fn parse(tokens: Vec<Token>) -> Result<Stmt, KalkError> {
        let mut context = Context::new();
        context.tokens = tokens;
        context.pos = 0;

        let parsed = match parse_stmt(&mut context) {
            Ok(stmt) => stmt,
            Err(KalkError::WasStmt(stmt)) => stmt,
            Err(err) => return Err(err),
        };
        let symbol_table = context.symbol_table.get_mut();
        analysis::analyse_stmt(symbol_table, parsed)
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_var() {
        // x
        let tokens = vec![token(Identifier, "x"), token(Eof, "")];

        assert_eq!(parse(tokens).unwrap(), Stmt::Expr(var("x")));
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_var_multiplication() {
        let mut context = Context::new();
        context.symbol_table.get_mut().insert(Stmt::VarDecl(
            Identifier::from_full_name("x"),
            f64_to_float_literal(1f64),
        ));
        context.symbol_table.get_mut().insert(Stmt::VarDecl(
            Identifier::from_full_name("y"),
            f64_to_float_literal(2f64),
        ));

        // xy²
        let tokens = vec![
            token(Identifier, "xy"),
            token(Power, ""),
            token(Literal, "2"),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::Expr(binary(
                var("x"),
                Star,
                binary(var("y"), Power, f64_to_float_literal(2f64))
            ))
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_binary() {
        // 1+2*(3-4/5)
        let tokens = vec![
            token(Literal, "1"),
            token(Plus, ""),
            token(Literal, "2"),
            token(Star, ""),
            token(OpenParenthesis, ""),
            token(Literal, "3"),
            token(Minus, ""),
            token(Literal, "4"),
            token(Slash, ""),
            token(Literal, "5"),
            token(ShiftLeft, ""),
            token(Literal, "8"),
            token(ShiftRight, ""),
            token(Literal, "3"),
            token(ClosedParenthesis, ""),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::Expr(binary(
                f64_to_float_literal(1f64),
                Plus,
                binary(
                    f64_to_float_literal(2f64),
                    Star,
                    group(binary(
                        binary(
                            f64_to_float_literal(3f64),
                            Minus,
                            binary(
                                f64_to_float_literal(4f64),
                                Slash,
                                f64_to_float_literal(5f64),
                            )
                        ),
                        ShiftLeft,
                        binary(
                            f64_to_float_literal(8f64),
                            ShiftRight,
                            f64_to_float_literal(3f64),
                        )
                    ))
                )
            ))
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_pow() {
        let tokens = vec![
            token(Literal, "1"),
            token(Star, ""),
            token(Literal, "2"),
            token(Power, ""),
            token(Literal, "3"),
            token(Power, ""),
            token(Literal, "4"),
            token(Plus, ""),
            token(Literal, "5"),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::Expr(binary(
                binary(
                    f64_to_float_literal(1f64),
                    Star,
                    binary(
                        f64_to_float_literal(2f64),
                        Power,
                        binary(
                            f64_to_float_literal(3f64),
                            Power,
                            f64_to_float_literal(4f64)
                        ),
                    ),
                ),
                Plus,
                f64_to_float_literal(5f64)
            )),
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_percent() {
        let tokens = vec![
            token(Literal, "1"),
            token(Percent, ""),
            token(Literal, "1"),
            token(Plus, ""),
            token(Literal, "5"),
            token(Percent, ""),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::Expr(binary(
                binary(
                    f64_to_float_literal(1f64),
                    Percent,
                    f64_to_float_literal(1f64)
                ),
                Plus,
                unary(Percent, f64_to_float_literal(5f64))
            ))
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_unit() {
        let tokens = vec![token(Literal, "1"), token(Identifier, "a")];

        let mut context = Context::new();
        context
            .symbol_table
            .get_mut()
            .insert(unit_decl("a", "b", var(super::DECL_UNIT)));

        assert_eq!(
            parse_with_context(&mut context, tokens).unwrap(),
            Stmt::Expr(unit("a", f64_to_float_literal(1f64)))
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_var_decl() {
        let tokens = vec![
            token(Identifier, "x"),
            token(Equals, ""),
            token(Literal, "1"),
            token(Plus, ""),
            token(Literal, "2"),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::VarDecl(
                Identifier::from_full_name("x"),
                binary(f64_to_float_literal(1f64), Plus, f64_to_float_literal(2f64))
            )
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_fn_decl() {
        let tokens = vec![
            token(Identifier, "f"),
            token(OpenParenthesis, ""),
            token(Identifier, "x"),
            token(ClosedParenthesis, ""),
            token(Equals, ""),
            token(Literal, "1"),
            token(Plus, ""),
            token(Identifier, "x"),
            token(Eof, ""),
        ];

        assert_eq!(
            parse(tokens).unwrap(),
            Stmt::FnDecl(
                Identifier::from_full_name("f"),
                vec![String::from("f-x")],
                binary(f64_to_float_literal(1f64), Plus, param_var("f", "x"))
            )
        );
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_fn_call() {
        let tokens = vec![
            token(Identifier, "f"),
            token(OpenParenthesis, ""),
            token(Literal, "1"),
            token(Plus, ""),
            token(Literal, "2"),
            token(ClosedParenthesis, ""),
            token(Plus, ""),
            token(Literal, "3"),
            token(Eof, ""),
        ];

        let mut context = Context::new();

        // Add the function to the symbol table first, in order to prevent errors.
        context.symbol_table.get_mut().set(Stmt::FnDecl(
            Identifier::from_full_name("f"),
            vec![String::from("x")],
            f64_to_float_literal(1f64),
        ));

        assert_eq!(
            parse_with_context(&mut context, tokens).unwrap(),
            Stmt::Expr(binary(
                Box::new(Expr::FnCall(
                    Identifier::from_full_name("f"),
                    vec![*binary(
                        f64_to_float_literal(1f64),
                        Plus,
                        f64_to_float_literal(2f64)
                    )]
                )),
                Plus,
                f64_to_float_literal(3f64)
            ))
        );
    }
}

/// A compiled plot expression with its own evaluator state. Sampling never
/// changes the session's variables, functions, units, angle mode, or `ans`.
pub struct PlotSampler {
    symbols: SymbolTable,
    angle_unit: String,
    recursion_limit: u32,
    timeout: u32,
    #[cfg(not(target_arch = "wasm32"))]
    interrupt_check: Option<fn() -> bool>,
    #[cfg(feature = "rug")]
    precision: u32,
    variable: Identifier,
    second: Option<Identifier>,
    expression: Expr,
}

impl PlotSampler {
    /// Evaluate one sample, giving it no more than `remaining_ms` of the
    /// caller's remaining wall-clock budget.
    pub fn sample(&mut self, parameter: f64, remaining_ms: u32) -> Result<(f64, f64), KalkError> {
        self.sample2(parameter, 0.0, remaining_ms)
    }

    pub fn sample2(
        &mut self,
        parameter: f64,
        second: f64,
        remaining_ms: u32,
    ) -> Result<(f64, f64), KalkError> {
        use crate::kalk_value::KalkValue;
        if let Some(name) = &self.second {
            self.symbols.set(Stmt::VarDecl(
                name.clone(),
                Box::new(Expr::Preevaluated(KalkValue::from(second))),
            ));
        }
        self.symbols.set(Stmt::VarDecl(
            self.variable.clone(),
            Box::new(Expr::Preevaluated(KalkValue::from(parameter))),
        ));
        let context = interpreter::Context::new(
            &mut self.symbols,
            &self.angle_unit,
            #[cfg(feature = "rug")]
            self.precision,
            Some(u128::from(self.timeout.min(remaining_ms))),
        )
        .set_max_recursion_depth(self.recursion_limit);
        #[cfg(not(target_arch = "wasm32"))]
        let context = match self.interrupt_check {
            Some(check) => context.set_interrupt_check(check),
            None => context,
        };
        let mut context = context;
        plot_number(interpreter::eval_expr(
            &mut context,
            &self.expression,
            None,
        )?)
    }
}

/// Compile an expression once for repeated sampling. Bounds are evaluated
/// before introducing the sampling variable, using the existing session.
pub fn prepare_plot(
    context: &mut Context,
    expression: &str,
    variable: &str,
    lower: &str,
    upper: &str,
    #[cfg(feature = "rug")] precision: u32,
) -> Result<(PlotSampler, f64, f64), KalkError> {
    prepare_plot_inner(
        context,
        expression,
        variable,
        None,
        lower,
        upper,
        #[cfg(feature = "rug")]
        precision,
    )
}

pub fn prepare_plane(
    context: &mut Context,
    expression: &str,
    real: &str,
    imaginary: &str,
    #[cfg(feature = "rug")] precision: u32,
) -> Result<PlotSampler, KalkError> {
    prepare_plot_inner(
        context,
        expression,
        real,
        Some(imaginary),
        "0",
        "1",
        #[cfg(feature = "rug")]
        precision,
    )
    .map(|(sampler, _, _)| sampler)
}

fn prepare_plot_inner(
    context: &mut Context,
    expression: &str,
    variable: &str,
    second: Option<&str>,
    lower: &str,
    upper: &str,
    #[cfg(feature = "rug")] precision: u32,
) -> Result<(PlotSampler, f64, f64), KalkError> {
    let mut sandbox = context.fork();
    let symbols = sandbox.symbol_table.get_mut();
    for name in std::iter::once(variable).chain(second) {
        let tokens = Lexer::new(name).lex();
        if !matches!(&tokens[..], [first, end] if first.kind == TokenKind::Identifier && first.value == name && end.kind == TokenKind::Eof)
            || name == "ans"
            || name == "i"
            || crate::prelude::is_constant(name)
            || symbols.contains_fn(name)
            || symbols.contains_unit(name)
        {
            return Err(KalkError::Expected(
                "an unreserved plot variable name".into(),
            ));
        }
    }
    if second == Some(variable) {
        return Err(KalkError::Expected(
            "two different plotting variables".into(),
        ));
    }

    let recursion_limit = context.max_recursion_depth.unwrap_or(96).min(96);
    let timeout = context.timeout.unwrap_or(60).min(60);
    #[cfg(feature = "rug")]
    let precision = precision.clamp(32, 256);

    let mut read_bound = |input| {
        let bound = plot_expression(&mut sandbox, input)?;
        let interpreter = interpreter::Context::new(
            sandbox.symbol_table.get_mut(),
            &context.angle_unit,
            #[cfg(feature = "rug")]
            precision,
            Some(u128::from(timeout)),
        )
        .set_max_recursion_depth(recursion_limit);
        #[cfg(not(target_arch = "wasm32"))]
        let interpreter = match context.interrupt_check {
            Some(check) => interpreter.set_interrupt_check(check),
            None => interpreter,
        };
        let mut interpreter = interpreter;
        let (real, imaginary) = plot_number(crate::interpreter::eval_expr(
            &mut interpreter,
            &bound,
            None,
        )?)?;
        if imaginary != 0.0 {
            return Err(KalkError::ExpectedReal);
        }
        Ok(real)
    };
    let lower = read_bound(lower)?;
    let upper = read_bound(upper)?;
    if lower >= upper {
        return Err(KalkError::Expected("finite, increasing plot bounds".into()));
    }

    // Analyse the body like an ordinary one-argument function. This
    // namespaces the sampling variable, so functions called by the plot
    // keep their original globals even when a name is being sampled.
    let scope = Identifier::from_full_name("#plot");
    let variable = Identifier::parameter_from_name(variable, &scope.full_name);
    let second = second.map(|name| Identifier::parameter_from_name(name, &scope.full_name));
    sandbox.tokens = Lexer::new(expression).lex();
    sandbox.pos = 0;
    let raw = match parse_stmt(&mut sandbox)? {
        Stmt::Expr(body)
            if is_at_end(&sandbox) && !matches!(*body, Expr::Binary(_, TokenKind::Equals, _)) =>
        {
            body
        }
        _ => {
            return Err(KalkError::Expected(
                "one plot expression without assignments".into(),
            ))
        }
    };
    let function = Stmt::FnDecl(
        scope,
        std::iter::once(&variable)
            .chain(second.as_ref())
            .map(|name| name.full_name.clone())
            .collect(),
        raw,
    );
    let expression = match analysis::analyse_stmt(sandbox.symbol_table.get_mut(), function)? {
        Stmt::FnDecl(_, _, body)
            if !matches!(*body, Expr::Equation(..) | Expr::EquationSystem(..)) =>
        {
            *body
        }
        _ => {
            return Err(KalkError::Expected(
                "one plot expression without equations".into(),
            ))
        }
    };
    Ok((
        PlotSampler {
            symbols: sandbox.symbol_table.into_inner(),
            angle_unit: context.angle_unit.clone(),
            recursion_limit,
            timeout,
            #[cfg(not(target_arch = "wasm32"))]
            interrupt_check: context.interrupt_check,
            #[cfg(feature = "rug")]
            precision,
            variable,
            second,
            expression,
        },
        lower,
        upper,
    ))
}

fn plot_expression(context: &mut Context, input: &str) -> Result<Expr, KalkError> {
    let mut statements = parse(context, input)?;
    if statements.len() != 1 {
        return Err(KalkError::Expected("one plot expression".into()));
    }
    match statements.pop() {
        Some(Stmt::Expr(expression))
            if !matches!(*expression, Expr::Equation(..) | Expr::EquationSystem(..)) =>
        {
            Ok(*expression)
        }
        _ => Err(KalkError::Expected(
            "one plot expression without assignments or equations".into(),
        )),
    }
}

fn plot_number(value: crate::kalk_value::KalkValue) -> Result<(f64, f64), KalkError> {
    use crate::kalk_value::KalkValue;
    match value {
        KalkValue::Number(real, imaginary, None) => {
            let pair = (crate::primitive!(real), crate::primitive!(imaginary));
            if pair.0.is_finite()
                && pair.1.is_finite()
                && !(pair.0 == 0.0 && real != 0.0)
                && !(pair.1 == 0.0 && imaginary != 0.0)
            {
                Ok(pair)
            } else {
                Err(KalkError::Expected(
                    "a finite, representable plot value".into(),
                ))
            }
        }
        KalkValue::Number(..) => Err(KalkError::InvalidUnit),
        _ => Err(KalkError::Expected("a scalar number to plot".into())),
    }
}

impl Context {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_interrupt_check(mut self, check: fn() -> bool) -> Self {
        self.interrupt_check = Some(check);
        self
    }

    /// Copy the evaluation state for a speculative or atomic calculation.
    /// Parser scratch data is fresh; user variables, functions and units are independent.
    pub fn fork(&mut self) -> Self {
        Self {
            tokens: Vec::new(),
            pos: 0,
            symbol_table: Cell::new(self.symbol_table.get_mut().clone()),
            angle_unit: self.angle_unit.clone(),
            timeout: self.timeout,
            #[cfg(not(target_arch = "wasm32"))]
            interrupt_check: self.interrupt_check,
            parsing_unit_decl: false,
            unit_decl_base_unit: None,
            other_radix: None,
            current_stmt_start_pos: 0,
            quadrature_variables: Vec::new(),
            max_recursion_depth: self.max_recursion_depth,
        }
    }

    /// Character offset of the parser's current token after a syntax error.
    pub fn error_offset(&self) -> Option<usize> {
        self.tokens.get(self.pos).map(|token| token.span.0)
    }
}

/// Whether this identifier names a function provided by the evaluator.
pub fn is_builtin_function(name: &str) -> bool {
    crate::prelude::is_prelude_func(name)
}

/// Locate an unambiguous function call for a diagnostic.
pub fn function_offset(input: &str, name: &str) -> Option<usize> {
    let tokens = Lexer::new(input).lex();
    let mut hits = tokens
        .windows(2)
        .filter(|pair| pair[0].value == name && pair[1].kind == TokenKind::OpenParenthesis);
    let offset = hits.next()?.first()?.span.0;
    if hits.next().is_none() {
        Some(offset)
    } else {
        None
    }
}

/// Recover the source spelling of a possible misspelt call when an implicit
/// product produced an undefined leading variable.
pub fn unresolved_call(input: &str, undefined: &str) -> Option<(String, usize)> {
    let tokens = Lexer::new(input).lex();
    let mut matching = tokens.windows(2).filter(|pair| {
        pair[0].kind == TokenKind::Identifier
            && pair[1].kind == TokenKind::OpenParenthesis
            && pair[0].span.1 == pair[1].span.0
            && pair[0].value.starts_with(undefined)
            && !crate::prelude::is_prelude_func(&pair[0].value)
    });
    let candidate = matching.next()?.first()?;
    if matching.next().is_some() {
        return None;
    }
    Some((candidate.value.clone(), candidate.span.0))
}

impl Context {
    /// Compare persistent definitions, excluding the previous answer.
    pub fn definitions_equal(&mut self, other: &mut Self) -> bool {
        self.symbol_table
            .get_mut()
            .same_definitions(other.symbol_table.get_mut())
    }

    /// User-defined names, excluding built-in constants and the previous answer.
    pub fn user_definitions(&mut self) -> Vec<(String, &'static str)> {
        let table = self.symbol_table.get_mut();
        let mut result = table
            .hashmap
            .values()
            .filter_map(|statement| match statement {
                Stmt::VarDecl(id, _)
                    if !matches!(id.full_name.as_str(), "i" | "ans")
                        && !id.full_name.starts_with(['$', '.']) =>
                {
                    Some((id.full_name.clone(), "variable"))
                }
                Stmt::FnDecl(id, _, _) => Some((id.full_name.clone(), "function")),
                Stmt::UnitDecl(from, to, _) if !is_default_unit_pair(from, to) => {
                    Some((from.clone(), "unit"))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        result.sort_unstable();
        result.dedup();
        result
    }

    /// Remove user definitions matching a name, preserving built-in constants and angle units.
    pub fn forget_definition(&mut self, name: &str) -> bool {
        if matches!(name, "i" | "ans" | "rad" | "deg") || crate::prelude::is_constant(name) {
            return false;
        }
        let table = self.symbol_table.get_mut();
        let mut removed = table.get_and_remove_var(name).is_some();
        removed |= table.get_and_remove_fn(name).is_some();
        let before = table.hashmap.len();
        table
            .hashmap
            .retain(|_, stmt| !matches!(stmt, Stmt::UnitDecl(a,b,_) if a == name || b == name));
        if table.hashmap.len() != before {
            removed = true;
            table.unit_types.clear();
            for statement in table.hashmap.values() {
                if let Stmt::UnitDecl(a, b, _) = statement {
                    table.unit_types.insert(a.clone(), ());
                    table.unit_types.insert(b.clone(), ());
                }
            }
        }
        removed
    }
}

fn is_default_unit_pair(a: &str, b: &str) -> bool {
    matches!((a, b), ("rad", "deg") | ("deg", "rad"))
}

impl Context {
    /// The public names and ordered argument names of user-defined functions.
    pub fn user_function_signatures(&mut self) -> Vec<(String, Vec<String>)> {
        let table = self.symbol_table.get_mut();
        let mut signatures = table
            .hashmap
            .values()
            .filter_map(|statement| match statement {
                Stmt::FnDecl(id, parameters, _) if !id.full_name.starts_with(['$', '.']) => {
                    let prefix = format!("{}-", id.pure_name);
                    let arguments = parameters
                        .iter()
                        .map(|parameter| {
                            parameter
                                .strip_prefix(&prefix)
                                .unwrap_or(parameter)
                                .to_string()
                        })
                        .collect();
                    Some((id.full_name.clone(), arguments))
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        signatures.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        signatures
    }
}

/// Format a bounded symbolic expression under the stated real-variable
/// assumption. No user definitions or numeric operations are executed.
pub fn simplify_real(
    context: &mut Context,
    input: &str,
    variable: &str,
) -> Result<String, KalkError> {
    let lexed = Lexer::new(variable).lex();
    let valid = matches!(lexed.as_slice(),[token,eof] if token.kind == TokenKind::Identifier && token.value == variable && eof.kind == TokenKind::Eof);
    if !valid
        || variable.len() > 64
        || crate::prelude::is_constant(variable)
        || crate::prelude::is_prelude_func(variable)
        || matches!(variable, "i" | "ans")
        || context.symbol_table.get_mut().contains_unit(variable)
    {
        return Err(KalkError::EvaluationError(
            "Expected an unreserved variable name for the real assumption".into(),
        ));
    }
    let mut scratch = context.fork();
    // In this isolated symbolic context the chosen name is a variable,
    // even if the calculator session defines a function with that name.
    scratch.symbol_table.get_mut().get_and_remove_fn(variable);
    let id = Identifier::from_full_name(variable);
    scratch
        .symbol_table
        .get_mut()
        .insert(Stmt::VarDecl(id, Box::new(Expr::Literal(crate::float!(0)))));
    let statements = parse(&mut scratch, input)?;
    let [Stmt::Expr(expr)] = statements.as_slice() else {
        return Err(KalkError::UnableToParseExpression);
    };
    crate::real_simplify::simplify(expr, variable)
}

/// Exact rational/Boolean signature of a single expression or literal
/// vector/matrix of exact components. None means proof unavailable.
pub fn answer_signature(context: &mut Context, source: &str) -> Option<String> {
    let mut scratch = context.fork();
    let statements = parse(&mut scratch, source).ok()?;
    let [statement] = statements.as_slice() else {
        return None;
    };
    crate::answer_signature::for_statement(
        statement,
        &scratch.tokens,
        scratch.symbol_table.get_mut(),
    )
}

/// Optional numerical reruns in an isolated copy of the pre-evaluation
/// state. Commit only the chosen successful result. Display labels never
/// promise a certified error bound.
#[cfg(feature = "rug")]
pub fn eval_auto_precision(
    context: &mut Context,
    source: &str,
    bits: u32,
    digits: u32,
) -> Result<Option<CalculationResult>, KalkError> {
    use crate::kalk_value::KalkValue::Number;
    if !(1..=128).contains(&digits) {
        return Err(KalkError::EvaluationError(
            "Automatic precision target must be from 1 to 128 digits".into(),
        ));
    }
    let mut selected = context.fork();
    let mut result = eval(&mut selected, source, bits)?;
    let Some(ref mut previous) = result else {
        *context = selected;
        return Ok(result);
    };
    if !previous.is_approximation()
        || !matches!(previous.value(), Number(..))
        || !previous.value().is_finite()
    {
        *context = selected;
        return Ok(result);
    }
    let mut precision = bits;
    let mut reruns = 0;
    let mut stable = false;
    let mut failed = false;
    for _ in 0..3 {
        if precision >= 16_384 {
            break;
        }
        let next = precision.saturating_mul(2).min(16_384);
        let mut trial = context.fork();
        let candidate = match eval(&mut trial, source, next) {
            Ok(Some(value)) => value,
            Ok(None) | Err(_) => {
                failed = true;
                break;
            }
        };
        let (Number(a, b, u), Number(c, d, v)) = (previous.value(), candidate.value()) else {
            failed = true;
            break;
        };
        if u != v || !candidate.value().is_finite() {
            failed = true;
            break;
        }
        let distance = (c.clone() - a).hypot(&(d.clone() - b));
        let scale = c.clone().hypot(d).max(&a.clone().hypot(b)).clone();
        stable =
            next >= digits.saturating_mul(4) && distance <= scale * 10f64.powi(-(digits as i32));
        *previous = candidate;
        selected = trial;
        precision = next;
        reruns += 1;
        if stable {
            break;
        }
    }
    let reason = if failed {
        "a higher-precision retry failed"
    } else if stable {
        "successive values agree"
    } else {
        "precision or attempt budget exhausted"
    };
    let reason_ru = if failed {
        "повтор с повышенной точностью не удался"
    } else if stable {
        "соседние результаты согласуются"
    } else {
        "исчерпан лимит точности или числа повторов"
    };
    previous.append_trace(
        format!("Automatic precision: {reruns} reruns; {precision} bits; {reason}. Agreement is not an error bound."),
        format!("Автоповышение точности: повторов {reruns}; {precision} бит; {reason_ru}. Совпадение не доказывает границу ошибки.")
    );
    *context = selected;
    Ok(result)
}
