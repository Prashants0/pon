use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Token { Num(f64), Plus, Minus, Star, Slash, LParen, RParen }

enum CalcError {
    BadChar(char, usize),
    BadNumber(String, usize),
    Unexpected(String),
    UnexpectedEnd,
    UnclosedParen,
    DivByZero,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadChar(ch, pos) => write!(f, "unexpected '{ch}' at column {}", pos + 1),
            Self::BadNumber(raw, pos) => write!(f, "invalid number '{raw}' at column {}", pos + 1),
            Self::Unexpected(tok) => write!(f, "unexpected token {tok}"),
            Self::UnexpectedEnd => write!(f, "unexpected end of expression"),
            Self::UnclosedParen => write!(f, "missing closing ')'"),
            Self::DivByZero => write!(f, "division by zero"),
        }
    }
}

fn tokenize(input: &str) -> Result<Vec<Token>, CalcError> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\n' => i += 1,
            b'+' => { tokens.push(Token::Plus); i += 1; }
            b'-' => { tokens.push(Token::Minus); i += 1; }
            b'*' => { tokens.push(Token::Star); i += 1; }
            b'/' => { tokens.push(Token::Slash); i += 1; }
            b'(' => { tokens.push(Token::LParen); i += 1; }
            b')' => { tokens.push(Token::RParen); i += 1; }
            b'0'..=b'9' | b'.' => {
                let start = i;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                let raw = &input[start..i];
                let num = raw.parse().map_err(|_| CalcError::BadNumber(raw.into(), start))?;
                tokens.push(Token::Num(num));
            }
            _ => {
                let ch = input[i..].chars().next().unwrap_or('?');
                return Err(CalcError::BadChar(ch, i));
            }
        }
    }
    Ok(tokens)
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> { self.tokens.get(self.pos) }

    fn next(&mut self) -> Option<&Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn expr(&mut self) -> Result<f64, CalcError> {
        let mut lhs = self.term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => { self.next(); lhs += self.term()?; }
                Token::Minus => { self.next(); lhs -= self.term()?; }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn term(&mut self) -> Result<f64, CalcError> {
        let mut lhs = self.unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => { self.next(); lhs *= self.unary()?; }
                Token::Slash => {
                    self.next();
                    let rhs = self.unary()?;
                    if rhs == 0.0 { return Err(CalcError::DivByZero); }
                    lhs /= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<f64, CalcError> {
        match self.peek() {
            Some(Token::Minus) => { self.next(); Ok(-self.unary()?) }
            Some(Token::Plus) => { self.next(); self.unary() }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<f64, CalcError> {
        match self.next() {
            Some(Token::Num(n)) => Ok(*n),
            Some(Token::LParen) => {
                let val = self.expr()?;
                match self.next() {
                    Some(Token::RParen) => Ok(val),
                    _ => Err(CalcError::UnclosedParen),
                }
            }
            Some(other) => Err(CalcError::Unexpected(format!("{other:?}"))),
            None => Err(CalcError::UnexpectedEnd),
        }
    }
}

fn eval(input: &str) -> Result<f64, CalcError> {
    let tokens = tokenize(input)?;
    let mut parser = Parser { tokens: &tokens, pos: 0 };
    let val = parser.expr()?;
    if let Some(extra) = parser.peek() {
        return Err(CalcError::Unexpected(format!("{extra:?}")));
    }
    Ok(val)
}

fn main() {
    let cases = [
        "2 + 3 * 4", "(2 + 3) * 4", "100 / (5 * 2) - 3.5", "-4 * (3 - 8) + 1.25",
        "((12 + 6) / 3) * (2 + 5)", "10 / (4 - 4)", "(7 + 2 * 3", "8 + * 5", "3.1.4 + 1", "42 $ 7",
    ];
    println!("Expression Evaluator\n{}", "-".repeat(52));
    for expr in cases {
        match eval(expr) {
            Ok(val) => println!("  {expr:<26} = {val:.4}"),
            Err(err) => println!("  {expr:<26} => ERROR: {err}"),
        }
    }
}
