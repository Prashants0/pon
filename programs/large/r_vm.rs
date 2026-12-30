//! A register machine with a two-pass assembler, a disassembler, a tracer and a peephole optimizer.

use std::collections::{BTreeMap, HashMap};
use std::convert::TryFrom;
use std::fmt;
use std::io;

pub const MEMORY: usize = 64 * 1024;
const STACK_TOP: u32 = MEMORY as u32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    None,
    Reg,
    RegReg,
    RegRegReg,
    RegImm,
    RegRegImm,
    Target,
    RegRegTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Opcode {
    Halt = 0x00,
    Nop = 0x01,
    Load = 0x02,
    Move = 0x03,
    Add = 0x10,
    Sub = 0x11,
    Mul = 0x12,
    Div = 0x13,
    Rem = 0x14,
    And = 0x15,
    Or = 0x16,
    Xor = 0x17,
    Shl = 0x18,
    Shr = 0x19,
    AddI = 0x20,
    LoadW = 0x30,
    StoreW = 0x31,
    LoadB = 0x32,
    StoreB = 0x33,
    Jump = 0x40,
    Beq = 0x41,
    Bne = 0x42,
    Blt = 0x43,
    Bge = 0x44,
    Call = 0x50,
    Ret = 0x51,
    Push = 0x52,
    Pop = 0x53,
    Sys = 0x60,
}

impl Opcode {
    const ALL: &'static [Opcode] = &[
        Opcode::Halt,
        Opcode::Nop,
        Opcode::Load,
        Opcode::Move,
        Opcode::Add,
        Opcode::Sub,
        Opcode::Mul,
        Opcode::Div,
        Opcode::Rem,
        Opcode::And,
        Opcode::Or,
        Opcode::Xor,
        Opcode::Shl,
        Opcode::Shr,
        Opcode::AddI,
        Opcode::LoadW,
        Opcode::StoreW,
        Opcode::LoadB,
        Opcode::StoreB,
        Opcode::Jump,
        Opcode::Beq,
        Opcode::Bne,
        Opcode::Blt,
        Opcode::Bge,
        Opcode::Call,
        Opcode::Ret,
        Opcode::Push,
        Opcode::Pop,
        Opcode::Sys,
    ];

    fn mnemonic(self) -> &'static str {
        match self {
            Opcode::Halt => "halt",
            Opcode::Nop => "nop",
            Opcode::Load => "li",
            Opcode::Move => "mv",
            Opcode::Add => "add",
            Opcode::Sub => "sub",
            Opcode::Mul => "mul",
            Opcode::Div => "div",
            Opcode::Rem => "rem",
            Opcode::And => "and",
            Opcode::Or => "or",
            Opcode::Xor => "xor",
            Opcode::Shl => "shl",
            Opcode::Shr => "shr",
            Opcode::AddI => "addi",
            Opcode::LoadW => "lw",
            Opcode::StoreW => "sw",
            Opcode::LoadB => "lb",
            Opcode::StoreB => "sb",
            Opcode::Jump => "j",
            Opcode::Beq => "beq",
            Opcode::Bne => "bne",
            Opcode::Blt => "blt",
            Opcode::Bge => "bge",
            Opcode::Call => "call",
            Opcode::Ret => "ret",
            Opcode::Push => "push",
            Opcode::Pop => "pop",
            Opcode::Sys => "sys",
        }
    }

    fn shape(self) -> Shape {
        match self {
            Opcode::Halt => Shape::None,
            Opcode::Nop => Shape::None,
            Opcode::Load => Shape::RegImm,
            Opcode::Move => Shape::RegReg,
            Opcode::Add => Shape::RegRegReg,
            Opcode::Sub => Shape::RegRegReg,
            Opcode::Mul => Shape::RegRegReg,
            Opcode::Div => Shape::RegRegReg,
            Opcode::Rem => Shape::RegRegReg,
            Opcode::And => Shape::RegRegReg,
            Opcode::Or => Shape::RegRegReg,
            Opcode::Xor => Shape::RegRegReg,
            Opcode::Shl => Shape::RegRegReg,
            Opcode::Shr => Shape::RegRegReg,
            Opcode::AddI => Shape::RegRegImm,
            Opcode::LoadW => Shape::RegRegImm,
            Opcode::StoreW => Shape::RegRegImm,
            Opcode::LoadB => Shape::RegRegImm,
            Opcode::StoreB => Shape::RegRegImm,
            Opcode::Jump => Shape::Target,
            Opcode::Beq => Shape::RegRegTarget,
            Opcode::Bne => Shape::RegRegTarget,
            Opcode::Blt => Shape::RegRegTarget,
            Opcode::Bge => Shape::RegRegTarget,
            Opcode::Call => Shape::Target,
            Opcode::Ret => Shape::None,
            Opcode::Push => Shape::Reg,
            Opcode::Pop => Shape::Reg,
            Opcode::Sys => Shape::RegImm,
        }
    }
}

