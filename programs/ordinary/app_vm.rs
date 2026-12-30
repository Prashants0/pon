//! A stack machine: assembler with labels, interpreter with a call stack, and traps.
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op { Push(i64), Load(u8), Store(u8), Add, Sub, Mul, Div, Less, Jump(usize), JumpZero(usize), Call(usize), Return, Print, Dup, Swap, Halt }

#[derive(Debug, PartialEq)]
enum AsmError<'a> { UnknownOp(&'a str), UnknownLabel(&'a str), BadOperand { op: &'a str, operand: Option<&'a str> } }

#[derive(Debug, Clone, PartialEq, Eq)]
enum Trap { StackUnderflow, DivideByZero, Overflow, PcOutOfRange(usize), StepLimit, CallDepth }
impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self { Trap::PcOutOfRange(pc) => write!(f, "jump to {pc}"), other => { let name = format!("{other:?}"); for (i, c) in name.char_indices() { if c.is_uppercase() && i > 0 { write!(f, " ")?; } write!(f, "{}", c.to_lowercase())?; } Ok(()) } }
    }
}

fn assemble(src: &str) -> Result<Vec<Op>, (usize, AsmError<'_>)> {
    let lines = || src.lines().enumerate().map(|(i, l)| (i + 1, l.split('#').next().unwrap_or("").trim())).filter(|(_, l)| !l.is_empty());
    let mut labels = HashMap::new();
    let mut at = 0;
    for (_, l) in lines() { if let Some(name) = l.strip_suffix(':') { labels.insert(name, at); } else { at += 1; } }
    lines()
        .filter(|(_, l)| !l.ends_with(':'))
        .map(|(n, l)| {
            let (op, arg) = match l.split_once(char::is_whitespace) { Some((o, a)) => (o, Some(a.trim())), None => (l, None) };
            let number = || arg.and_then(|a| a.parse::<i64>().ok()).ok_or(AsmError::BadOperand { op, operand: arg });
            let label = || { let a = arg.ok_or(AsmError::BadOperand { op, operand: None })?; labels.get(a).copied().ok_or(AsmError::UnknownLabel(a)) };
            let slot = || number().and_then(|n| u8::try_from(n).map_err(|_| AsmError::BadOperand { op, operand: arg }));
            Ok(match op {
                "push" => Op::Push(number().map_err(|e| (n, e))?),
                "load" => Op::Load(slot().map_err(|e| (n, e))?),
                "store" => Op::Store(slot().map_err(|e| (n, e))?),
                "jump" => Op::Jump(label().map_err(|e| (n, e))?),
                "jz" => Op::JumpZero(label().map_err(|e| (n, e))?),
                "call" => Op::Call(label().map_err(|e| (n, e))?),
                "add" => Op::Add, "sub" => Op::Sub, "mul" => Op::Mul, "div" => Op::Div, "less" => Op::Less,
                "ret" => Op::Return, "print" => Op::Print, "dup" => Op::Dup, "swap" => Op::Swap, "halt" => Op::Halt,
                other => return Err((n, AsmError::UnknownOp(other))),
            })
        })
        .collect()
}

struct Vm<'c, W: FnMut(i64)> { code: &'c [Op], stack: Vec<i64>, frames: Vec<(usize, [i64; 8])>, pc: usize, steps: usize, out: W }
impl<'c, W: FnMut(i64)> Vm<'c, W> {
    const LIMIT: usize = 100_000;
    fn new(code: &'c [Op], out: W) -> Self { Vm { code, stack: Vec::new(), frames: vec![(0, [0; 8])], pc: 0, steps: 0, out } }
    fn pop(&mut self) -> Result<i64, Trap> { self.stack.pop().ok_or(Trap::StackUnderflow) }
    fn binary(&mut self, f: fn(i64, i64) -> Option<i64>) -> Result<(), Trap> {
        let (b, a) = (self.pop()?, self.pop()?);
        self.stack.push(f(a, b).ok_or(Trap::Overflow)?);
        Ok(())
    }
    fn locals(&mut self) -> &mut [i64; 8] { &mut self.frames.last_mut().unwrap().1 }
    fn run(&mut self) -> Result<Option<i64>, Trap> {
        loop {
            self.steps += 1;
            if self.steps > Self::LIMIT { return Err(Trap::StepLimit) }
            let op = *self.code.get(self.pc).ok_or(Trap::PcOutOfRange(self.pc))?;
            self.pc += 1;
            match op {
                Op::Push(n) => self.stack.push(n),
                Op::Load(i) => { let v = self.locals()[i as usize % 8]; self.stack.push(v) }
                Op::Store(i) => { let v = self.pop()?; self.locals()[i as usize % 8] = v }
                Op::Add => self.binary(i64::checked_add)?,
                Op::Sub => self.binary(i64::checked_sub)?,
                Op::Mul => self.binary(i64::checked_mul)?,
                Op::Div => { if self.stack.last() == Some(&0) { return Err(Trap::DivideByZero) } self.binary(i64::checked_div)? }
                Op::Less => self.binary(|a, b| Some((a < b) as i64))?,
                Op::Jump(to) => self.pc = to,
                Op::JumpZero(to) => if self.pop()? == 0 { self.pc = to },
                Op::Call(to) => { if self.frames.len() >= 200 { return Err(Trap::CallDepth) } self.frames.push((std::mem::replace(&mut self.pc, to), [0; 8])) }
                Op::Return => match self.frames.pop() { Some((back, _)) if !self.frames.is_empty() => self.pc = back, _ => return Ok(self.stack.pop()) },
                Op::Print => { let v = self.pop()?; (self.out)(v) }
                Op::Dup => { let v = *self.stack.last().ok_or(Trap::StackUnderflow)?; self.stack.push(v) }
                Op::Swap => { let n = self.stack.len(); if n < 2 { return Err(Trap::StackUnderflow) } self.stack.swap(n - 1, n - 2) }
                Op::Halt => return Ok(self.stack.last().copied()),
            }
        }
    }
}

const FACTORIAL: &str = "push 1\nstore 0\nloop:\nload 0\npush 7\nless\njz end\nload 0\ncall fact   # n -> n!\nprint\nload 0\npush 1\nadd\nstore 0\njump loop\nend:\npush 42\nhalt\nfact:\nstore 1\nload 1\npush 2\nless\njz more\npush 1\nret\nmore:\nload 1\npush 1\nsub\ncall fact\nload 1\nmul\nret\n";

fn main() {
    let code = assemble(FACTORIAL).expect("assembles");
    let mut seen = Vec::new();
    let mut vm = Vm::new(&code, |v| seen.push(v));
    let result = vm.run();
    let steps = vm.steps;
    println!("{result:?} after {steps} steps of {} ops: {seen:?}", code.len());
    for src in ["add", "push 1\npush 0\ndiv", "x:\njump x", "x:\ncall x", "push 9223372036854775807\npush 1\nadd", "push 3\njz 0x", "push 5\nret", "push 1", "bogus 1", "push", "load 300", "push 1\npush 2\nswap\nprint\nprint\nret"] {
        print!("{:<34}", format!("{src:?}"));
        match assemble(src) {
            Err((line, e)) => println!("line {line}: {e:?}"),
            Ok(code) => { let mut out = String::new(); let r = Vm::new(&code, |v| out += &format!("{v};")).run(); match r { Ok(v) => println!("{v:?} {out}"), Err(t) => println!("trap: {t}") } }
        }
    }
    println!("{}", std::mem::size_of::<Op>());
}
