//! Tables of tests, as people write them.
#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Number(f64),
    Op(char),
    Open,
    Close,
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    BadChar { at: usize, c: char },
    Unexpected(Token),
    End,
    DivisionByZero,
}

pub fn tokens(s: &str) -> Result<Vec<Token>, ParseError> {
    let mut out = Vec::new();
    let mut chars = s.char_indices().peekable();
    while let Some(&(at, c)) = chars.peek() {
        match c {
            ' ' | '\t' => {
                chars.next();
            }
            '0'..='9' | '.' => {
                let mut end = at;
                while let Some(&(i, d)) = chars.peek() {
                    if !d.is_ascii_digit() && d != '.' {
                        break;
                    }
                    end = i + d.len_utf8();
                    chars.next();
                }
                let n = s[at..end].parse().map_err(|_| ParseError::BadChar { at, c })?;
                out.push(Token::Number(n));
            }
            '+' | '-' | '*' | '/' | '^' => {
                out.push(Token::Op(c));
                chars.next();
            }
            '(' => {
                out.push(Token::Open);
                chars.next();
            }
            ')' => {
                out.push(Token::Close);
                chars.next();
            }
            _ => return Err(ParseError::BadChar { at, c }),
        }
    }
    Ok(out)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

macro_rules! expect {
    ($self:ident, $pattern:pat => $result:expr) => {
        match $self.next() {
            Some($pattern) => $result,
            Some(other) => return Err(ParseError::Unexpected(other)),
            None => return Err(ParseError::End),
        }
    };
}

impl Parser {
    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.at).cloned();
        self.at += 1;
        t
    }
    fn level(op: char) -> (u8, u8) {
        match op {
            '+' | '-' => (1, 2),
            '*' | '/' => (3, 4),
            '^' => (6, 5),
            _ => unreachable!("{op} is no operator"),
        }
    }
    fn expr(&mut self, least: u8) -> Result<f64, ParseError> {
        let mut left = match self.next() {
            Some(Token::Number(n)) => n,
            Some(Token::Op('-')) => -self.expr(5)?,
            Some(Token::Open) => {
                let v = self.expr(0)?;
                expect!(self, Token::Close => v)
            }
            Some(t) => return Err(ParseError::Unexpected(t)),
            None => return Err(ParseError::End),
        };
        while let Some(&Token::Op(op)) = self.tokens.get(self.at) {
            let (l, r) = Self::level(op);
            if l < least {
                break;
            }
            self.at += 1;
            let right = self.expr(r)?;
            left = match op {
                '+' => left + right,
                '-' => left - right,
                '*' => left * right,
                '/' if right == 0.0 => return Err(ParseError::DivisionByZero),
                '/' => left / right,
                _ => left.powf(right),
            };
        }
        Ok(left)
    }
}

pub fn eval(s: &str) -> Result<f64, ParseError> {
    let mut p = Parser { tokens: tokens(s)?, at: 0 };
    let v = p.expr(0)?;
    match p.next() {
        None => Ok(v),
        Some(t) => Err(ParseError::Unexpected(t)),
    }
}

fn main() {
    for s in ["1 + 2 * 3", "(1 + 2) * 3", "2 ^ 3 ^ 2", "-2 ^ 2", "1 / 0", "1 +", "2 $ 3", "1 2", "(1", "1.5.2"] {
        match eval(s) {
            Ok(v) => println!("{s} = {v}"),
            Err(e) => println!("{s}: {e:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! eval_tests {
        ($($name:ident: $input:expr => $expected:expr;)*) => {
            $(
                #[test]
                fn $name() {
                    assert_eq!(eval($input), $expected, "input was {:?}", $input);
                }
            )*
        };
    }

    eval_tests! {
        one: "1" => Ok(1.0);
        sum: "1+2" => Ok(3.0);
        product_first: "1+2*3" => Ok(7.0);
        brackets: "(1+2)*3" => Ok(9.0);
        power_from_the_right: "2^3^2" => Ok(512.0);
        zero: "1/(2-2)" => Err(ParseError::DivisionByZero);
        empty: "" => Err(ParseError::End);
        bad: "1?" => Err(ParseError::BadChar { at: 1, c: '?' });
    }

    mod errors {
        use super::super::*;
        macro_rules! fails {
            ($($name:ident($s:literal, $p:pat)),+ $(,)?) => {
                $(#[test] fn $name() { assert!(matches!(eval($s), Err($p)), "{:?}", eval($s)); })+
            };
        }
        fails! {
            two(  "1 2", ParseError::Unexpected(Token::Number(_)) ),
            open( "(1", ParseError::End),
            letter("a", ParseError::BadChar { c: 'a'..='z', .. }),
        }
    }
}