impl TryFrom<u8> for Opcode {
    type Error = Fault;

    fn try_from(byte: u8) -> Result<Self, Fault> {
        match byte {
            0x00 => Ok(Opcode::Halt),
            0x01 => Ok(Opcode::Nop),
            0x02 => Ok(Opcode::Load),
            0x03 => Ok(Opcode::Move),
            0x10 => Ok(Opcode::Add),
            0x11 => Ok(Opcode::Sub),
            0x12 => Ok(Opcode::Mul),
            0x13 => Ok(Opcode::Div),
            0x14 => Ok(Opcode::Rem),
            0x15 => Ok(Opcode::And),
            0x16 => Ok(Opcode::Or),
            0x17 => Ok(Opcode::Xor),
            0x18 => Ok(Opcode::Shl),
            0x19 => Ok(Opcode::Shr),
            0x20 => Ok(Opcode::AddI),
            0x30 => Ok(Opcode::LoadW),
            0x31 => Ok(Opcode::StoreW),
            0x32 => Ok(Opcode::LoadB),
            0x33 => Ok(Opcode::StoreB),
            0x40 => Ok(Opcode::Jump),
            0x41 => Ok(Opcode::Beq),
            0x42 => Ok(Opcode::Bne),
            0x43 => Ok(Opcode::Blt),
            0x44 => Ok(Opcode::Bge),
            0x50 => Ok(Opcode::Call),
            0x51 => Ok(Opcode::Ret),
            0x52 => Ok(Opcode::Push),
            0x53 => Ok(Opcode::Pop),
            0x60 => Ok(Opcode::Sys),
            other => Err(Fault::BadOpcode(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Reg(u8);

impl Reg {
    const COUNT: usize = 16;
    const ZERO: Reg = Reg(0);
    const SP: Reg = Reg(15);

    fn parse(s: &str) -> Option<Reg> {
        match s {
            "zero" => return Some(Reg::ZERO),
            "sp" => return Some(Reg::SP),
            _ => {}
        }
        let n: u8 = s.strip_prefix('r')?.parse().ok()?;
        ((n as usize) < Reg::COUNT).then_some(Reg(n))
    }
}

impl fmt::Display for Reg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Reg(0) => f.write_str("zero"),
            Reg(15) => f.write_str("sp"),
            Reg(n) => write!(f, "r{n}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inst {
    op: Opcode,
    a: Reg,
    b: Reg,
    c: Reg,
    imm: i32,
}

impl Inst {
    const SIZE: usize = 8;
    const NOP: Inst = Inst { op: Opcode::Nop, a: Reg::ZERO, b: Reg::ZERO, c: Reg::ZERO, imm: 0 };

    fn encode(self) -> [u8; Inst::SIZE] {
        let [w, x, y, z] = self.imm.to_le_bytes();
        [self.op as u8, self.a.0, self.b.0, self.c.0, w, x, y, z]
    }

    fn decode(bytes: &[u8]) -> Result<Inst, Fault> {
        let &[op, a, b, c, ref imm @ ..] = bytes else { return Err(Fault::Truncated) };
        let imm = <[u8; 4]>::try_from(imm).map_err(|_| Fault::Truncated)?;
        if [a, b, c].iter().any(|r| *r as usize >= Reg::COUNT) {
            return Err(Fault::BadRegister(a.max(b).max(c)));
        }
        Ok(Inst { op: Opcode::try_from(op)?, a: Reg(a), b: Reg(b), c: Reg(c), imm: i32::from_le_bytes(imm) })
    }

    fn target(&self) -> Option<u32> {
        matches!(self.op.shape(), Shape::Target | Shape::RegRegTarget).then_some(self.imm as u32)
    }
}

impl fmt::Display for Inst {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Inst { op, a, b, c, imm } = self;
        let name = op.mnemonic();
        match op.shape() {
            Shape::None => write!(f, "{name}"),
            Shape::Reg => write!(f, "{name:<5} {a}"),
            Shape::RegReg => write!(f, "{name:<5} {a}, {b}"),
            Shape::RegRegReg => write!(f, "{name:<5} {a}, {b}, {c}"),
            Shape::RegImm => write!(f, "{name:<5} {a}, {imm}"),
            Shape::RegRegImm => write!(f, "{name:<5} {a}, {b}, {imm}"),
            Shape::Target => write!(f, "{name:<5} {imm:#06x}"),
            Shape::RegRegTarget => write!(f, "{name:<5} {a}, {b}, {imm:#06x}"),
        }
    }
}

// ================================================================ assembler

#[derive(Debug, PartialEq)]
pub enum AsmError {
    UnknownInstruction(String),
    Operands { mnemonic: &'static str, expected: usize, found: usize },
    BadRegister(String),
    BadNumber(String),
    UndefinedLabel(String),
    DuplicateLabel(String),
    TooLarge(usize),
}

impl fmt::Display for AsmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AsmError::UnknownInstruction(s) => write!(f, "unknown instruction '{s}'"),
            AsmError::Operands { mnemonic, expected, found } => {
                write!(f, "{mnemonic} needs {expected} operand{}, found {found}", if *expected == 1 { "" } else { "s" })
            }
            AsmError::BadRegister(s) => write!(f, "'{s}' is not a register"),
            AsmError::BadNumber(s) => write!(f, "'{s}' is not a number"),
            AsmError::UndefinedLabel(s) => write!(f, "label '{s}' is not defined"),
            AsmError::DuplicateLabel(s) => write!(f, "label '{s}' is defined twice"),
            AsmError::TooLarge(n) => write!(f, "program needs {n} bytes"),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Located<E> {
    line: usize,
    error: E,
}

impl<E: fmt::Display> fmt::Display for Located<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.error)
    }
}

trait At<T, E> {
    fn at(self, line: usize) -> Result<T, Located<E>>;
}

impl<T, E> At<T, E> for Result<T, E> {
    fn at(self, line: usize) -> Result<T, Located<E>> {
        self.map_err(|error| Located { line, error })
    }
}

#[derive(Debug, Default, Clone)]
pub struct Image {
    code: Vec<Inst>,
    data: Vec<u8>,
    symbols: BTreeMap<u32, String>,
    lines: Vec<usize>,
}

enum Item<'a> {
    Code { op: Opcode, operands: Vec<&'a str> },
    Bytes(Vec<u8>),
}

struct Assembler<'a> {
    labels: HashMap<&'a str, u32>,
    items: Vec<(usize, Item<'a>)>,
    code_size: u32,
    data_size: u32,
    pending_data: Vec<(&'a str, u32)>,
}

impl<'a> Assembler<'a> {
    fn assemble(source: &'a str) -> Result<Image, Located<AsmError>> {
        let mut asm = Assembler {
            labels: HashMap::new(),
            items: Vec::new(),
            code_size: 0,
            data_size: 0,
            pending_data: Vec::new(),
        };
        for (i, line) in source.lines().enumerate() {
            asm.line(line).at(i + 1)?;
        }
        // Data follows the code.
        for (name, offset) in std::mem::take(&mut asm.pending_data) {
            asm.labels.insert(name, asm.code_size + offset);
        }
        let mut image = Image::default();
        for (line, item) in &asm.items {
            match item {
                Item::Code { op, operands } => {
                    image.code.push(asm.instruction(*op, operands).at(*line)?);
                    image.lines.push(*line);
                }
                Item::Bytes(b) => image.data.extend_from_slice(b),
            }
        }
        let size = image.code.len() * Inst::SIZE + image.data.len();
        if size > MEMORY / 2 {
            return Err(Located { line: 0, error: AsmError::TooLarge(size) });
        }
        image.symbols = asm.labels.iter().map(|(name, at)| (*at, name.to_string())).collect();
        Ok(image)
    }

    fn line(&mut self, line: &'a str) -> Result<(), AsmError> {
        let mut rest = line.split(';').next().unwrap_or("").trim();
        let mut label = None;
        if let Some((name, tail)) = rest.split_once(':') {
            let name = name.trim();
            if self.labels.contains_key(name) || self.pending_data.iter().any(|(n, _)| *n == name) {
                return Err(AsmError::DuplicateLabel(name.to_string()));
            }
            label = Some(name);
            rest = tail.trim();
        }
        let (word, args) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let data = match word {
            ".text" => {
                let text = args.trim().trim_matches('"').replace("\\n", "\n");
                let mut bytes = text.into_bytes();
                bytes.push(0);
                Some(bytes)
            }
            ".words" => {
                let mut bytes = Vec::new();
                for w in args.split(',') {
                    bytes.extend(parse_number(w.trim())?.to_le_bytes());
                }
                Some(bytes)
            }
            ".space" => Some(vec![0; parse_number(args.trim())? as usize]),
            _ => None,
        };
        let index = self.items.len() + 1;
        match data {
            Some(bytes) => {
                if let Some(name) = label {
                    self.pending_data.push((name, self.data_size));
                }
                self.data_size += bytes.len() as u32;
                self.items.push((index, Item::Bytes(bytes)));
            }
            None => {
                if let Some(name) = label {
                    self.labels.insert(name, self.code_size);
                }
                if word.is_empty() {
                    return Ok(());
                }
                let op = Opcode::ALL
                    .iter()
                    .copied()
                    .find(|o| o.mnemonic() == word)
                    .ok_or_else(|| AsmError::UnknownInstruction(word.to_string()))?;
                let operands: Vec<&str> = args.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                self.code_size += Inst::SIZE as u32;
                self.items.push((index, Item::Code { op, operands }));
            }
        }
        Ok(())
    }

    fn value(&self, text: &str) -> Result<i32, AsmError> {
        if text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '\'') {
            return parse_number(text);
        }
        self.labels.get(text).map(|&v| v as i32).ok_or_else(|| AsmError::UndefinedLabel(text.to_string()))
    }

    fn instruction(&self, op: Opcode, operands: &[&str]) -> Result<Inst, AsmError> {
        let reg = |s: &str| Reg::parse(s).ok_or_else(|| AsmError::BadRegister(s.to_string()));
        let base = Inst { op, ..Inst::NOP };
        Ok(match (op.shape(), operands) {
            (Shape::None, []) => base,
            (Shape::Reg, [a]) => Inst { a: reg(a)?, ..base },
            (Shape::RegReg, [a, b]) => Inst { a: reg(a)?, b: reg(b)?, ..base },
            (Shape::RegRegReg, [a, b, c]) => Inst { a: reg(a)?, b: reg(b)?, c: reg(c)?, ..base },
            (Shape::RegImm, [a, i]) => Inst { a: reg(a)?, imm: self.value(i)?, ..base },
            (Shape::RegRegImm | Shape::RegRegTarget, [a, b, i]) => {
                Inst { a: reg(a)?, b: reg(b)?, imm: self.value(i)?, ..base }
            }
            (Shape::Target, [t]) => Inst { imm: self.value(t)?, ..base },
            (shape, found) => {
                let expected = match shape {
                    Shape::None => 0,
                    Shape::Reg | Shape::Target => 1,
                    Shape::RegReg | Shape::RegImm => 2,
                    Shape::RegRegReg | Shape::RegRegImm | Shape::RegRegTarget => 3,
                };
                return Err(AsmError::Operands { mnemonic: op.mnemonic(), expected, found: found.len() });
            }
        })
    }
}

fn parse_number(s: &str) -> Result<i32, AsmError> {
    let bad = || AsmError::BadNumber(s.to_owned());
    if let Some(c) = s.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return match c {
            "\\n" => Ok('\n' as i32),
            _ => c.chars().next().map(|c| c as i32).ok_or_else(bad),
        };
    }
    let (sign, digits) = if let Some(d) = s.strip_prefix('-') { (-1i64, d) } else { (1, s) };
    let value = match digits.get(..2) {
        Some("0x") => i64::from_str_radix(&digits[2..], 16),
        Some("0b") => i64::from_str_radix(&digits[2..], 2),
        _ => digits.parse(),
    };
    value.ok().and_then(|v| i32::try_from(sign * v).ok()).ok_or_else(bad)
}

impl Image {
    fn to_bytes(&self) -> Vec<u8> {
        self.code.iter().flat_map(|i| i.encode()).chain(self.data.iter().copied()).collect()
    }

