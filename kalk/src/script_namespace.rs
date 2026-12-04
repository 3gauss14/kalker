//! Text-level linking for opt-in namespaces in the local script loader.
//! The lexer supplies source spans; module linking never evaluates a script.
use crate::{
    ast::{Expr, Stmt},
    errors::KalkError,
    lexer::{Lexer, TokenKind},
    parser::{self, Context},
};
use std::collections::BTreeSet;

fn failure(message: impl Into<String>) -> KalkError {
    KalkError::EvaluationError(message.into())
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name.bytes().all(|b| b.is_ascii_alphabetic())
        && !crate::prelude::is_constant(name)
        && !crate::prelude::is_prelude_func(name)
        && !matches!(
            name,
            "i" | "ans"
                | "unit"
                | "to"
                | "mod"
                | "true"
                | "false"
                | "if"
                | "otherwise"
                | "and"
                | "or"
                | "not"
        )
}

pub fn linked_name(alias: &str, name: &str) -> String {
    // All unambiguous ASCII-letter identifiers; encode the alias length so
    // "ab::c" cannot collide with "a::bc".
    let n = alias.len().min(675);
    let hi = char::from(b'a' + (n / 26) as u8);
    let lo = char::from(b'a' + (n % 26) as u8);
    format!("zzkalknamespace{hi}{lo}{alias}{name}")
}

fn replacements(source: &str, mut edits: Vec<(usize, usize, String)>) -> Result<String, KalkError> {
    let offsets = source
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(source.len()))
        .collect::<Vec<_>>();
    edits.sort_unstable_by_key(|e| e.0);
    let mut output = String::new();
    let mut at = 0;
    for (begin, end, next) in edits {
        let start = *offsets
            .get(begin)
            .ok_or_else(|| failure("Invalid module name span"))?;
        let limit = *offsets
            .get(end)
            .ok_or_else(|| failure("Invalid module name span"))?;
        if start < at || limit < start {
            return Err(failure("Overlapping module names"));
        }
        output.push_str(&source[at..start]);
        output.push_str(&next);
        at = limit;
    }
    output.push_str(&source[at..]);
    Ok(output)
}

fn base_name(name: &str) -> &str {
    let name = name.trim_end_matches('\'');
    name.split_once('_').map_or(name, |(base, _)| base)
}

/// Remove only alias separators for parse-only editor diagnostics, keeping
/// every character offset, leaving actual module resolution to file checking.
pub fn mask_links_for_editor(
    source: &str,
    aliases: &BTreeSet<String>,
) -> Result<String, KalkError> {
    let tokens = Lexer::new(source).lex();
    let mut edits = Vec::new();
    for four in tokens.windows(4) {
        let [a, c, d, b] = four else { unreachable!() };
        if a.kind == TokenKind::Identifier
            && c.kind == TokenKind::Colon
            && d.kind == TokenKind::Colon
            && b.kind == TokenKind::Identifier
            && c.span.1 == d.span.0
        {
            if !aliases.contains(&a.value) {
                return Err(failure(format!("Unknown script namespace '{}'", a.value)));
            }
            edits.push((a.span.0, b.span.0, " ".repeat(b.span.0 - a.span.0)));
        }
    }
    replacements(source, edits)
}

/// Rewrite known `alias::member` references anywhere in the script body.
pub fn link_references(
    source: &str,
    aliases: &std::collections::BTreeMap<String, BTreeSet<String>>,
) -> Result<String, KalkError> {
    let tokens = Lexer::new(source).lex();
    let mut edits = Vec::new();
    for four in tokens.windows(4) {
        let [a, c, d, b] = four else { unreachable!() };
        if a.kind == TokenKind::Identifier
            && c.kind == TokenKind::Colon
            && d.kind == TokenKind::Colon
            && b.kind == TokenKind::Identifier
            && c.span.1 == d.span.0
        {
            let Some(members) = aliases.get(&a.value) else {
                return Err(failure(format!("Unknown script namespace '{}'", a.value)));
            };
            let base = base_name(&b.value);
            if !members.contains(base) {
                return Err(failure(format!(
                    "Namespace '{}' has no member '{}'",
                    a.value, base
                )));
            }
            edits.push((a.span.0, b.span.0 + base.len(), linked_name(&a.value, base)));
        }
    }
    replacements(source, edits)
}

fn bounded_expr(expr: &Expr, depth: usize) -> bool {
    if depth > 64 {
        return false;
    }
    let next = |e: &Expr| bounded_expr(e, depth + 1);
    match expr {
        Expr::Var(_) | Expr::Literal(_) | Expr::Boolean(_) | Expr::Preevaluated(_) => true,
        Expr::Binary(a, op, b) => *op != TokenKind::Colon && next(a) && next(b),
        Expr::Unary(_, a) | Expr::Group(a) => next(a),
        Expr::FnCall(id, args) => {
            !matches!(
                id.full_name.as_str(),
                "sum"
                    | "prod"
                    | "integrate"
                    | "contourint"
                    | "gaussquad"
                    | "roots"
                    | "rootcheck"
                    | "integratecheck"
            ) && crate::numerical::extensions::bindings(&id.full_name).is_empty()
                && args.iter().all(next)
        }
        Expr::Piecewise(pieces) => pieces.iter().all(|p| next(&p.expr) && next(&p.condition)),
        Expr::Vector(v) => v.iter().all(next),
        Expr::Matrix(rows) => rows.iter().flatten().all(next),
        Expr::Indexer(value, indices) => next(value) && indices.iter().all(next),
        _ => false,
    }
}

/// Check and qualify a definitions-only module. Reject local parameter/export
/// collisions rather than applying a capture-prone textual substitution.
pub fn qualify(source: &str, alias: &str) -> Result<(String, BTreeSet<String>), KalkError> {
    if !valid_name(alias) {
        return Err(failure(
            "Module alias must be an unreserved ASCII-letter name",
        ));
    }
    let mut ctx = Context::new();
    let definitions = parser::parse(&mut ctx, source)?;
    let mut names = BTreeSet::new();
    for statement in &definitions {
        let name = match statement {
            Stmt::VarDecl(id, expr) if bounded_expr(expr, 0) => &id.full_name,
            Stmt::FnDecl(id, _, expr) if bounded_expr(expr, 0) => &id.full_name,
            _ => {
                return Err(failure(
                    "Namespaced modules contain only bounded variable and function definitions",
                ))
            }
        };
        if !valid_name(name) || !names.insert(name.clone()) {
            return Err(failure("Duplicate or invalid module export"));
        }
    }
    for statement in definitions {
        if let Stmt::FnDecl(_, parameters, _) = statement {
            if parameters
                .iter()
                .any(|a| names.contains(a.rsplit('-').next().unwrap_or(a)))
            {
                return Err(failure(
                    "A module function parameter may not shadow an export",
                ));
            }
        }
    }
    let tokens = Lexer::new(source).lex();
    let edits = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Identifier && names.contains(base_name(&t.value)))
        .map(|t| {
            let b = base_name(&t.value);
            (t.span.0, t.span.0 + b.len(), linked_name(alias, b))
        })
        .collect();
    Ok((replacements(source, edits)?, names))
}
