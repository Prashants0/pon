//! Shared by the tests: an in-process loader, random programs and builders.
#![allow(dead_code)]
pub mod load;
pub mod random;

use load::{Image, Ran};
use pon_ir::*;
use pon_ssa::interp::{Stop, same};
use pon_ssa::ir::Interp;

/// Runs a function both ways. None if the interpreter gave up, otherwise its
/// result and output, and those of the compiled code.
#[allow(clippy::type_complexity)]
pub fn both(image: &Image, funcs: &[IrFn], f: &IrFn, args: &[u64], steps: u64) -> Option<[(Ran, String); 2]> {
    let mut m = Interp::new(funcs, true, steps);
    let expected = match m.call(f.sym, args) {
        Ok(v) => Ran::Value(same(f.ret, v)),
        Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: load::fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
        Err(Stop::Exit(code)) => Ran::Exit(code),
        Err(Stop::Limit) => return None,
        Err(Stop::Broken(why)) => panic!("the test itself is wrong: {why}"),
    };
    let (ran, out) = image.run(f, args);
    // Both kinds of output, told apart by their order.
    Some([(expected, m.state.stdout + "|" + &m.state.stderr), (ran, String::from_utf8_lossy(&out).into_owned())])
}

/// Builds an `IrFn` block by block. Blocks are laid out in the order they are begun.
pub struct Builder {
    pub f: IrFn,
    /// Per block id: instructions with their provisional value numbers.
    pub blocks: Vec<(Vec<(u32, Inst)>, Option<Term>, u32)>,
    layout: Vec<u32>,
    pub current: usize,
    next_value: u32,
    pub depth: u32,
    line: u32,
}