    fn disassemble(&self) -> String {
        let mut out = String::new();
        for (i, inst) in self.code.iter().enumerate() {
            let at = (i * Inst::SIZE) as u32;
            if let Some(name) = self.symbols.get(&at) {
                out += &format!("{name}:\n");
            }
            let note = inst
                .target()
                .and_then(|t| self.symbols.get(&t))
                .map(|n| format!("  ; {n}"))
                .unwrap_or_default();
            out += format!("  {at:04x}  {inst}{note}").trim_end();
            out.push('\n');
        }
        for (i, chunk) in self.data.chunks(8).enumerate() {
            let hex: Vec<String> = chunk.iter().map(|b| format!("{b:02x}")).collect();
            let text: String =
                chunk.iter().map(|&b| if b.is_ascii_graphic() { b as char } else { '.' }).collect();
            out += &format!("  {:04x}  {:<23}  {text}\n", self.code.len() * Inst::SIZE + i * 8, hex.join(" "));
        }
        out
    }

    /// Removes instructions without effect and shortens jumps to jumps. Returns how many were removed.
    fn optimize(&mut self) -> usize {
        let targets: Vec<u32> = self.code.iter().filter_map(Inst::target).collect();
        let resolve = |mut t: u32| {
            for _ in 0..8 {
                match self.code.get(t as usize / Inst::SIZE) {
                    Some(Inst { op: Opcode::Jump, imm, .. }) => t = *imm as u32,
                    _ => break,
                }
            }
            t
        };
        let resolved: Vec<Option<u32>> = self.code.iter().map(|i| i.target().map(resolve)).collect();
        for (inst, t) in self.code.iter_mut().zip(resolved) {
            if let Some(t) = t {
                inst.imm = t as i32;
            }
        }
        let useless = |i: usize, inst: &Inst| match inst {
            Inst { op: Opcode::Nop, .. } => true,
            Inst { op: Opcode::Move, a, b, .. } => a == b,
            Inst { op: Opcode::AddI, a, b, imm: 0, .. } => a == b,
            Inst { op: Opcode::Jump, imm, .. } => *imm as usize == (i + 1) * Inst::SIZE,
            _ => false,
        };
        let keep: Vec<bool> = self.code.iter().enumerate().map(|(i, inst)| !useless(i, inst)).collect();
        let mut moved = Vec::with_capacity(keep.len() + 1);
        let mut at = 0u32;
        for k in &keep {
            moved.push(at);
            at += if *k { Inst::SIZE as u32 } else { 0 };
        }
        moved.push(at);
        let old_end = (self.code.len() * Inst::SIZE) as u32;
        let relocate = |v: u32| if v < old_end { moved[v as usize / Inst::SIZE] } else { v - old_end + at };
        for inst in &mut self.code {
            let is_address = inst.op == Opcode::Load && self.symbols.contains_key(&(inst.imm as u32)) && inst.imm as u32 >= old_end;
            if inst.target().is_some() || is_address {
                inst.imm = relocate(inst.imm as u32) as i32;
            }
        }
        self.symbols = std::mem::take(&mut self.symbols).into_iter().map(|(a, n)| (relocate(a), n)).collect();
        let before = self.code.len();
        let mut flags = keep.iter();
        self.code.retain(|_| *flags.next().unwrap());
        let mut flags = keep.into_iter();
        self.lines.retain(|_| flags.next().unwrap());
        assert!(targets.len() <= before);
        before - self.code.len()
    }
}

// ================================================================= machine

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    BadOpcode(u8),
    BadRegister(u8),
    Truncated,
    Address(u32),
    DivideByZero,
    BadSyscall(i32),
    StepLimit(u64),
    Output(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::BadOpcode(b) => write!(f, "bad opcode {b:#04x}"),
            Fault::BadRegister(r) => write!(f, "bad register {r}"),
            Fault::Truncated => write!(f, "truncated instruction"),
            Fault::Address(a) => write!(f, "address {a:#x} is outside of the memory"),
            Fault::DivideByZero => write!(f, "division by zero"),
            Fault::BadSyscall(n) => write!(f, "unknown system call {n}"),
            Fault::StepLimit(n) => write!(f, "stopped after {n} steps"),
            Fault::Output(s) => write!(f, "output failed: {s}"),
        }
    }
}

