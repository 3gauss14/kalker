use crate::text_utils::{is_subscript, is_superscript};
use std::iter::Peekable;
use std::str;
use std::str::Chars;

#[derive(Clone, Debug, PartialEq, Eq, Copy)]
pub enum TokenKind {
    Unknown,
    Literal,
    Identifier,

    Plus,
    Minus,
    Star,
    Slash,
    ShiftLeft,
    ShiftRight,
    Power,
    Transpose,
    Exclamation,
    Percent,
    Tick,
    GreaterThan,
    LessThan,
    Equals,
    NotEquals,
    GreaterOrEquals,
    LessOrEquals,
    And,
    Or,
    Not,
    True,
    False,

    UnitKeyword,
    ToKeyword,
    IfKeyword,
    OtherwiseKeyword,

    Pipe,
    OpenCeil,
    ClosedCeil,
    OpenFloor,
    ClosedFloor,
    OpenParenthesis,
    ClosedParenthesis,
    OpenBracket,
    OpenDoubleBracket,
    ClosedBracket,
    ClosedDoubleBracket,
    OpenBrace,
    ClosedBrace,
    Comma,
    Colon,
    Semicolon,
    Newline,

    Eof,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub value: String,
    pub span: (usize, usize),
}

pub struct Lexer<'a> {
    chars: Peekable<Chars<'a>>,
    index: usize,
    other_radix: Option<u8>,
    mixed_radixes: bool,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Lexer {
            chars: source.chars().peekable(),
            index: 0,
            other_radix: None,
            mixed_radixes: false,
        }
    }

    pub fn lex(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();

        loop {
            let next = self.next();
            let done = next.kind == TokenKind::Eof;
            tokens.push(next);
            if done {
                break;
            }
        }

        tokens
    }

    pub fn get_other_radix(&self) -> Option<u8> {
        self.other_radix
    }

    fn next(&mut self) -> Token {
        let eof = build(TokenKind::Eof, "", (self.index, self.index));
        let mut c = if let Some(c) = self.peek() {
            c
        } else {
            return eof;
        };

        while c == ' ' || c == '\t' || c == '\r' {
            if self.advance().is_none() {
                return eof;
            }

            c = if let Some(c) = self.peek() {
                c
            } else {
                return eof;
            }
        }

        if c.is_ascii_digit() || c == '.' {
            return self.next_number_literal();
        }

        if is_valid_identifier(Some(c)) {
            return self.next_identifier();
        }

        let span = (self.index, self.index + 1);
        let token = match c {
            '+' => build(TokenKind::Plus, "", span),
            '-' => build(TokenKind::Minus, "", span),
            '*' | '×' | '⋅' | '·' => build(TokenKind::Star, "", span),
            '/' | '÷' => build(TokenKind::Slash, "", span),
            '^' => build(TokenKind::Power, "", span),
            '|' => build(TokenKind::Pipe, "", span),
            '⌈' => build(TokenKind::OpenCeil, "", span),
            '⌉' => build(TokenKind::ClosedCeil, "", span),
            '⌊' => build(TokenKind::OpenFloor, "", span),
            '⌋' => build(TokenKind::ClosedFloor, "", span),
            '(' => build(TokenKind::OpenParenthesis, "", span),
            ')' => build(TokenKind::ClosedParenthesis, "", span),
            '[' => build(TokenKind::OpenBracket, "", span),
            ']' => build(TokenKind::ClosedBracket, "", span),
            '⟦' => build(TokenKind::OpenDoubleBracket, "", span),
            '⟧' => build(TokenKind::ClosedDoubleBracket, "", span),
            '{' => build(TokenKind::OpenBrace, "", span),
            '}' => build(TokenKind::ClosedBrace, "", span),
            '!' => build(TokenKind::Exclamation, "", span),
            '=' => build(TokenKind::Equals, "", span),
            '>' => build(TokenKind::GreaterThan, "", span),
            '<' => build(TokenKind::LessThan, "", span),
            '∧' => build(TokenKind::And, "", span),
            '∨' => build(TokenKind::Or, "", span),
            '¬' => build(TokenKind::Not, "", span),
            ',' => build(TokenKind::Comma, "", span),
            ':' => build(TokenKind::Colon, "", span),
            ';' => build(TokenKind::Semicolon, "", span),
            '\n' => build(TokenKind::Newline, "", span),
            '%' => build(TokenKind::Percent, "", span),
            '\'' => build(TokenKind::Tick, "", span),
            '≠' => build(TokenKind::NotEquals, "", span),
            '≥' => build(TokenKind::GreaterOrEquals, "", span),
            '≤' => build(TokenKind::LessOrEquals, "", span),
            'ᵀ' => build(TokenKind::Transpose, "", span),
            // Some of the special symbols will be lexed here,
            // so that they don't merge with other symbols.
            'π' => build(TokenKind::Identifier, "pi", span),
            '√' => build(TokenKind::Identifier, "sqrt", span),
            'τ' => build(TokenKind::Identifier, "tau", span),
            'ϕ' => build(TokenKind::Identifier, "phi", span),
            'Γ' => build(TokenKind::Identifier, "gamma", span),
            '∏' => build(TokenKind::Identifier, "prod", span),
            _ => build(TokenKind::Unknown, "", span),
        };

        self.advance();

        // Handle tokens with two characters
        match (token.kind, self.peek()) {
            (TokenKind::Star, Some('*')) => {
                self.advance();
                return build(TokenKind::Power, "", span);
            }
            (TokenKind::Star, Some('⋅')) => {
                self.advance();
                return build(TokenKind::Power, "", span);
            }
            (TokenKind::LessThan, Some('<')) => {
                self.advance();
                return build(TokenKind::ShiftLeft, "", span);
            }
            (TokenKind::GreaterThan, Some('>')) => {
                self.advance();
                return build(TokenKind::ShiftRight, "", span);
            }
            (TokenKind::OpenBracket, Some('[')) => {
                self.advance();
                return build(TokenKind::OpenDoubleBracket, "", span);
            }
            (TokenKind::ClosedBracket, Some(']')) => {
                self.advance();
                return build(TokenKind::ClosedDoubleBracket, "", span);
            }
            (TokenKind::Exclamation, Some('=')) => {
                self.advance();
                return build(TokenKind::NotEquals, "", span);
            }
            (TokenKind::GreaterThan, Some('=')) => {
                self.advance();
                return build(TokenKind::GreaterOrEquals, "", span);
            }
            (TokenKind::LessThan, Some('=')) => {
                self.advance();
                return build(TokenKind::LessOrEquals, "", span);
            }
            _ => (),
        }

        token
    }

    fn next_number_literal(&mut self) -> Token {
        let start = self.index;
        let mut value = String::new();
        let mut prefix = None;
        if self.peek() == Some('0') {
            prefix = match self.chars.clone().nth(1) {
                Some('b' | 'B') => Some(2),
                Some('o' | 'O') => Some(8),
                Some('x' | 'X') => Some(16),
                _ => None,
            };
            if prefix.is_some() {
                self.advance();
                self.advance();
            }
        }

        // Digit-leading suffixed literals can have alphabetic digits, unlike
        // unsuffixed decimals (where e.g. 2a stays implicit multiplication).
        let explicit_base = if prefix.is_none() {
            let mut tail = self.chars.clone();
            let mut digits = String::new();
            while tail
                .peek()
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '.')
            {
                digits.push(tail.next().unwrap());
            }
            let base = if tail.peek() == Some(&'_') {
                tail.next();
                tail.take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u8>()
                    .ok()
            } else {
                crate::text_utils::parse_subscript(tail.take_while(is_subscript))
            };
            base.filter(|base| {
                (11..=36).contains(base)
                    && digits
                        .chars()
                        .all(|c| c == '.' || c.is_digit((*base).into()))
            })
        } else {
            prefix
        };

        let mut scientific = false;
        while let Some(c) = self.peek() {
            if explicit_base.is_none()
                && !scientific
                && matches!(c, 'e' | 'E')
                && !value.ends_with([' ', '\t'])
                && !value.contains('_')
                && value.chars().any(|c| c.is_ascii_digit())
            {
                let mut after = self.chars.clone().skip(1);
                let next = after.next();
                let digit = if matches!(next, Some('+' | '-')) {
                    after.next()
                } else {
                    next
                };
                if !digit.is_some_and(|d| d.is_ascii_digit()) {
                    break;
                }
                scientific = true;
                value.push(self.advance().unwrap());
                if matches!(self.peek(), Some('+' | '-')) {
                    value.push(self.advance().unwrap());
                }
            } else if c.is_ascii_digit()
                || explicit_base.is_some_and(|base| c.is_digit(base.into()))
                || c == '.'
                || c == '_'
                || c == ' '
                || c == '\t'
            {
                value.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        let mut subscript = String::new();
        while self
            .peek()
            .is_some_and(|c| crate::text_utils::is_subscript(&c))
        {
            subscript.push(self.advance().unwrap());
        }
        let base = if !subscript.is_empty() {
            value.push('_');
            value.push_str(&crate::text_utils::subscript_to_normal(subscript.chars()));
            let base = crate::text_utils::parse_subscript(subscript.chars());
            if prefix.is_some() && prefix != base {
                value.push_str(&format!("_{}", prefix.unwrap()));
            }
            base
        } else if let Some(base) = prefix {
            value.push_str(&format!("_{base}"));
            Some(base)
        } else {
            value
                .split_once('_')
                .and_then(|(_, base)| base.trim().parse().ok())
        };
        if let Some(base) = base.filter(|base| *base != 10 && !self.mixed_radixes) {
            if self.other_radix.is_some_and(|other| other != base) {
                self.other_radix = None;
                self.mixed_radixes = true;
            } else {
                self.other_radix = Some(base);
            }
        }

        build(TokenKind::Literal, &value, (start, self.index))
    }

    fn next_identifier(&mut self) -> Token {
        let start = self.index;
        let mut end = start;
        let mut value = String::new();
        let mut subscript = String::new();

        while is_valid_identifier(self.peek()) {
            let c = self.peek().unwrap();

            // If the current character is an underscore, allow a number next.
            // This is to allow the notation like the following: x_1
            if c == '_' {
                self.advance();
                let num = self.next().value;
                value.push('_');
                value.push_str(num.trim_end()); // Trim, since the number_literal function allows whitespace, which identifiers should not contain.
                break;
            }

            // Only allow identifiers with a special character to have *one* character. No more.
            // Break the loop if it isn't the first run and the current character is a special character.
            if end - start > 0
                && !(c.is_ascii_alphabetic()
                    || c == '\''
                    || c == '_'
                    || is_superscript(&c)
                    || is_subscript(&c))
            {
                break;
            }

            if is_subscript(&c) {
                subscript.push(c);
            } else {
                value.push(c);
            }

            end += 1;
            self.advance();
        }

        let kind = match value.as_ref() {
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "mod" => TokenKind::Percent,
            "unit" => TokenKind::UnitKeyword,
            "to" => TokenKind::ToKeyword,
            "if" => TokenKind::IfKeyword,
            "otherwise" => TokenKind::OtherwiseKeyword,
            _ => TokenKind::Identifier,
        };

        let value = match value.as_ref() {
            "Σ" | "∑" => String::from("sum"),
            "∏" => String::from("prod"),
            "∫" | "integral" => String::from("integrate"),
            "∮" => String::from("contourint"),
            "sin⁻¹" => String::from("asin"),
            "cos⁻¹" => String::from("acos"),
            "tan⁻¹" => String::from("atan"),
            "cot⁻¹" => String::from("acot"),
            "cosec⁻¹" | "csc⁻¹" => String::from("acsc"),
            "sec⁻¹" => String::from("asec"),
            "sinh⁻¹" => String::from("asinh"),
            "cosh⁻¹" => String::from("acosh"),
            "tanh⁻¹" => String::from("atanh"),
            "coth⁻¹" => String::from("acoth"),
            "cosech⁻¹" | "csch⁻¹" => String::from("acsch"),
            "sech⁻¹" => String::from("asech"),
            "∛" => String::from("cbrt"),
            "°" => String::from("deg"),
            _ => value, // things like log_2 are handled in the parser
        };

        if !subscript.is_empty() {
            build(
                kind,
                &format!(
                    "{}_{}",
                    value,
                    crate::text_utils::subscript_to_normal(subscript.chars())
                ),
                (start, end),
            )
        } else {
            build(kind, &value, (start, end))
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }

    fn advance(&mut self) -> Option<char> {
        self.index += 1;
        self.chars.next()
    }
}

fn build(kind: TokenKind, value: &str, span: (usize, usize)) -> Token {
    Token {
        kind,
        value: value.to_string(),
        span,
    }
}

fn is_valid_identifier(c: Option<char>) -> bool {
    if let Some(c) = c {
        match c {
            '+' | '-' | '/' | '*' | '%' | '^' | '!' | '(' | ')' | '=' | '.' | ',' | ';' | '|'
            | '⌊' | '⌋' | '⌈' | '⌉' | '[' | ']' | '{' | '}' | 'π' | '√' | 'τ' | 'ϕ' | 'Γ' | '<'
            | '>' | '≠' | '≥' | '≤' | '×' | '÷' | '⋅' | '·' | '⟦' | '⟧' | '∧' | '∨' | '¬' | ':' | 'ᵀ'
            | '\n' => false,
            _ => !c.is_ascii_digit() || is_superscript(&c) || is_subscript(&c),
        }
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_case::test_case;
    use wasm_bindgen_test::*;
    wasm_bindgen_test::wasm_bindgen_test_configure!(run_in_browser);

    fn match_tokens(tokens: Vec<Token>, expected: Vec<TokenKind>) {
        let mut expected_iter = expected.iter();

        for token in tokens {
            assert_eq!(token.kind, *expected_iter.next().unwrap());
        }
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_token_kinds() {
        let tokens = Lexer::new("+-*/%^()|=!,").lex();
        let expected = vec![
            TokenKind::Plus,
            TokenKind::Minus,
            TokenKind::Star,
            TokenKind::Slash,
            TokenKind::Percent,
            TokenKind::Power,
            TokenKind::OpenParenthesis,
            TokenKind::ClosedParenthesis,
            TokenKind::Pipe,
            TokenKind::Equals,
            TokenKind::Exclamation,
            TokenKind::Comma,
            TokenKind::Eof,
        ];

        match_tokens(tokens, expected);
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_brackets() {
        let tokens = Lexer::new("[1 < 2]").lex();
        let expected = vec![
            TokenKind::OpenBracket,
            TokenKind::Literal,
            TokenKind::LessThan,
            TokenKind::Literal,
            TokenKind::ClosedBracket,
            TokenKind::Eof,
        ];

        match_tokens(tokens, expected);
    }

    #[test]
    #[wasm_bindgen_test]
    fn test_empty() {
        // test_case macro doesn't seem to work with spaces.
        let test_cases = vec![" ", "     ", "test ", " test     "];

        for input in test_cases {
            let tokens = Lexer::new(input).lex();

            if regex::Regex::new(r"^\s*$").unwrap().is_match(input) {
                let expected = vec![TokenKind::Eof];
                match_tokens(tokens, expected);
            } else {
                let expected = vec![TokenKind::Identifier, TokenKind::Eof];
                match_tokens(tokens, expected);
            }
        }
    }

    #[test_case("1")]
    #[test_case("24")]
    #[test_case("56.4")]
    fn test_number_literal(input: &str) {
        let tokens = Lexer::new(input).lex();
        let expected = vec![TokenKind::Literal, TokenKind::Eof];

        assert_eq!(&tokens[0].value, input);
        match_tokens(tokens, expected);
    }

    #[test_case("x")]
    #[test_case("xy")]
    fn test_identifier(input: &str) {
        let tokens = Lexer::new(input).lex();
        let expected = vec![TokenKind::Identifier, TokenKind::Eof];

        assert_eq!(&tokens[0].value, input);
        match_tokens(tokens, expected);
    }

    #[test]
    fn test_function_call() {
        let tokens = Lexer::new("f(x)").lex();
        let expected = vec![
            TokenKind::Identifier,
            TokenKind::OpenParenthesis,
            TokenKind::Identifier,
            TokenKind::ClosedParenthesis,
            TokenKind::Eof,
        ];

        match_tokens(tokens, expected);
    }
}
