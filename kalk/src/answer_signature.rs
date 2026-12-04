use crate::{
    ast::{Expr, Stmt},
    exact,
    lexer::{Token, TokenKind},
    symbol_table::SymbolTable,
};
use std::fmt::Write;

fn count(e: &Expr) -> Option<usize> {
    Some(match e {
        Expr::Literal(_) => 1,
        Expr::Var(_) | Expr::Boolean(_) => 0,
        Expr::Group(e) | Expr::Unary(_, e) => count(e)?,
        Expr::Binary(a, _, b) => count(a)?.checked_add(count(b)?)?,
        Expr::FnCall(_, args) | Expr::Vector(args) => args
            .iter()
            .try_fold(0usize, |n, a| n.checked_add(count(a)?))?,
        Expr::Matrix(rows) => rows
            .iter()
            .flatten()
            .try_fold(0usize, |n, a| n.checked_add(count(a)?))?,
        _ => return None,
    })
}

fn scan(
    e: &Expr,
    tokens: &[Token],
    i: &mut usize,
    symbols: &SymbolTable,
    out: &mut String,
    fuel: &mut usize,
) -> Option<()> {
    *fuel = fuel.checked_sub(1)?;
    match e {
        Expr::Group(a) => scan(a, tokens, i, symbols, out, fuel)?,
        Expr::Vector(a) => {
            write!(out, "V{}(", a.len()).ok()?;
            for e in a {
                scan(e, tokens, i, symbols, out, fuel)?;
            }
            out.push(')');
        }
        Expr::Matrix(rows) => {
            write!(out, "M{}(", rows.len()).ok()?;
            for row in rows {
                write!(out, "R{}(", row.len()).ok()?;
                for e in row {
                    scan(e, tokens, i, symbols, out, fuel)?;
                }
                out.push(')');
            }
            out.push(')');
        }
        leaf => {
            let limit = i.checked_add(count(leaf)?)?;
            let plan = exact::plan(leaf, tokens.get(*i..limit)?)?;
            *i = limit;
            if let Some(value) = plan.evaluate(symbols).ok()? {
                write!(out, "Q{};", exact::display(&value)).ok()?;
            } else if let Some(value) = plan.evaluate_comparison(symbols).ok()? {
                out.push_str(if value { "T;" } else { "F;" });
            } else {
                return None;
            }
        }
    }
    Some(())
}
pub(crate) fn for_statement(
    stmt: &Stmt,
    tokens: &[Token],
    symbols: &SymbolTable,
) -> Option<String> {
    let Stmt::Expr(e) = stmt else {
        return None;
    };
    let mut out = String::new();
    let literals = tokens
        .iter()
        .filter(|t| t.kind == TokenKind::Literal)
        .cloned()
        .collect::<Vec<_>>();
    let mut i = 0;
    scan(e, &literals, &mut i, symbols, &mut out, &mut 4096)?;
    (i == literals.len()).then_some(out)
}