impl std::error::Error for Fault {}

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Self {
        Fault::Output(e.to_string())
    }
}

pub struct Machine<'io> {
    regs: [i32; Reg::COUNT],
    memory: Vec<u8>,
    pc: u32,
    steps: u64,
    input: &'io [u8],
    output: &'io mut Vec<u8>,
    profile: Option<BTreeMap<Opcode2, u64>>,
}

/// Opcodes ordered by name, for the profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Opcode2(&'static str);

impl<'io> Machine<'io> {
    pub fn new(program: &[u8], input: &'io [u8], output: &'io mut Vec<u8>) -> Self {
        let mut memory = vec![0u8; MEMORY];
        memory[..program.len()].copy_from_slice(program);
        let mut regs = [0; Reg::COUNT];
        regs[Reg::SP.0 as usize] = STACK_TOP as i32;
        Machine { regs, memory, pc: 0, steps: 0, input, output, profile: None }
    }

    fn reg(&self, r: Reg) -> i32 {
        self.regs[r.0 as usize]
    }

    fn set(&mut self, r: Reg, v: i32) {
        if r != Reg::ZERO {
            self.regs[r.0 as usize] = v;
        }
    }

    fn bytes<const N: usize>(&self, at: u32) -> Result<[u8; N], Fault> {
        let at = at as usize;
        let slice = self.memory.get(at..at.saturating_add(N)).ok_or(Fault::Address(at as u32))?;
        slice.try_into().map_err(|_| Fault::Address(at as u32))
    }

