//! Shared by the tests and examples: a loader, a builder and a generator of
//! random functions, and the comparison with the interpreter.
#![allow(dead_code)]
pub mod kernels;
pub mod load;
pub mod random;
pub mod source;

use load::{CLOBBER1, CLOBBER8, CLOBBER_F, CLOBBER_MIX, Image, Ran, fn_line};
use pon_ir::*;
use pon_ssa::interp::{Interp, Stop, mask, same, wide};
use pon_ssa::{Args, Block, Edge, Func, Loc, Node, Op, Term, Value};
use std::collections::HashMap;

/// Names the seed when something panics or, as wrong code may, crashes.
pub struct Seed(u64);
static CURRENT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Handler, mask, flags. Rust gives each thread a second stack for handlers,
/// which is used with flag 1 (SA_ONSTACK).
#[repr(C)]
struct Action(extern "C" fn(i32), u32, i32);
unsafe extern "C" { fn sigaction(n: i32, new: *const Action, old: *mut Action) -> i32; }
extern "C" fn crashed(n: i32) {
    eprintln!("signal {n} with seed {}", CURRENT.load(std::sync::atomic::Ordering::Relaxed));
    std::process::exit(1);
}
impl Seed {
    pub fn new(seed: u64) -> Seed {
        // SIGILL, SIGTRAP, SIGBUS, SIGSEGV
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| for n in [4, 5, 10, 11] { unsafe { sigaction(n, &Action(crashed, 0, 1), std::ptr::null_mut()) }; });
        CURRENT.store(seed, std::sync::atomic::Ordering::Relaxed);
        Seed(seed)
    }
}
impl Drop for Seed {
    fn drop(&mut self) { if std::thread::panicking() { eprintln!("failed with seed {}", self.0); } }
}

/// Builds a function block by block; blocks may be ended in any order.
pub struct Builder { pub f: Func, pub cur: usize, line: u32 }

impl Builder {
    pub fn new(sym: u32, params: &[Ty], ret: Ty) -> (Builder, Vec<Value>) {
        let mut b = Builder { f: Func { raw_access: false, sym: SymId(sym), ret, nodes: vec![], pool: vec![], blocks: vec![], slots: vec![], promises: vec![], mixes: false, strs: vec![], tables: vec![] }, cur: 0, line: 0 };
        let (_, p) = b.block(params, 0);
        (b, p)
    }
    pub fn block(&mut self, params: &[Ty], depth: u32) -> (BlockId, Vec<Value>) {
        let params: Vec<Value> = params.iter().map(|&ty| self.node(Op::Param, ty)).collect();
        self.f.blocks.push(Block { params: params.clone(), nodes: vec![], term: Term::Unreachable, loop_depth: depth });
        (BlockId(self.f.blocks.len() as u32 - 1), params)
    }
    pub fn at(&mut self, b: BlockId) { self.cur = b.0 as usize; }
    pub fn node(&mut self, op: Op, ty: Ty) -> Value {
        self.f.nodes.push(Node { op, ty });
        Value(self.f.nodes.len() as u32 - 1)
    }
    pub fn push(&mut self, op: Op, ty: Ty) -> Value {
        // A promise about the number, which is gone before code is made.
        if let Op::Cast(a) = op && ty == Ty::Usize && self.f.ty(a) == ty { return a }
        let v = self.node(op, ty);
        self.f.blocks[self.cur].nodes.push(v);
        v
    }
    pub fn loc(&mut self) -> Loc {
        self.line += 1;
        Loc { func: self.f.sym, pos: Pos { line: self.line, col: self.line * 7 % 90 + 1 } }
    }
    pub fn konst(&mut self, ty: Ty, v: i64) -> Value { self.push(Op::Const(mask(ty, v as u64)), ty) }
    pub fn bin(&mut self, op: BinOp, a: Value, b: Value, trap: bool) -> Value {
        let (loc, ty) = (self.loc(), self.f.ty(a));
        self.push(Op::Bin { op, a, b, trap, loc }, ty)
    }
    /// With a constant on the right; shift amounts are u64.
    pub fn bini(&mut self, op: BinOp, a: Value, c: i64, trap: bool) -> Value {
        let ty = if matches!(op, BinOp::Shl | BinOp::Shr) { Ty::U64 } else { self.f.ty(a) };
        let c = self.konst(ty, c);
        self.bin(op, a, c, trap)
    }
    pub fn cmp(&mut self, op: CmpOp, a: Value, b: Value) -> Value { self.push(Op::Cmp { op, a, b }, Ty::Bool) }
    pub fn cmpi(&mut self, op: CmpOp, a: Value, c: i64) -> Value { let c = self.konst(self.f.ty(a), c); self.cmp(op, a, c) }
    pub fn cast(&mut self, a: Value, ty: Ty) -> Value { self.push(Op::Cast(a), ty) }
    pub fn select(&mut self, cond: Value, a: Value, b: Value) -> Value { let ty = self.f.ty(a); self.push(Op::Select { cond, a, b }, ty) }
    pub fn call(&mut self, callee: u32, args: &[Value], ret: Ty) -> Value {
        let start = self.f.pool.len() as u32;
        self.f.pool.extend(args);
        self.push(Op::Call { caller: pon_ssa::Loc { func: pon_ir::SymId(0), pos: Default::default() }, callee: SymId(callee), args: Args { start, len: args.len() as u32 } }, ret)
    }
    pub fn float(&mut self, v: f64) -> Value { self.push(Op::Const(v.to_bits()), Ty::F64) }
    pub fn slot(&mut self, size: u32, align: u32) -> Value {
        self.f.slots.push(Slot { size, align });
        self.push(Op::SlotAddr(SlotId(self.f.slots.len() as u32 - 1)), Ty::Usize)
    }
    pub fn load(&mut self, ty: Ty, addr: Value, off: i32) -> Value { self.push(Op::Load { addr, off }, ty) }
    pub fn store(&mut self, addr: Value, off: i32, a: Value) { self.push(Op::Store { addr, off, a }, Ty::Unit); }
    pub fn bounds(&mut self, index: Value, len: Value) { let loc = self.loc(); self.push(Op::Bounds { index, len, loc }, Ty::Unit); }
    pub fn call_c(&mut self, f: CFn, args: &[Value]) -> Value {
        let start = self.f.pool.len() as u32;
        self.f.pool.extend(args);
        self.push(Op::CallC { f, args: Args { start, len: args.len() as u32 } }, f.sig().1)
    }
    pub fn str(&mut self, s: &str) -> u32 { self.f.strs.push(s.into()); self.f.strs.len() as u32 - 1 }
    pub fn end(&mut self, t: Term) { self.f.blocks[self.cur].term = t; }
    pub fn jump(&mut self, to: BlockId, args: &[Value]) { self.end(Term::Jump(Edge { to, args: args.to_vec() })); }
    pub fn branch(&mut self, cond: Value, then: (BlockId, &[Value]), els: (BlockId, &[Value])) {
        self.end(Term::Branch { cond, then: Edge { to: then.0, args: then.1.to_vec() }, els: Edge { to: els.0, args: els.1.to_vec() } });
    }
    pub fn ret(&mut self, v: Value) { self.end(Term::Return(Some(v))); }
}

