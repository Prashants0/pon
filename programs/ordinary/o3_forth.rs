//! A small Forth: data stack, user words, `if else then`, `do loop`, `begin until`, variables.
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

type Cell = i64;

#[derive(Debug, Clone, PartialEq)]
enum Error {
    StackUnderflow(String),
    UnknownWord(String),
    DivisionByZero,
    Unbalanced(&'static str),
    BadDefinition,
    BadAddress(Cell),
    StepLimit,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::StackUnderflow(word) => write!(f, "stack underflow in `{word}`"),
            Error::UnknownWord(word) => write!(f, "unknown word `{word}`"),
            Error::DivisionByZero => f.write_str("division by zero"),
            Error::Unbalanced(what) => write!(f, "`{what}` without its partner"),
            Error::BadDefinition => f.write_str("bad definition"),
            Error::BadAddress(a) => write!(f, "bad address {a}"),
            Error::StepLimit => f.write_str("too many steps"),
        }
    }
}

type Builtin = fn(&mut Machine) -> Result<(), Error>;

#[derive(Clone)]
enum Op {
    Push(Cell),
    Call(Builtin, &'static str),
    Word(Rc<[Op]>),
    Print(String),
    /// Jump if the top of the stack is zero.
    BranchIfZero(usize),
    Branch(usize),
    DoSetup,
    /// Add one to the loop index, jump back if below the limit.
    Loop(usize),
    Index,
}

#[derive(Default)]
struct Machine {
    stack: Vec<Cell>,
    loops: Vec<(Cell, Cell)>,
    memory: Vec<Cell>,
    words: HashMap<String, Rc<[Op]>>,
    variables: HashMap<String, usize>,
    output: String,
    steps: usize,
}

macro_rules! binary {
    ($name:literal, |$a:ident, $b:ident| $body:expr) => {
        (
            $name,
            (|m: &mut Machine| {
                let ($a, $b) = m.pop2($name)?;
                m.stack.push($body);
                Ok(())
            }) as Builtin,
        )
    };
}

impl Machine {
    fn pop(&mut self, word: &str) -> Result<Cell, Error> {
        self.stack.pop().ok_or_else(|| Error::StackUnderflow(word.to_string()))
    }

    fn pop2(&mut self, word: &str) -> Result<(Cell, Cell), Error> {
        let b = self.pop(word)?;
        let a = self.pop(word)?;
        Ok((a, b))
    }

    fn builtins() -> Vec<(&'static str, Builtin)> {
        vec![
            binary!("+", |a, b| a.wrapping_add(b)),
            binary!("-", |a, b| a.wrapping_sub(b)),
            binary!("*", |a, b| a.wrapping_mul(b)),
            binary!("=", |a, b| -Cell::from(a == b)),
            binary!("<", |a, b| -Cell::from(a < b)),
            binary!(">", |a, b| -Cell::from(a > b)),
            binary!("max", |a, b| a.max(b)),
            binary!("min", |a, b| a.min(b)),
            binary!("and", |a, b| a & b),
            binary!("or", |a, b| a | b),
            ("/", |m| {
                let (a, b) = m.pop2("/")?;
                m.stack.push(a.checked_div_euclid(b).ok_or(Error::DivisionByZero)?);
                Ok(())
            }),
            ("mod", |m| {
                let (a, b) = m.pop2("mod")?;
                m.stack.push(a.checked_rem_euclid(b).ok_or(Error::DivisionByZero)?);
                Ok(())
            }),
            ("dup", |m| {
                let top = *m.stack.last().ok_or(Error::StackUnderflow("dup".into()))?;
                m.stack.push(top);
                Ok(())
            }),
            ("drop", |m| m.pop("drop").map(drop)),
            ("swap", |m| {
                let (a, b) = m.pop2("swap")?;
                m.stack.extend([b, a]);
                Ok(())
            }),
            ("over", |m| {
                let (a, b) = m.pop2("over")?;
                m.stack.extend([a, b, a]);
                Ok(())
            }),
            ("rot", |m| {
                let c = m.pop("rot")?;
                let (a, b) = m.pop2("rot")?;
                m.stack.extend_from_slice(&[b, c, a]);
                Ok(())
            }),
            ("negate", |m| {
                let a = m.pop("negate")?;
                m.stack.push(-a);
                Ok(())
            }),
            (".", |m| {
                let a = m.pop(".")?;
                m.output += &format!("{a} ");
                Ok(())
            }),
            ("emit", |m| {
                let a = m.pop("emit")?;
                m.output.push(u32::try_from(a).ok().and_then(char::from_u32).unwrap_or('?'));
                Ok(())
            }),
            ("cr", |m| {
                m.output.push('\n');
                Ok(())
            }),
            ("@", |m| {
                let address = m.pop("@")?;
                let value = usize::try_from(address).ok().and_then(|a| m.memory.get(a)).ok_or(Error::BadAddress(address))?;
                m.stack.push(*value);
                Ok(())
            }),
            ("!", |m| {
                let (value, address) = m.pop2("!")?;
                let slot = usize::try_from(address).ok().and_then(|a| m.memory.get_mut(a)).ok_or(Error::BadAddress(address))?;
                *slot = value;
                Ok(())
            }),
        ]
    }