    fn store(&mut self, at: u32, bytes: &[u8]) -> Result<(), Fault> {
        let start = at as usize;
        match self.memory.get_mut(start..start.saturating_add(bytes.len())) {
            Some(slot) => {
                slot.copy_from_slice(bytes);
                Ok(())
            }
            None => Err(Fault::Address(at)),
        }
    }

    fn push(&mut self, v: i32) -> Result<(), Fault> {
        let sp = self.reg(Reg::SP).wrapping_sub(4);
        self.store(sp as u32, &v.to_le_bytes())?;
        self.set(Reg::SP, sp);
        Ok(())
    }

    fn pop(&mut self) -> Result<i32, Fault> {
        let sp = self.reg(Reg::SP);
        let v = i32::from_le_bytes(self.bytes(sp as u32)?);
        self.set(Reg::SP, sp.wrapping_add(4));
        Ok(v)
    }

    fn syscall(&mut self, a: Reg, n: i32) -> Result<(), Fault> {
        match n {
            1 => self.output.extend_from_slice(self.reg(a).to_string().as_bytes()),
            2 => {
                let mut at = self.reg(a) as u32;
                loop {
                    let [b] = self.bytes::<1>(at)?;
                    if b == 0 {
                        break;
                    }
                    self.output.push(b);
                    at += 1;
                }
            }
            3 => self.output.push(self.reg(a) as u8),
            4 => {
                let v = match self.input.split_first() {
                    Some((b, rest)) => {
                        self.input = rest;
                        i32::from(*b)
                    }
                    None => -1,
                };
                self.set(a, v);
            }
            _ => return Err(Fault::BadSyscall(n)),
        }
        Ok(())
    }