pub const INTS: [Ty; 9] = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16];
/// All but F64.
pub const TYPES: [Ty; 10] = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::Bool];
pub const CMPS: [CmpOp; 6] = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
pub const BINS: [BinOp; 10] = [
    BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem, BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr,
];

/// SSA versions of the loader's callees, for the interpreter.
pub fn with_helpers(funcs: &[Func]) -> HashMap<SymId, Func> {
    let mut all: HashMap<SymId, Func> = funcs.iter().map(|f| (f.sym, f.clone())).collect();
    // The interpreter makes room for all slots, even huge ones that nothing refers to.
    for f in all.values_mut() {
        for (n, s) in f.slots.iter_mut().enumerate() { if !f.nodes.iter().any(|x| x.op == Op::SlotAddr(SlotId(n as u32))) { s.size = 0; } }
    }
    let (mut b, p) = Builder::new(CLOBBER1, &[Ty::U64], Ty::U64);
    let v = b.bini(BinOp::Mul, p[0], 3, false);
    let v = b.bini(BinOp::Add, v, 1, false);
    b.ret(v);
    all.insert(b.f.sym, b.f);
    let (mut b, p) = Builder::new(CLOBBER8, &[Ty::U64; 8], Ty::U64);
    let mut h = p[0];
    for &x in &p[1..] { h = b.bini(BinOp::Mul, h, 31, false); h = b.bin(BinOp::Add, h, x, false); }
    b.ret(h);
    all.insert(b.f.sym, b.f);
    let (mut b, p) = Builder::new(CLOBBER_F, &[Ty::F64], Ty::F64);
    let (k, one) = (b.float(1.5), b.float(1.0));
    let v = b.bin(BinOp::Mul, p[0], k, false);
    let v = b.bin(BinOp::Add, v, one, false);
    b.ret(v);
    all.insert(b.f.sym, b.f);
    let (mut b, p) = Builder::new(CLOBBER_MIX, &[Ty::F64, Ty::I64].repeat(8), Ty::F64);
    let k = b.float(1.5);
    let mut h = p[0];
    for i in 0..8 {
        if i > 0 { h = b.bin(BinOp::Mul, h, k, false); h = b.bin(BinOp::Add, h, p[2 * i], false); }
        let x = b.cast(p[2 * i + 1], Ty::F64);
        h = b.bin(BinOp::Add, h, x, false);
    }
    b.ret(h);
    all.insert(b.f.sym, b.f);
    all
}