    fn compile<'s>(&mut self, tokens: &mut impl Iterator<Item = &'s str>, until: &[&str]) -> Result<(Vec<Op>, Option<&'s str>), Error> {
        let builtins = Self::builtins();
        let mut ops = Vec::new();
        while let Some(token) = tokens.next() {
            let lower = token.to_ascii_lowercase();
            if until.contains(&lower.as_str()) {
                return Ok((ops, Some(token)));
            }
            match lower.as_str() {
                ":" => {
                    let name = tokens.next().ok_or(Error::BadDefinition)?.to_ascii_lowercase();
                    if name.parse::<Cell>().is_ok() {
                        return Err(Error::BadDefinition);
                    }
                    let (body, end) = self.compile(tokens, &[";"])?;
                    end.ok_or(Error::Unbalanced(":"))?;
                    self.words.insert(name, body.into());
                }
                "variable" => {
                    let name = tokens.next().ok_or(Error::BadDefinition)?.to_ascii_lowercase();
                    self.memory.push(0);
                    self.variables.insert(name, self.memory.len() - 1);
                }
                ".\"" => {
                    let mut text = Vec::new();
                    loop {
                        let word = tokens.next().ok_or(Error::Unbalanced(".\""))?;
                        if let Some(last) = word.strip_suffix('"') {
                            text.push(last);
                            break;
                        }
                        text.push(word);
                    }
                    ops.push(Op::Print(text.join(" ")));
                }
                "if" => {
                    let (then_part, end) = self.compile(tokens, &["else", "then"])?;
                    let else_part = match end.map(str::to_ascii_lowercase).as_deref() {
                        Some("else") => {
                            let (part, end) = self.compile(tokens, &["then"])?;
                            end.ok_or(Error::Unbalanced("else"))?;
                            part
                        }
                        Some(_) => vec![],
                        None => return Err(Error::Unbalanced("if")),
                    };
                    let base = ops.len();
                    let skip_else = if else_part.is_empty() { 0 } else { 1 };
                    ops.push(Op::BranchIfZero(base + 1 + then_part.len() + skip_else));
                    ops.extend(relocate(then_part, base + 1));
                    if !else_part.is_empty() {
                        let after_then = ops.len();
                        ops.push(Op::Branch(after_then + 1 + else_part.len()));
                        ops.extend(relocate(else_part, after_then + 1));
                    }
                }
                "do" => {
                    let (body, end) = self.compile(tokens, &["loop"])?;
                    end.ok_or(Error::Unbalanced("do"))?;
                    ops.push(Op::DoSetup);
                    let start = ops.len();
                    ops.extend(relocate(body, start));
                    ops.push(Op::Loop(start));
                }
                "begin" => {
                    let (body, end) = self.compile(tokens, &["until"])?;
                    end.ok_or(Error::Unbalanced("begin"))?;
                    let start = ops.len();
                    ops.extend(relocate(body, start));
                    ops.push(Op::BranchIfZero(start));
                }
                "i" => ops.push(Op::Index),
                ";" | "then" | "else" | "loop" | "until" => {
                    return Err(Error::Unbalanced(until_name(&lower)));
                }
                word => {
                    if let Some(body) = self.words.get(word) {
                        ops.push(Op::Word(Rc::clone(body)));
                    } else if let Some(&address) = self.variables.get(word) {
                        ops.push(Op::Push(address as Cell));
                    } else if let Some(&(name, f)) = builtins.iter().find(|(name, _)| *name == word) {
                        ops.push(Op::Call(f, name));
                    } else if let Ok(n) = word.parse::<Cell>() {
                        ops.push(Op::Push(n));
                    } else {
                        return Err(Error::UnknownWord(token.to_string()));
                    }
                }
            }
        }
        Ok((ops, None))
    }