    /// Returns false when the program halts.
    fn step(&mut self) -> Result<bool, Fault> {
        let raw = self.bytes::<{ Inst::SIZE }>(self.pc)?;
        let Inst { op, a, b, c, imm } = Inst::decode(&raw)?;
        if let Some(p) = &mut self.profile {
            *p.entry(Opcode2(op.mnemonic())).or_insert(0) += 1;
        }
        self.steps += 1;
        let mut next = self.pc + Inst::SIZE as u32;
        let (x, y) = (self.reg(b), self.reg(c));
        let address = x.wrapping_add(imm) as u32;
        match op {
            Opcode::Halt => return Ok(false),
            Opcode::Nop => {}
            Opcode::Load => self.set(a, imm),
            Opcode::Move => self.set(a, x),
            Opcode::Add => self.set(a, x.wrapping_add(y)),
            Opcode::Sub => self.set(a, x.wrapping_sub(y)),
            Opcode::Mul => self.set(a, x.wrapping_mul(y)),
            Opcode::Div | Opcode::Rem if y == 0 => return Err(Fault::DivideByZero),
            Opcode::Div => self.set(a, x.wrapping_div(y)),
            Opcode::Rem => self.set(a, x.wrapping_rem(y)),
            Opcode::And => self.set(a, x & y),
            Opcode::Or => self.set(a, x | y),
            Opcode::Xor => self.set(a, x ^ y),
            Opcode::Shl => self.set(a, x.wrapping_shl(y as u32)),
            Opcode::Shr => self.set(a, ((x as u32).wrapping_shr(y as u32)) as i32),
            Opcode::AddI => self.set(a, x.wrapping_add(imm)),
            Opcode::LoadW => {
                let v = i32::from_le_bytes(self.bytes(address)?);
                self.set(a, v);
            }
            Opcode::StoreW => self.store(address, &self.reg(a).to_le_bytes())?,
            Opcode::LoadB => {
                let [v] = self.bytes::<1>(address)?;
                self.set(a, v.into());
            }
            Opcode::StoreB => self.store(address, &[self.reg(a) as u8])?,
            Opcode::Jump => next = imm as u32,
            Opcode::Beq | Opcode::Bne | Opcode::Blt | Opcode::Bge => {
                let left = self.reg(a);
                let taken = match op {
                    Opcode::Beq => left == x,
                    Opcode::Bne => left != x,
                    Opcode::Blt => left < x,
                    _ => left >= x,
                };
                if taken {
                    next = imm as u32;
                }
            }
            Opcode::Call => {
                self.push(next as i32)?;
                next = imm as u32;
            }
            Opcode::Ret => next = self.pop()? as u32,
            Opcode::Push => self.push(self.reg(a))?,
            Opcode::Pop => {
                let v = self.pop()?;
                self.set(a, v);
            }
            Opcode::Sys => self.syscall(a, imm)?,
        }
        self.pc = next;
        Ok(true)
    }

