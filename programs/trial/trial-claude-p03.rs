//! A calculator: tokenizer, recursive-descent parser and evaluator.

use std::fmt;
use std::iter::Peekable;
use std::vec::IntoIter;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Number(f64),
    Op(char),
    Open,
    Close,
}

#[derive(Debug, PartialEq)]
enum CalcError {
    BadChar(char, usize),
    BadNumber(String),
    UnexpectedToken(Token),
    UnexpectedEnd,
    MissingClose,
    DivisionByZero,
}

impl fmt::Display for CalcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadChar(c, at) => write!(f, "unknown character '{c}' at position {at}"),
            Self::BadNumber(text) => write!(f, "'{text}' is not a number"),
            Self::UnexpectedToken(Token::Number(n)) => write!(f, "unexpected number {n}"),
            Self::UnexpectedToken(Token::Op(c)) => write!(f, "unexpected '{c}'"),
            Self::UnexpectedToken(Token::Open) => write!(f, "unexpected '('"),
            Self::UnexpectedToken(Token::Close) => write!(f, "unexpected ')'"),
            Self::UnexpectedEnd => write!(f, "the expression ends too early"),
            Self::MissingClose => write!(f, "missing ')'"),
            Self::DivisionByZero => write!(f, "division by zero"),
        }
    }
}

impl std::error::Error for CalcError {}

#[derive(Debug)]
enum Expr {
    Number(f64),
    Negate(Box<Expr>),
    Binary(Box<Expr>, char, Box<Expr>),
}

fn tokenize(text: &str) -> Result<Vec<Token>, CalcError> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().enumerate().peekable();
    while let Some(&(at, c)) = chars.peek() {
        if c.is_ascii_digit() || c == '.' {
            let mut number = String::new();
            while let Some((_, d)) = chars.next_if(|(_, d)| d.is_ascii_digit() || *d == '.') {
                number.push(d);
            }
            let value = number.parse().map_err(|_| CalcError::BadNumber(number))?;
            tokens.push(Token::Number(value));
            continue;
        }
        chars.next();
        match c {
            ' ' => {}
            '+' | '-' | '*' | '/' | '%' | '^' => tokens.push(Token::Op(c)),
            '(' => tokens.push(Token::Open),
            ')' => tokens.push(Token::Close),
            _ => return Err(CalcError::BadChar(c, at + 1)),
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Peekable<IntoIter<Token>>,
}

impl Parser {
    const UNARY_POWER: u8 = 3;

    fn parse(tokens: Vec<Token>) -> Result<Expr, CalcError> {
        let mut parser = Parser { tokens: tokens.into_iter().peekable() };
        let expr = parser.expression(0)?;
        match parser.tokens.next() {
            Some(extra) => Err(CalcError::UnexpectedToken(extra)),
            None => Ok(expr),
        }
    }

    /// Binding power on the left and right side of an operator.
    fn power(op: char) -> (u8, u8) {
        match op {
            '+' | '-' => (1, 2),
            '*' | '/' | '%' => (3, 4),
            _ => (6, 5), // '^' groups to the right
        }
    }

    fn expression(&mut self, min_power: u8) -> Result<Expr, CalcError> {
        let mut left = self.operand()?;
        while let Some(&Token::Op(op)) = self.tokens.peek() {
            let (left_power, right_power) = Self::power(op);
            if left_power < min_power {
                break;
            }
            self.tokens.next();
            let right = self.expression(right_power)?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn operand(&mut self) -> Result<Expr, CalcError> {
        match self.tokens.next().ok_or(CalcError::UnexpectedEnd)? {
            Token::Number(n) => Ok(Expr::Number(n)),
            Token::Op('-') => Ok(Expr::Negate(Box::new(self.expression(Self::UNARY_POWER + 1)?))),
            Token::Open => {
                let inner = self.expression(0)?;
                match self.tokens.next() {
                    Some(Token::Close) => Ok(inner),
                    Some(other) => Err(CalcError::UnexpectedToken(other)),
                    None => Err(CalcError::MissingClose),
                }
            }
            other => Err(CalcError::UnexpectedToken(other)),
        }
    }
}

fn evaluate(expr: &Expr) -> Result<f64, CalcError> {
    Ok(match expr {
        Expr::Number(n) => *n,
        Expr::Negate(inner) => -evaluate(inner)?,
        Expr::Binary(left, op, right) => {
            let (a, b) = (evaluate(left)?, evaluate(right)?);
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' | '%' if b == 0.0 => return Err(CalcError::DivisionByZero),
                '/' => a / b,
                '%' => a % b,
                '^' => a.powf(b),
                _ => unreachable!("the tokenizer only produces known operators"),
            }
        }
    })
}

fn calculate(text: &str) -> Result<f64, CalcError> {
    evaluate(&Parser::parse(tokenize(text)?)?)
}

fn main() {
    let inputs = [
        "1 + 2 * 3", "(1 + 2) * 3", "10 - 4 - 3", "2 ^ 3 ^ 2", "-2 ^ 2", "2 * -(3 + 4.5)",
        "17 % 5 + 1 / 4", "((7))", "8 / (4 - 2 * 2)", "3 + ", "(1 + 2", "4 5", "2 * ) 3",
        "1.2.3 + 1", "6 & 3", "",
    ];
    for input in inputs {
        match calculate(input) {
            Ok(value) => println!("{input:<16} = {value}"),
            Err(error) => println!("{input:<16} ! {error}"),
        }
    }
}
