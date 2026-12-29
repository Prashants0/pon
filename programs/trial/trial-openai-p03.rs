#[derive(Clone, Copy, Debug)]
enum Token {
    Number(i64),
    Symbol(char),
}

type Result<T> = std::result::Result<T, &'static str>;

fn tokenize(input: &str) -> Result<Vec<Token>> {
    let mut chars = input.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            let mut digits = String::from(c);
            while let Some(next) = chars.next_if(char::is_ascii_digit) {
                digits.push(next);
            }
            tokens.push(Token::Number(digits.parse().map_err(|_| "number too large")?));
        } else if "+-*/()".contains(c) {
            tokens.push(Token::Symbol(c));
        } else if !c.is_whitespace() {
            return Err("invalid character");
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
}

impl Parser {
    fn atom(&mut self) -> Result<i64> {
        match self.tokens.next() {
            Some(Token::Number(n)) => Ok(n),
            Some(Token::Symbol('-')) => self.atom()?.checked_neg().ok_or("overflow"),
            Some(Token::Symbol('(')) => {
                let value = self.expression(0)?;
                match self.tokens.next() {
                    Some(Token::Symbol(')')) => Ok(value),
                    _ => Err("missing closing parenthesis"),
                }
            }
            _ => Err("expected a number or parenthesis"),
        }
    }

    fn expression(&mut self, minimum: u8) -> Result<i64> {
        let mut left = self.atom()?;
        while let Some(&Token::Symbol(op)) = self.tokens.peek() {
            let level = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                _ => break,
            };
            if level < minimum {
                break;
            }
            self.tokens.next();
            let right = self.expression(level + 1)?;
            left = match op {
                '+' => left.checked_add(right),
                '-' => left.checked_sub(right),
                '*' => left.checked_mul(right),
                '/' if right == 0 => return Err("division by zero"),
                '/' => left.checked_div(right),
                _ => unreachable!(),
            }
            .ok_or("overflow")?;
        }
        Ok(left)
    }
}

fn evaluate(input: &str) -> Result<i64> {
    let mut parser = Parser {
        tokens: tokenize(input)?.into_iter().peekable(),
    };
    let value = parser.expression(0)?;
    if parser.tokens.next().is_some() {
        return Err("unexpected trailing token");
    }
    Ok(value)
}

fn main() {
    println!("Integer calculator");
    for input in [
        "4 + 3 * 12",
        "(4 + 3) * 12",
        "10-3-2",
        "-(9+1)/3",
        "4/(2-2)",
        "1 +",
        "(6 * 2",
        "7 3",
        "5@2",
        "9223372036854775807+1",
    ] {
        match evaluate(input) {
            Ok(value) => println!("{input} = {value}"),
            Err(error) => println!("{input}: {error}"),
        }
    }
}