    pub fn run(&mut self, limit: u64) -> Result<u64, Fault> {
        while self.steps < limit {
            if !self.step()? {
                return Ok(self.steps);
            }
        }
        Err(Fault::StepLimit(limit))
    }
}

const PRIMES: &str = "
; prints all primes below 50
        li   r1, 2
outer:  li   r2, 50
        bge  r1, r2, done
        li   r2, 2
inner:  mul  r3, r2, r2
        blt  r1, r3, prime
        rem  r3, r1, r2
        beq  r3, zero, next
        addi r2, r2, 1
        j    inner
prime:  sys  r1, 1
        li   r4, ' '
        sys  r4, 3
next:   addi r1, r1, 1
        nop
        mv   r5, r5
        j    outer
done:   li   r4, '\\n'
        sys  r4, 3
        halt
";

const HELLO: &str = "
        li   r1, text
        sys  r1, 2
        li   r1, 10
        call fact
        sys  r2, 1
        j    skip
skip:   halt
fact:   li   r2, 1              ; r2 = r1!
        blt  r1, r2, back
        push r1
        addi r1, r1, -1
        call fact
        pop  r1
        mul  r2, r2, r1
back:   ret
text:   .text \"10! = \\n\"
table:  .words 1, -2, 0x10, 0b101
";

const UPPER: &str = "
loop:   sys  r1, 4
        blt  r1, zero, end
        li   r2, 'a'
        blt  r1, r2, put
        li   r2, '{'
        bge  r1, r2, put
        addi r1, r1, -32
put:    sys  r1, 3
        j    loop
end:    halt
";

fn sieve(n: usize) -> String {
    format!(
        "
        li   r1, 2
        li   r2, {n}
        li   r9, flags
        li   r10, 1
        li   r8, 0
loop:   bge  r1, r2, end
        add  r3, r9, r1
        lb   r4, r3, 0
        bne  r4, zero, skip
        addi r8, r8, 1
        add  r5, r1, r1
mark:   bge  r5, r2, skip
        add  r6, r9, r5
        sb   r10, r6, 0
        add  r5, r5, r1
        j    mark
skip:   addi r1, r1, 1
        j    loop
end:    sys  r8, 1
        halt
flags:  .space {n}
"
    )
}

