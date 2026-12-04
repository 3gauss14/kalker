//! Conservative, non-evaluating algebra for an explicitly real variable.
use crate::{ast::Expr, errors::KalkError, lexer::TokenKind};

fn unsupported() -> KalkError {
    KalkError::EvaluationError("Symbolic simplification supports bounded scalar arithmetic, calls and small integer literals".into())
}
fn ungroup(mut e: &Expr) -> &Expr {
    while let Expr::Group(inner) = e {
        e = inner;
    }
    e
}
fn number(e: &Expr) -> Option<i64> {
    let Expr::Literal(n) = ungroup(e) else {
        return None;
    };
    if n.clone().fract() != 0.0 || n < &(-1_000_000.0) || n > &1_000_000.0 {
        return None;
    }
    Some(crate::primitive!(n.clone()) as i64)
}
fn named(e: &Expr, variable: &str) -> bool {
    matches!(ungroup(e),Expr::Var(id) if id.full_name==variable)
}
fn wrapped(e: &Expr, function: &str, variable: &str) -> bool {
    matches!(ungroup(e),Expr::FnCall(id,args) if id.full_name==function && args.len()==1 && named(&args[0],variable))
}
fn render(e: &Expr, variable: &str, fuel: &mut usize) -> Result<String, KalkError> {
    *fuel = fuel.checked_sub(1).ok_or_else(unsupported)?;
    let e = ungroup(e);
    match e {
        Expr::Literal(_) => number(e).map(|n| n.to_string()).ok_or_else(unsupported),
        Expr::Var(id) => Ok(id.full_name.clone()),
        Expr::Unary(TokenKind::Minus, a) => Ok(format!("-({})", render(a, variable, fuel)?)),
        Expr::Binary(a, op, b) => {
            if matches!(op, TokenKind::Plus | TokenKind::Minus) && number(b) == Some(0) {
                return render(a, variable, fuel);
            }
            if matches!(op, TokenKind::Plus) && number(a) == Some(0) {
                return render(b, variable, fuel);
            }
            if matches!(op, TokenKind::Star | TokenKind::Slash) && number(b) == Some(1) {
                return render(a, variable, fuel);
            }
            if matches!(op, TokenKind::Star) && number(a) == Some(1) {
                return render(b, variable, fuel);
            }
            if matches!(op, TokenKind::Power) && number(b) == Some(2) && wrapped(a, "abs", variable)
            {
                return Ok(format!("{variable}^2"));
            }
            let op = match op {
                TokenKind::Plus => "+",
                TokenKind::Minus => "-",
                TokenKind::Star => "*",
                TokenKind::Slash => "/",
                TokenKind::Power => "^",
                _ => return Err(unsupported()),
            };
            Ok(format!(
                "({} {op} {})",
                render(a, variable, fuel)?,
                render(b, variable, fuel)?
            ))
        }
        Expr::FnCall(id, args) => {
            if matches!(id.full_name.as_str(), "sqrt" | "√")
                && args.len() == 1
                && matches!(ungroup(&args[0]),Expr::Binary(a,TokenKind::Power,b) if named(a,variable)&&number(b)==Some(2))
            {
                return Ok(format!("abs({variable})"));
            }
            if id.full_name == "ln" && args.len() == 1 && wrapped(&args[0], "exp", variable) {
                return Ok(variable.into());
            }
            let mut shown = Vec::new();
            for a in args {
                shown.push(render(a, variable, fuel)?);
            }
            Ok(format!("{}({})", id.full_name, shown.join(", ")))
        }
        _ => Err(unsupported()),
    }
}

pub(crate) fn simplify(e: &Expr, variable: &str) -> Result<String, KalkError> {
    render(e, variable, &mut 256)
}
