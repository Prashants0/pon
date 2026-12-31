// An assembler with labels and a small stack machine that runs what it builds; both report faults with the line.
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Push(i64),
    Pop,
    Dup,
    Swap,
    Over,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Load(u8),
    Store(u8),
    Jump(usize),
    JumpIfZero(usize),
    JumpIfNeg(usize),
    Call(usize),
    Ret,
    Print,
    Halt,
}

#[derive(Debug, PartialEq)]
enum AsmError {
    UnknownOp { line: usize, op: String },
    MissingOperand { line: usize, op: &'static str },
    BadOperand { line: usize, text: String, why: String },
    UnknownLabel { line: usize, label: String },
    DuplicateLabel { line: usize, label: String, first: usize },
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AsmError::UnknownOp { line, op } => write!(f, "line {line}: unknown instruction `{op}`"),
            AsmError::MissingOperand { line, op } => write!(f, "line {line}: `{op}` needs an operand"),
            AsmError::BadOperand { line, text, why } => write!(f, "line {line}: bad operand `{text}`: {why}"),
            AsmError::UnknownLabel { line, label } => write!(f, "line {line}: no label `{label}`"),
            AsmError::DuplicateLabel { line, label, first } => write!(f, "line {line}: label `{label}` is already at line {first}"),
        }
    }
}

struct Program {
    ops: Vec<Op>,
    lines: Vec<usize>,
}

fn assemble(source: &str) -> Result<Program, AsmError> {
    // First pass: where the labels are.
    let mut labels: HashMap<&str, (usize, usize)> = HashMap::new();
    let mut code: Vec<(usize, &str)> = Vec::new();
    for (i, raw) in source.lines().enumerate() {
        let line = i + 1;
        let mut text = raw.split(';').next().unwrap_or("").trim();
        while let Some((label, rest)) = text.split_once(':') {
            let label = label.trim();
            if let Some(&(_, first)) = labels.get(label) {
                return Err(AsmError::DuplicateLabel { line, label: label.to_string(), first });
            }
            labels.insert(label, (code.len(), line));
            text = rest.trim();
        }
        if !text.is_empty() {
            code.push((line, text));
        }
    }
    let mut program = Program { ops: Vec::new(), lines: Vec::new() };
    for &(line, text) in &code {
        let mut words = text.split_whitespace();
        let name = words.next().unwrap_or_default();
        let operand = words.next();
        let need = |op: &'static str| operand.ok_or(AsmError::MissingOperand { line, op });
        let target = |op: &'static str| -> Result<usize, AsmError> {
            let label = need(op)?;
            labels.get(label).map(|&(at, _)| at).ok_or_else(|| AsmError::UnknownLabel { line, label: label.to_string() })
        };
        let slot = |op: &'static str| -> Result<u8, AsmError> {
            let text = need(op)?;
            let n: u8 = text.parse().map_err(|e: std::num::ParseIntError| AsmError::BadOperand { line, text: text.to_string(), why: e.to_string() })?;
            if n < 8 { Ok(n) } else { Err(AsmError::BadOperand { line, text: text.to_string(), why: "there are 8 slots".to_string() }) }
        };
        let op = match name.to_ascii_lowercase().as_str() {
            "push" => {
                let text = need("push")?;
                let value = match text.strip_prefix("0x") {
                    Some(hex) => i64::from_str_radix(hex, 16),
                    None => text.parse(),
                };
                Op::Push(value.map_err(|e| AsmError::BadOperand { line, text: text.to_string(), why: e.to_string() })?)
            }
            "pop" => Op::Pop,
            "dup" => Op::Dup,
            "swap" => Op::Swap,
            "over" => Op::Over,
            "add" => Op::Add,
            "sub" => Op::Sub,
            "mul" => Op::Mul,
            "div" => Op::Div,
            "rem" => Op::Rem,
            "load" => Op::Load(slot("load")?),
            "store" => Op::Store(slot("store")?),
            "jmp" => Op::Jump(target("jmp")?),
            "jz" => Op::JumpIfZero(target("jz")?),
            "jneg" => Op::JumpIfNeg(target("jneg")?),
            "call" => Op::Call(target("call")?),
            "ret" => Op::Ret,
            "print" => Op::Print,
            "halt" => Op::Halt,
            other => return Err(AsmError::UnknownOp { line, op: other.to_string() }),
        };
        program.ops.push(op);
        program.lines.push(line);
    }
    Ok(program)
}

#[derive(Debug, PartialEq)]
enum Fault {
    StackEmpty,
    DivideByZero,
    Overflow,
    NoReturn,
    TooLong,
    RanOff,
}

#[derive(Debug)]
struct Stopped {
    fault: Fault,
    line: usize,
    stack: Vec<i64>,
}

