//! A stack machine: opcodes by a table, and an assembler as a macro.
use std::fmt;

macro_rules! opcodes {
    ($($code:literal $name:ident $(($arg:ident : $ty:ty))? $mnemonic:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub enum Op { $($name $(($ty))?),+ }

        impl Op {
            pub fn code(&self) -> u8 {
                match self { $(opcodes!(@pat $name $($arg)?) => $code),+ }
            }
            pub fn mnemonic(&self) -> &'static str {
                match self { $(opcodes!(@pat $name $($arg)?) => $mnemonic),+ }
            }
            pub fn encode(&self, out: &mut Vec<u8>) {
                out.push(self.code());
                match *self {
                    $(Op::$name $(($arg))? => { $(out.extend_from_slice(&$arg.to_le_bytes());)? })+
                }
            }
            pub fn decode(bytes: &[u8]) -> Option<(Op, usize)> {
                let (&code, rest) = bytes.split_first()?;
                match code {
                    $($code => {
                        #[allow(unused_mut)]
                        let mut used = 1;
                        let op = Op::$name $(({
                            const N: usize = (<$ty>::BITS / 8) as usize;
                            used += N;
                            <$ty>::from_le_bytes(rest.get(..N)?.try_into().ok()?)
                        }))?;
                        let _ = rest;
                        Some((op, used))
                    })+
                    _ => None,
                }
            }
        }
    };
    (@pat $name:ident $arg:ident) => { Op::$name(_) };
    (@pat $name:ident) => { Op::$name };
}

opcodes! {
    0x01 Push(value: i32) "push",
    0x02 Pop "pop",
    0x10 Add "add",
    0x11 Sub "sub",
    0x12 Mul "mul",
    0x20 Dup "dup",
    0x30 JumpIfZero(to: u16) "jz",
    0x31 Jump(to: u16) "jmp",
    0x40 Print "print",
    0xff Halt "halt",
}

impl fmt::Display for Op {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:<6}", self.mnemonic())?;
        match self {
            Op::Push(v) => write!(f, "{v}"),
            Op::Jump(to) | Op::JumpIfZero(to) => write!(f, "@{to}"),
            _ => Ok(()),
        }
    }
}

macro_rules! program {
    ($($op:ident $($arg:literal)?);* $(;)?) => { [$(program!(@one $op $($arg)?)),*] };
    (@one push $n:literal) => { Op::Push($n) };
    (@one jz $n:literal) => { Op::JumpIfZero($n) };
    (@one jmp $n:literal) => { Op::Jump($n) };
    (@one pop) => { Op::Pop };
    (@one add) => { Op::Add };
    (@one sub) => { Op::Sub };
    (@one mul) => { Op::Mul };
    (@one dup) => { Op::Dup };
    (@one print) => { Op::Print };
    (@one halt) => { Op::Halt };
}

#[derive(Debug, PartialEq)]
enum Fault { Empty(usize), TooLong }

fn run(ops: &[Op], out: &mut Vec<i32>) -> Result<usize, Fault> {
    let mut stack: Vec<i32> = vec![];
    let (mut at, mut steps) = (0, 0);
    macro_rules! pop { () => { stack.pop().ok_or(Fault::Empty(at))? }; }
    macro_rules! binary { ($f:expr) => {{ let b = pop!(); let a = pop!(); let f: fn(i32, i32) -> i32 = $f; stack.push(f(a, b)); }}; }
    while let Some(op) = ops.get(at) {
        steps += 1;
        if steps > 1000 { return Err(Fault::TooLong); }
        at += 1;
        match *op {
            Op::Push(v) => stack.push(v),
            Op::Pop => { pop!(); }
            Op::Add => binary!(i32::wrapping_add),
            Op::Sub => binary!(|a, b| a.wrapping_sub(b)),
            Op::Mul => binary!(|a, b| a * b),
            Op::Dup => { let v = pop!(); stack.extend([v, v]); }
            Op::JumpIfZero(to) => if pop!() == 0 { at = to as usize },
            Op::Jump(to) => at = to.into(),
            Op::Print => { let v = pop!(); out.push(v); }
            Op::Halt => break,
        }
    }
    Ok(steps)
}

fn main() {
    let count = program! {
        push 3;
        dup; print;
        push 1; sub;
        dup; jz 8;
        jmp 1;
        push -7; push 6; mul; print;
        halt;
    };
    let mut bytes = vec![];
    count.iter().for_each(|op| op.encode(&mut bytes));
    println!("{} bytes: {:02x?}", bytes.len(), &bytes[..12]);
    let mut at = 0;
    let mut back = vec![];
    while let Some((op, used)) = Op::decode(&bytes[at..]) {
        println!("{at:3} {}", op.to_string().trim_end());
        at += used;
        back.push(op);
    }
    assert_eq!(&back[..], &count[..]);
    let mut out = vec![];
    println!("{:?} {out:?}", run(&count, &mut out));
    println!("{out:?}");
    println!("{:?}", run(&program![push 1; add], &mut out));
    println!("{:?}", run(&program![jmp 0], &mut out));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_code() { assert_eq!(Op::decode(&[0x99]), None); assert_eq!(Op::decode(&[1, 2]), None); }
    #[test]
    fn sizes() { let mut v = vec![]; Op::Push(-1).encode(&mut v); assert_eq!(v, [1, 255, 255, 255, 255]); }
}
