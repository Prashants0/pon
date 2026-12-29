//! Compiles a mini language with variables, `while` and `print` for a small stack machine.

const SYMBOLS: [&str; 15] = ["<=", "==", "!=", "<", "=", "+", "-", "*", "/", "%", "(", ")", "{", "}", ";"];

/// Binary operators from the loosest to the tightest level.
const LEVELS: [&[&str]; 3] = [&["<", "<=", "==", "!="], &["+", "-"], &["*", "/", "%"]];

/// Splits the source into words, numbers and symbols.
fn tokenize(source: &str) -> Result<Vec<&str>, String> {
    let mut tokens = Vec::new();
    let mut rest = source.trim_start();
    while let Some(first) = rest.chars().next() {
        let length = if first.is_ascii_alphanumeric() {
            rest.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(rest.len())
        } else {
            let symbol = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol));
            symbol.ok_or_else(|| format!("unknown character '{first}'"))?.len()
        };
        let (token, tail) = rest.split_at(length);
        tokens.push(token);
        rest = tail.trim_start();
    }
    Ok(tokens)
}

#[derive(Debug, Clone, Copy)]
enum Op<'a> {
    Push(i64),
    Load(usize),
    Store(usize),
    Binary(&'a str),
    JumpIfZero(usize),
    Jump(usize),
    Print,
}

struct Compiler<'a> {
    tokens: std::iter::Peekable<std::vec::IntoIter<&'a str>>,
    variables: Vec<&'a str>,
    code: Vec<Op<'a>>,
}

impl<'a> Compiler<'a> {
    fn compile(source: &'a str) -> Result<Vec<Op<'a>>, String> {
        let tokens = tokenize(source)?.into_iter().peekable();
        let mut compiler = Compiler { tokens, variables: Vec::new(), code: Vec::new() };
        while compiler.tokens.peek().is_some() {
            compiler.statement()?;
        }
        Ok(compiler.code)
    }

    fn next(&mut self) -> Result<&'a str, String> {
        self.tokens.next().ok_or_else(|| "unexpected end of program".to_string())
    }

    fn expect(&mut self, wanted: &str) -> Result<(), String> {
        let found = self.next()?;
        if found == wanted { Ok(()) } else { Err(format!("expected '{wanted}', found '{found}'")) }
    }

    fn statement(&mut self) -> Result<(), String> {
        match self.next()? {
            "print" => {
                self.expression(0)?;
                self.code.push(Op::Print);
                self.expect(";")
            }
            "while" => {
                let start = self.code.len();
                self.expression(0)?;
                let exit = self.code.len();
                self.code.push(Op::JumpIfZero(usize::MAX)); // the target is filled in below
                self.expect("{")?;
                while self.tokens.next_if_eq(&"}").is_none() {
                    self.statement()?;
                }
                self.code.push(Op::Jump(start));
                self.code[exit] = Op::JumpIfZero(self.code.len());
                Ok(())
            }
            name if name.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                self.expect("=")?;
                self.expression(0)?;
                let slot = self.variables.iter().position(|known| *known == name).unwrap_or_else(|| {
                    self.variables.push(name);
                    self.variables.len() - 1
                });
                self.code.push(Op::Store(slot));
                self.expect(";")
            }
            other => Err(format!("a statement cannot start with '{other}'")),
        }
    }

    fn expression(&mut self, level: usize) -> Result<(), String> {
        let Some(operators) = LEVELS.get(level) else { return self.value() };
        self.expression(level + 1)?;
        while let Some(operator) = self.tokens.next_if(|token| operators.contains(token)) {
            self.expression(level + 1)?;
            self.code.push(Op::Binary(operator));
        }
        Ok(())
    }

    fn value(&mut self) -> Result<(), String> {
        let token = self.next()?;
        if token == "(" {
            self.expression(0)?;
            return self.expect(")");
        }
        let op = if let Ok(number) = token.parse() {
            Op::Push(number)
        } else {
            let slot = self.variables.iter().position(|known| *known == token);
            Op::Load(slot.ok_or_else(|| format!("'{token}' is neither a number nor a known variable"))?)
        };
        self.code.push(op);
        Ok(())
    }
}

fn calculate(left: i64, operator: &str, right: i64) -> Option<i64> {
    match operator {
        "+" => left.checked_add(right),
        "-" => left.checked_sub(right),
        "*" => left.checked_mul(right),
        "/" => left.checked_div(right),
        "%" => left.checked_rem(right),
        "<" => Some((left < right).into()),
        "<=" => Some((left <= right).into()),
        "==" => Some((left == right).into()),
        "!=" => Some((left != right).into()),
        _ => None,
    }
}

/// Runs the code and returns the printed numbers with the count of executed steps.
fn run(code: &[Op]) -> Result<(Vec<i64>, usize), String> {
    let mut stack: Vec<i64> = Vec::new();
    // No more variables than operations can exist; one that was never stored reads as zero.
    let mut slots = vec![0; code.len()];
    let mut printed = Vec::new();
    let (mut pc, mut steps) = (0, 0);
    while let Some(&op) = code.get(pc) {
        pc += 1;
        steps += 1;
        let mut pop = || stack.pop().expect("the compiler balances the stack");
        match op {
            Op::Push(number) => stack.push(number),
            Op::Load(slot) => stack.push(slots[slot]),
            Op::Store(slot) => slots[slot] = pop(),
            Op::Binary(operator) => {
                let (right, left) = (pop(), pop());
                let result = calculate(left, operator, right);
                stack.push(result.ok_or_else(|| format!("cannot compute {left} {operator} {right}"))?);
            }
            Op::JumpIfZero(target) => pc = if pop() == 0 { target } else { pc },
            Op::Jump(target) => pc = target,
            Op::Print => printed.push(pop()),
        }
    }
    Ok((printed, steps))
}

fn main() {
    let programs = [
        ("sum", "i = 1; s = 0; while i <= 100 { s = s + i * i; i = i + 1; } print s;"),
        ("gcd", "a = 1071; b = 462; while b != 0 { t = a % b; a = b; b = t; } print a;"),
        ("collatz", "n = 27; c = 0; while n != 1 { n = (n % 2 == 0) * (n / 2) + (n % 2) * (3 * n + 1); c = c + 1; } print c;"),
        ("primes", "n = 2; while n < 40 { d = 2; p = 1; while d * d <= n { p = p * (n % d != 0); d = d + 1; }
                    while p { print n; p = 0; } n = n + 1; }"),
        ("overflow", "x = 3; while 1 { x = x * x; }"),
        ("division", "print 7 / (3 - 3);"),
        ("unknown", "print y + 1;"),
        ("syntax", "x = (1 + 2; print x;"),
        ("character", "x = 1 & 2;"),
    ];
    for (name, source) in programs {
        match Compiler::compile(source).map(|code| (code.len(), run(&code))) {
            Ok((ops, Ok((printed, steps)))) => println!("{name:<10} {ops} ops, {steps} steps: {printed:?}"),
            Ok((_, Err(error))) => println!("{name:<10} stopped: {error}"),
            Err(error) => println!("{name:<10} does not compile: {error}"),
        }
    }
}