impl Builder {
    pub fn new(sym: u32, params: &[Ty], ret: Ty) -> Builder {
        let mut b = Builder {
            f: IrFn {
                raw_access: false, sym: SymId(sym),
                locals: params.to_vec(),
                param_count: params.len() as u32,
                ret,
                insts: vec![],
                blocks: vec![],
                slots: vec![],
                promises: vec![], mixes: false,
                strs: vec![], tables: vec![],
            },
            blocks: vec![],
            layout: vec![],
            current: 0,
            next_value: 0,
            depth: 0,
            line: 0,
        };
        let entry = b.block();
        b.begin(entry);
        b
    }
    pub fn local(&mut self, ty: Ty) -> Local {
        self.f.locals.push(ty);
        Local(self.f.locals.len() as u32 - 1)
    }
    pub fn str(&mut self, s: &str) -> u32 {
        self.f.strs.push(s.to_string());
        self.f.strs.len() as u32 - 1
    }
    pub fn slot(&mut self, size: u32, align: u32) -> SlotId {
        self.f.slots.push(Slot { size, align });
        SlotId(self.f.slots.len() as u32 - 1)
    }
    pub fn load(&mut self, ty: Ty, addr: Value, off: i32) -> Value { self.push(Inst::Load { ty, addr, off }) }
    pub fn store(&mut self, ty: Ty, addr: Value, off: i32, a: Value) { self.push(Inst::Store { ty, addr, off, a }); }
    pub fn float(&mut self, v: f64) -> Value { self.push(Inst::Const { ty: Ty::F64, bits: v.to_bits() }) }
    pub fn block(&mut self) -> BlockId {
        self.blocks.push((vec![], None, 0));
        BlockId(self.blocks.len() as u32 - 1)
    }
    pub fn begin(&mut self, b: BlockId) {
        self.layout.push(b.0);
        self.current = b.0 as usize;
        self.blocks[self.current].2 = self.depth;
    }
    pub fn end(&mut self, t: Term) {
        let slot = &mut self.blocks[self.current].1;
        assert!(slot.is_none());
        *slot = Some(t);
    }
    pub fn ended(&self) -> bool { self.blocks[self.current].1.is_some() }
    pub fn pos(&mut self) -> Pos {
        self.line += 1;
        Pos { line: self.line, col: self.line * 7 % 90 + 1 }
    }
    pub fn push(&mut self, mut i: Inst) -> Value {
        // It says that the number is not that high.
        if let Inst::Cast { from: Ty::Usize, to: Ty::Usize, a } = &mut i {
            let most = self.konst(Ty::Usize, i64::MAX);
            *a = self.push(Inst::Bin { op: BinOp::And, ty: Ty::Usize, a: *a, b: most, trap: false, pos: Pos::default() });
        }
        self.next_value += 1;
        self.blocks[self.current].0.push((self.next_value - 1, i));
        Value(self.next_value - 1)
    }
    pub fn konst(&mut self, ty: Ty, v: i64) -> Value {
        self.push(Inst::Const { ty, bits: v as u64 & (!0 >> (64 - ty.bits())) })
    }
    pub fn get(&mut self, l: Local) -> Value { self.push(Inst::Get(l)) }
    pub fn set(&mut self, l: Local, v: Value) { self.push(Inst::Set(l, v)); }
    pub fn bin(&mut self, op: BinOp, ty: Ty, a: Value, b: Value, trap: bool) -> Value {
        let pos = self.pos();
        self.push(Inst::Bin { op, ty, a, b, trap, pos })
    }
    pub fn cmp(&mut self, op: CmpOp, ty: Ty, a: Value, b: Value) -> Value {
        self.push(Inst::Cmp { op, ty, a, b })
    }
    pub fn call(&mut self, callee: u32, args: Vec<Value>, ret: Ty) -> Value {
        self.push(Inst::Call { caller: Default::default(), callee: SymId(callee), args: args.into(), ret })
    }
    /// The same through the address of the function, `off` bytes further, which is 0.
    pub fn call_at(&mut self, callee: u32, mut args: Vec<Value>, ret: Ty, off: Option<Value>) -> Value {
        let at = self.push(Inst::FnAddr(SymId(callee)));
        args.push(match off { Some(off) => self.bin(BinOp::Add, Ty::Usize, at, off, false), None => at });
        self.push(Inst::CallAt { args: args.into(), ret })
    }
    pub fn ret(&mut self, v: Value) { self.end(Term::Return(Some(v))); }
    pub fn branch(&mut self, cond: Value, then: BlockId, els: BlockId) { self.end(Term::Branch { cond, then, els }); }
    /// Reorders blocks other than the entry.
    pub fn shuffle(&mut self, mut pick: impl FnMut(usize) -> usize) {
        for i in (2..self.layout.len()).rev() {
            let j = 1 + pick(i);
            self.layout.swap(i, j);
        }
    }
    /// Exchanges two neighbouring blocks other than the entry.
    pub fn swap_neighbours(&mut self, mut pick: impl FnMut(usize) -> usize) {
        if self.layout.len() > 2 {
            let i = 1 + pick(self.layout.len() - 2);
            self.layout.swap(i, i + 1);
        }
    }
    /// Flattens the blocks and renumbers values and blocks.
    pub fn finish(mut self) -> IrFn {
        let mut value = vec![u32::MAX; self.next_value as usize];
        let mut place = vec![u32::MAX; self.blocks.len()];
        for (n, &b) in self.layout.iter().enumerate() {
            place[b as usize] = n as u32;
        }
        for &b in &self.layout {
            let (insts, term, loop_depth) = std::mem::take(&mut self.blocks[b as usize]);
            let start = self.f.insts.len() as u32;
            for (id, inst) in insts {
                value[id as usize] = self.f.insts.len() as u32;
                let v = |x: Value| Value(value[x.0 as usize]);
                self.f.insts.push(match inst {
                    Inst::Set(l, a) => Inst::Set(l, v(a)),
                    Inst::Bin { op, ty, a, b, trap, pos } => Inst::Bin { op, ty, a: v(a), b: v(b), trap, pos },
                    Inst::Cmp { op, ty, a, b } => Inst::Cmp { op, ty, a: v(a), b: v(b) },
                    Inst::Not { ty, a } => Inst::Not { ty, a: v(a) },
                    Inst::Neg { ty, a, trap, pos } => Inst::Neg { ty, a: v(a), trap, pos },
                    Inst::Cast { from, to, a } => Inst::Cast { from, to, a: v(a) },
                    Inst::Call { callee, args, ret, caller } => {
                        Inst::Call { caller, callee, args: args.into_iter().map(v).collect(), ret }
                    }
                    Inst::CallAt { args, ret } => Inst::CallAt { args: args.into_iter().map(v).collect(), ret },
                    Inst::Atomic { op, ty, args } => Inst::Atomic { op, ty, args: args.into_iter().map(v).collect() },
                    Inst::CallC { f, args } => Inst::CallC { f, args: args.into_iter().map(v).collect() },
                    Inst::Float { op, ty, a } => Inst::Float { op, ty, a: v(a) },
                    Inst::Fma { ty, a, b, c } => Inst::Fma { ty, a: v(a), b: v(b), c: v(c) },
                    Inst::Bit { op, ty, a } => Inst::Bit { op, ty, a: v(a) },
                    Inst::Rotate { left, ty, a, b } => Inst::Rotate { left, ty, a: v(a), b: v(b) },
                    Inst::MulHi { ty, a, b } => Inst::MulHi { ty, a: v(a), b: v(b) },
                    Inst::Load { ty, addr, off } => Inst::Load { ty, addr: v(addr), off },
                    Inst::Store { ty, addr, off, a } => Inst::Store { ty, addr: v(addr), off, a: v(a) },
                    Inst::Copy { to, from, size, align } => Inst::Copy { to: v(to), from: v(from), size, align },
                    Inst::Bounds { index, len, pos } => Inst::Bounds { index: v(index), len: v(len), pos },
                    Inst::PrintVal { ty, a } => Inst::PrintVal { ty, a: v(a) },
                    Inst::PrintFixed { a, digits } => Inst::PrintFixed { a: v(a), digits },
                    Inst::PrintBytes { addr, len } => Inst::PrintBytes { addr: v(addr), len: v(len) },
                    Inst::Format { ty, a, debug, buf } => Inst::Format { ty, a: v(a), debug, buf: v(buf) },
                    Inst::FormatFixed { a, digits, buf } => Inst::FormatFixed { a: v(a), digits, buf: v(buf) },
                    Inst::PanicBytes { addr, len, pos } => Inst::PanicBytes { addr: v(addr), len: v(len), pos },
                    Inst::Const { .. } | Inst::Checked | Inst::Get(_) | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_) | Inst::FnAddr(_) | Inst::PrintStr(_) => inst,
                });
            }
            let block = |x: BlockId| BlockId(place[x.0 as usize]);
            let v = |x: Value| Value(value[x.0 as usize]);
            let term = match term.expect("block without a terminator") {
                Term::Jump(b) => Term::Jump(block(b)),
                Term::Branch { cond, then, els } => Term::Branch { cond: v(cond), then: block(then), els: block(els) },
                Term::Return(a) => Term::Return(a.map(v)),
                other => other,
            };
            self.f.blocks.push(Block { start, end: self.f.insts.len() as u32, term, loop_depth });
        }
        self.f
    }
}

/// Disassembles with the system tools, for failure messages and curiosity.
pub fn disassemble(c: &CompiledFn) -> String {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("pon-dis-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (src, obj) = (dir.join("t.s"), dir.join("t.o"));
    std::fs::write(&src, c.code.arm64().iter().map(|w| format!(".long {w:#x}\n")).collect::<String>()).unwrap();
    let mut cmd = Command::new("as");
    if cfg!(target_os = "macos") { cmd.args(["-arch", "arm64"]); }
    let _ = cmd.arg("-o").arg(&obj).arg(&src).output();
    let dump = if cfg!(target_os = "macos") {
        Command::new("otool").args(["-tv", "-X"]).arg(&obj).output().unwrap()
    } else {
        Command::new("objdump").args(["-d"]).arg(&obj).output().unwrap()
    };
    let _ = std::fs::remove_dir_all(&dir);
    let mut text = String::new();
    for (n, line) in String::from_utf8_lossy(&dump.stdout).lines().enumerate() {
        text += &format!("{:4x} {line}", n * 4);
        for r in c.relocs.iter().filter(|r| r.at as usize == n) {
            text += &format!("   ; {:?} {:?}", r.kind, r.target);
        }
        text.push('\n');
    }
    text
}