fn run(program: &Program, limit: usize) -> Result<(Vec<i64>, usize), Stopped> {
    let mut stack: Vec<i64> = Vec::new();
    let mut calls: Vec<usize> = Vec::new();
    let mut slots = [0i64; 8];
    let mut output = Vec::new();
    let (mut pc, mut steps) = (0, 0);
    loop {
        let line = program.lines.get(pc).copied().unwrap_or(0);
        let mut step = || -> Result<Option<usize>, Fault> {
            let op = *program.ops.get(pc).ok_or(Fault::RanOff)?;
            let pop = |stack: &mut Vec<i64>| stack.pop().ok_or(Fault::StackEmpty);
            let mut next = pc + 1;
            match op {
                Op::Push(v) => stack.push(v),
                Op::Pop => drop(pop(&mut stack)?),
                Op::Dup => {
                    let top = *stack.last().ok_or(Fault::StackEmpty)?;
                    stack.push(top);
                }
                Op::Swap => {
                    let (b, a) = (pop(&mut stack)?, pop(&mut stack)?);
                    stack.extend([b, a]);
                }
                Op::Over => {
                    let under = *stack.iter().rev().nth(1).ok_or(Fault::StackEmpty)?;
                    stack.push(under);
                }
                Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem => {
                    let (b, a) = (pop(&mut stack)?, pop(&mut stack)?);
                    let result = match op {
                        Op::Add => a.checked_add(b),
                        Op::Sub => a.checked_sub(b),
                        Op::Mul => a.checked_mul(b),
                        _ if b == 0 => return Err(Fault::DivideByZero),
                        Op::Div => a.checked_div(b),
                        _ => a.checked_rem(b),
                    };
                    stack.push(result.ok_or(Fault::Overflow)?);
                }
                Op::Load(s) => stack.push(slots[s as usize]),
                Op::Store(s) => slots[s as usize] = pop(&mut stack)?,
                Op::Jump(to) => next = to,
                Op::JumpIfZero(to) => {
                    if pop(&mut stack)? == 0 {
                        next = to;
                    }
                }
                Op::JumpIfNeg(to) => {
                    if pop(&mut stack)? < 0 {
                        next = to;
                    }
                }
                Op::Call(to) => {
                    calls.push(next);
                    next = to;
                }
                Op::Ret => next = calls.pop().ok_or(Fault::NoReturn)?,
                Op::Print => output.push(pop(&mut stack)?),
                Op::Halt => return Ok(None),
            }
            Ok(Some(next))
        };
        match step() {
            Ok(Some(next)) => pc = next,
            Ok(None) => return Ok((output, steps)),
            Err(fault) => return Err(Stopped { fault, line, stack }),
        }
        steps += 1;
        if steps >= limit {
            return Err(Stopped { fault: Fault::TooLong, line, stack });
        }
    }
}

const FACTORIALS: &str = "
        push 1
        store 0         ; n
loop:   load 0
        call fact
        print
        load 0
        push 1
        add
        dup
        store 0
        push 13
        sub
        jneg loop
        halt
; the factorial of the top of the stack
fact:   dup
        jz one
        dup
        push 1
        sub
        call fact
        mul
        ret
one:    pop
        push 1
        ret
";

const GCD: &str = "push 1071\npush 462\nagain: dup\njz done\nswap\nover\nrem\njmp again\ndone: pop\nprint\npush 0xff\nprint\nhalt";

fn main() {
    for (name, source, limit) in [
        ("factorials", FACTORIALS, 10_000),
        ("gcd", GCD, 1000),
        ("collatz", "push 27\nstore 0\nnext: load 0\nprint\nload 0\npush 1\nsub\njz end\nload 0\npush 2\nrem\njz even\nload 0\npush 3\nmul\npush 1\nadd\nstore 0\njmp next\neven: load 0\npush 2\ndiv\nstore 0\njmp next\nend: halt", 5000),
        ("overflow", "push 2\ngrow: dup\nmul\ndup\nprint\njmp grow", 1000),
        ("by zero", "push 5\npush 0\n\n  div ; here\nhalt", 10),
        ("empty stack", "push 1\nadd\nhalt", 10),
        ("stray ret", "a: b: push 1\nret", 10),
        ("endless", "spin: jmp spin", 500),
        ("ran off", "push 1\nprint", 10),
        ("unknown op", "push 1\nfrobnicate 3", 10),
        ("no operand", "\n\npush", 10),
        ("bad number", "push 12x", 10),
        ("too large", "push 99999999999999999999", 10),
        ("bad slot", "store 8", 10),
        ("no label", "jmp nowhere", 10),
        ("twice", "x: push 1\nhalt\nx: pop", 10),
        ("nothing", "; only a note", 10),
    ] {
        match assemble(source) {
            Err(e) => println!("{name}: cannot assemble: {e} / {e:?}"),
            Ok(program) => match run(&program, limit) {
                Ok((output, steps)) if output.len() > 14 => println!("{name}: {} values in {steps} steps, highest {:?}, last {:?}", output.len(), output.iter().max(), &output[output.len() - 4..]),
                Ok((output, steps)) => println!("{name}: {output:?} in {steps} steps"),
                Err(Stopped { fault, line, stack }) => println!("{name}: stopped at line {line} with {fault:?}, stack {:?}", &stack[stack.len().saturating_sub(3)..]),
            },
        }
    }
    let program = assemble(FACTORIALS).unwrap();
    println!("{} instructions; {:?} at line {}; {:?}", program.ops.len(), program.ops[3], program.lines[3], &program.ops[14..17]);
}