fn execute(source: &str, input: &str, profile: bool) -> Result<String, Box<dyn std::error::Error>> {
    let mut image = Assembler::assemble(source).map_err(|e| e.to_string())?;
    let removed = image.optimize();
    let mut out = Vec::new();
    let mut machine = Machine::new(&image.to_bytes(), input.as_bytes(), &mut out);
    if profile {
        machine.profile = Some(BTreeMap::new());
    }
    let steps = machine.run(200_000_000)?;
    let mut summary = format!("[{steps} steps, {removed} removed]");
    let counts = machine.profile.take();
    drop(machine);
    if let Some(p) = counts {
        let mut top: Vec<_> = p.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        for (Opcode2(name), n) in top.iter().take(3) {
            summary += &format!(" {name}={n}");
        }
    }
    Ok(format!("{}\n{summary}", String::from_utf8(out)?.trim_end()))
}

fn once() {
    let scale: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(1000);
    for (name, source, input) in [("primes", PRIMES, ""), ("hello", HELLO, ""), ("upper", UPPER, "Hello, world! {x}")] {
        match execute(source, input, true) {
            Ok(text) => println!("{name}: {text}"),
            Err(e) => println!("{name}: {e}"),
        }
    }
    let mut image = Assembler::assemble(HELLO).expect("HELLO is correct");
    print!("{}", image.disassemble());
    println!("optimized: {} fewer", image.optimize());
    print!("{}", image.disassemble());

    for bad in [
        "li r1",
        "nop\n\nfly r1",
        "li r16, 3",
        "j nowhere",
        "a: nop\na: nop",
        "li r1, 0xZZ",
        "li r1, 1\ndiv r1, r1, zero",
        "lw r1, sp, 100",
        "loop: j loop",
        "li r1, 1\nsys r1, 99",
        ".words 0xFF",
    ] {
        let result = Assembler::assemble(bad).map_err(|e| e.to_string()).and_then(|image| {
            let mut sink = Vec::new();
            Machine::new(&image.to_bytes(), &[], &mut sink).run(10_000).map_err(|e| e.to_string())
        });
        println!("{:<28} {result:?}", bad.replace('\n', " | "));
    }
    match execute(&sieve(scale), "", false) {
        Ok(text) => println!("sieve: {text}"),
        Err(e) => println!("sieve: {e}"),
    }
}

#[test]
fn encoding_round_trip() {
    for &op in Opcode::ALL {
        let i = Inst { op, a: Reg(3), b: Reg(15), c: Reg(1), imm: -77 };
        assert_eq!(Inst::decode(&i.encode()), Ok(i));
    }
    assert_eq!(Inst::decode(&[0xEE, 0, 0, 0, 0, 0, 0, 0]), Err(Fault::BadOpcode(0xEE)));
    assert_eq!(Inst::decode(&[1, 2]), Err(Fault::Truncated));
}

#[test]
fn numbers() {
    assert_eq!(parse_number("-0x10"), Ok(-16));
    assert_eq!(parse_number("'A'"), Ok(65));
    assert_eq!(parse_number("0b11"), Ok(3));
    assert!(parse_number("99999999999").is_err());
}

#[test]
fn optimizer_keeps_behaviour() {
    for source in [PRIMES, HELLO] {
        let mut image = Assembler::assemble(source).unwrap();
        let mut plain = Vec::new();
        Machine::new(&image.to_bytes(), &[], &mut plain).run(100_000).unwrap();
        assert!(image.optimize() > 0);
        let mut small = Vec::new();
        Machine::new(&image.to_bytes(), &[], &mut small).run(100_000).unwrap();
        assert_eq!(plain, small);
    }
}

#[test]
fn errors_name_the_problem() {
    let e = Assembler::assemble("nop\nadd r1, r2").unwrap_err();
    assert_eq!(e.to_string(), "line 2: add needs 3 operands, found 2");
}

#[test]
fn stack_faults() {
    let image = Assembler::assemble("pop r1").unwrap();
    let mut sink = Vec::new();
    let r = Machine::new(&image.to_bytes(), &[], &mut sink).run(10);
    assert_eq!(r, Err(Fault::Address(STACK_TOP)));
}
fn main() { for _ in 0..300 { let _ = once(); } }