    fn execute(&mut self, ops: &[Op]) -> Result<(), Error> {
        let mut pc = 0;
        while let Some(op) = ops.get(pc) {
            self.steps += 1;
            if self.steps > 200_000 {
                return Err(Error::StepLimit);
            }
            pc += 1;
            match op {
                Op::Push(n) => self.stack.push(*n),
                Op::Call(f, _) => f(self)?,
                Op::Word(body) => self.execute(body)?,
                Op::Print(text) => self.output.push_str(text),
                Op::BranchIfZero(target) => {
                    if self.pop("if")? == 0 {
                        pc = *target;
                    }
                }
                Op::Branch(target) => pc = *target,
                Op::DoSetup => {
                    let (limit, start) = self.pop2("do")?;
                    self.loops.push((start, limit));
                }
                Op::Loop(target) => {
                    let top = self.loops.last_mut().ok_or(Error::Unbalanced("loop"))?;
                    top.0 += 1;
                    if top.0 < top.1 {
                        pc = *target;
                    } else {
                        self.loops.pop();
                    }
                }
                Op::Index => self.stack.push(self.loops.last().ok_or(Error::Unbalanced("i"))?.0),
            }
        }
        Ok(())
    }

    fn eval(&mut self, line: &str) -> Result<String, Error> {
        self.steps = 0;
        let mut tokens = line.split_whitespace();
        let (ops, _) = self.compile(&mut tokens, &[])?;
        let result = self.execute(&ops);
        if result.is_err() {
            self.stack.clear();
            self.loops.clear();
        }
        result.map(|()| std::mem::take(&mut self.output))
    }
}

fn until_name(word: &str) -> &'static str {
    match word {
        ";" => ";",
        "then" => "then",
        "else" => "else",
        "loop" => "loop",
        _ => "until",
    }
}

/// Jump targets inside a compiled part are relative to its start; move them.
fn relocate(ops: Vec<Op>, base: usize) -> impl Iterator<Item = Op> {
    ops.into_iter().map(move |op| match op {
        Op::BranchIfZero(t) => Op::BranchIfZero(t + base),
        Op::Branch(t) => Op::Branch(t + base),
        Op::Loop(t) => Op::Loop(t + base),
        other => other,
    })
}

fn main() {
    let program = [
        "1 2 + 3 * .",
        ": square dup * ; 7 square .",
        ": cube dup square * ; 3 cube . -2 cube .",
        "10 3 / . 10 3 mod . -7 2 / . -7 2 mod .",
        ": sign dup 0 < if drop -1 else 0 > if 1 else 0 then then ; -5 sign . 0 sign . 9 sign .",
        ": stars 0 do 42 emit loop ; 5 stars cr 3 stars",
        "5 0 do i square . loop",
        ": fact 1 swap 1 + 1 do i * loop ; 10 fact . 20 fact .",
        "variable total 0 total ! 11 1 do i total @ + total ! loop total @ .",
        ": countdown begin dup . 1 - dup 0 = until drop ; 5 countdown",
        ": gcd begin dup 0 = if drop -1 else swap over mod 0 then until ; 48 18 gcd . 17 5 gcd .",
        ".\" hello, forth\" cr .\" two  words\"",
        "1 2 3 rot . . . 4 5 over . . .",
        ": fib dup 2 < if else dup 1 - fib swap 2 - fib + then ;",
        "1 2 swap SWAP Dup . . .",
        "3 4 max 9 min negate .",
        "1 +",
        "7 0 /",
        "1 2 frobnicate",
        ": 5 6 ;",
        "2 if 1 .",
        "then",
        "999 @",
        ": forever begin 0 until ; forever",
        "4 5 + .",
    ];
    let mut machine = Machine::default();
    for line in program {
        match machine.eval(line) {
            Ok(out) => println!("{line}\n  => {out:?} stack {:?}", machine.stack),
            Err(e) => println!("{line}\n  !! {e}"),
        }
    }
    let mut names: Vec<_> = machine.words.iter().map(|(name, body)| format!("{name}/{}", body.len())).collect();
    names.sort_unstable();
    println!("words: {}", names.join(" "));
    assert_eq!(machine.eval("drop"), Err(Error::StackUnderflow("drop".to_string())));
}