pub fn expected(all: &HashMap<SymId, Func>, sym: SymId, args: &[u64], steps: u64) -> Option<(Ran, Vec<u8>)> {
    let mut m = Interp::new(all, steps);
    let ran = match m.call(sym, args) {
        Ok(v) => Ran::Value(same(all[&sym].ret, v)),
        Err(Stop::Panic(message, loc)) => Ran::Panic { message, line: fn_line(loc.func) + loc.pos.line, col: loc.pos.col },
        Err(Stop::Exit(code)) => Ran::Exit(code),
        Err(Stop::Limit) => return None,
        Err(Stop::Broken(e)) => panic!("the function itself is wrong: {e}"),
    };
    Some((ran, (m.state.stdout + "|" + &m.state.stderr).into_bytes()))
}

/// Runs a compiled function with garbage where the convention allows it, and
/// removes garbage from its result.
pub fn native(image: &Image, f: &Func, args: &[u64]) -> (Ran, Vec<u8>) {
    let params: Vec<Ty> = f.blocks[0].params.iter().map(|&p| f.ty(p)).collect();
    native_of(image, f.sym, &params, f.ret, args)
}

pub fn native_of(image: &Image, sym: SymId, params: &[Ty], ret: Ty, args: &[u64]) -> (Ran, Vec<u8>) {
    let (mut ints, mut floats) = (vec![], vec![]);
    for (&a, &t) in args.iter().zip(params) {
        match t {
            Ty::F64 => floats.push(a),
            Ty::F32 => floats.push(a | 0xBAD0_BAD0 << 32),
            Ty::I8 | Ty::I16 | Ty::I32 => ints.push(wide(t, a) as u32 as u64 | 0xA5A5_1234_0000_0000),
            _ => ints.push(a),
        }
    }
    let (ran, out, d0) = image.run_regs(sym, &ints, &floats);
    let ran = match (ran, ret) {
        (Ran::Value(_), Ty::Unit) => Ran::Value(0),
        (Ran::Value(_), Ty::F64) => Ran::Value(same(Ty::F64, d0)),
        (Ran::Value(_), Ty::F32) => Ran::Value(same(Ty::F32, d0 & 0xFFFF_FFFF)),
        // Must be extended to 32 bits.
        (Ran::Value(v), t @ (Ty::I8 | Ty::I16 | Ty::I32)) if v as u32 == wide(t, v) as u32 => Ran::Value(mask(t, v)),
        (r, _) => r,
    };
    (ran, out)
}

pub fn compile(f: &Func) -> CompiledFn {
    pon_ssa::verify::verify(f).unwrap_or_else(|e| panic!("invalid test function: {e}\n{}", show(f)));
    match pon_emit::emit_checked(f) {
        Ok(c) => { assert_eq!(c, pon_emit::emit(f), "output depends on earlier functions"); c }
        Err(e) => panic!("allocation is wrong: {e}\n{}", show(f)),
    }
}

/// Compiles the functions together and compares each listed call with the interpreter.
pub fn check(funcs: &[Func], calls: &[(u32, Vec<u64>)]) {
    let compiled: Vec<(SymId, CompiledFn)> = funcs.iter().map(|f| (f.sym, compile(f))).collect();
    let all = with_helpers(funcs);
    let image = Image::new(&compiled, false);
    // Without optimization a sample of a long list has to do.
    let step = if cfg!(debug_assertions) && calls.len() > 40 { 7 } else { 1 };
    for (sym, args) in calls.iter().step_by(step) {
        let i = funcs.iter().position(|f| f.sym.0 == *sym).unwrap();
        let want = expected(&all, SymId(*sym), args, 100_000_000).expect("out of steps");
        let got = native(&image, &funcs[i], args);
        if got != want {
            println!("{}\n{}", show(&funcs[i]), disassemble(&compiled[i].1));
            panic!("fn {sym} args {args:x?}:\nexpected {want:x?}\n     got {got:x?}");
        }
    }
}

pub fn show(f: &Func) -> String {
    let mut s = format!("fn {:?} -> {:?} {:?}\n", f.sym, f.ret, f.slots);
    for (n, b) in f.blocks.iter().enumerate() {
        let ps: Vec<String> = b.params.iter().map(|&p| format!("v{}: {:?}", p.0, f.ty(p))).collect();
        s += &format!(" b{n}({}):\n", ps.join(", "));
        for &v in &b.nodes {
            let mut line = format!("  v{}: {:?} = {:?}", v.0, f.ty(v), f.node(v).op);
            if let Op::Call { args, .. } | Op::CallC { args, .. } = f.node(v).op { line += &format!(" {:?}", f.args(args)); }
            if let Some(at) = line.find(", loc: Loc") { let end = line.rfind('}').unwrap(); line.replace_range(at..end, " "); }
            s += &(line + "\n");
        }
        s += &format!("  {:?}\n", b.term);
    }
    s
}

/// Disassembles with the system tools, for failure messages and curiosity.
pub fn disassemble(c: &CompiledFn) -> String {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("pon-emit-dis-{}", std::process::id()));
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
        for r in c.relocs.iter().filter(|r| r.at as usize == n) { text += &format!("   ; {:?} {:?}", r.kind, r.target); }
        text.push('\n');
    }
    text
}
