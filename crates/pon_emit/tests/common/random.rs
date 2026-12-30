//! Random valid SSA functions. The graph is arbitrary, including loops that
//! are not reducible; runs that take too many steps are skipped.
//!
//! Memory: every slot has a layout, is written in full at the start, and is
//! read and written by fields. Addresses never mix with other values, as they
//! differ between the interpreter and the machine.
use super::load::{CLOBBER1, CLOBBER8, CLOBBER_F, CLOBBER_MIX};
use super::{BINS, CMPS, INTS, TYPES};
use pon_ir::*;
use pon_ssa::interp::mask;
use pon_ssa::{Args, Block, Edge, Func, Loc, Node, Op, Term, Value};

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ z >> 31
    }
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    pub fn one_in(&mut self, n: usize) -> bool { self.below(n) == 0 }
    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T { of[self.below(of.len())] }
}

fn float(r: &mut Rng) -> u64 {
    let v = match r.below(12) {
        0 => 0.0,
        1 => -0.0,
        2 => r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX, f64::MIN, f64::MIN_POSITIVE, 5e-324, 1e300, -1e-300]),
        3 => r.pick(&[127.5, 128.0, -128.5, -129.0, 255.9, 256.0, 32767.5, 65535.5, -32768.9, 65536.0, 2147483647.5, -2147483649.0, 4294967295.5, 4294967296.0]),
        4 => r.pick(&[9007199254740993.0, 9.223372036854775e18, 9223372036854775808.0, 18446744073709549568.0, 1.8446744073709552e19, -9.3e18]),
        5 => f64::from_bits(r.next()),
        6 => r.pick(&[0.5, -0.5, 1.5, 2.5, -2.5, 0.49999999999999994, 1e-9, 0.1]),
        7 | 8 => r.next() as i32 as f64 / 65536.0,
        _ => r.below(40) as f64 - 8.0,
    };
    v.to_bits()
}

pub fn value(r: &mut Rng, ty: Ty) -> u64 {
    if ty == Ty::F64 { return float(r); }
    let v = match r.below(10) {
        0 => 0,
        1 => 1,
        2 => !0,
        3 => 1 << (ty.bits() - 1),
        4 => (1u64 << (ty.bits() - 1)).wrapping_sub(1),
        5 => 1 << r.below(64),
        6 => r.next(),
        7 => (r.below(40) as u64).wrapping_neg(),
        _ => r.below(100) as u64,
    };
    mask(ty, v)
}

fn constant(r: &mut Rng, ty: Ty) -> u64 {
    if ty == Ty::F64 { return float(r); }
    let v = match r.below(8) {
        0 | 1 => return value(r, ty),
        2 => (1u64 << r.below(64)) - 1,
        3 => !((1u64 << r.below(64)) - 1),
        4 => (1u64 << r.below(20)) + 1,
        5 => r.pick(&[4095, 4096, 4097, 0xFFF000, 0x1000000, 0xFFFF, 0x10000, 0xFF00FF, 31, 32, 63, 64]),
        6 => (r.below(5000) as u64).wrapping_neg(),
        _ => r.below(12) as u64,
    };
    mask(ty, v)
}

/// `count` elements, `stride` bytes apart, with these fields.
#[derive(Clone)]
pub struct Layout { fields: Vec<(u32, Ty)>, stride: u32, count: u32, align: u32 }

fn layout(r: &mut Rng) -> Layout {
    let count = if r.one_in(3) { 1 } else if r.one_in(12) { r.pick(&[1000, 3000, 20_000]) } else { 1 + r.below(20) as u32 };
    if r.one_in(4) { return Layout { fields: vec![(0, Ty::U8)], stride: 1, count: count * r.pick(&[1, 7, 13]), align: r.pick(&[1, 1, 8]) }; }
    let mut fields = vec![];
    let mut at = 0u32;
    for _ in 0..r.pick(&[1, 1, 2, 3, 7]) {
        let ty = if r.one_in(3) { Ty::F64 } else { r.pick(&TYPES) };
        at = at.next_multiple_of(ty.size());
        fields.push((at, ty));
        at += ty.size();
    }
    let align = fields.iter().map(|f| f.1.size()).max().unwrap();
    let stride = at.next_multiple_of(align);
    // A few of these have to fit on the stack of a test.
    Layout { fields, stride, count: count.min(60_000 / stride), align: if r.one_in(6) { 16 } else { align } }
}

/// `refs` are layouts of what the parameters after `params` point to.
#[derive(Clone)]
pub struct Signature { pub sym: u32, pub params: Vec<Ty>, pub refs: Vec<usize>, pub ret: Ty }

/// The strings of every function.
const STRS: [&str; 5] = ["a", "100% ", "\n", "panic \"text\"", ""];

struct Gen<'a> {
    r: &'a mut Rng,
    f: Func,
    sigs: &'a [Signature],
    layouts: &'a [Layout],
    /// Address and layout of the memory in reach. Slots are named by their
    /// first address, but often get a new one.
    memory: Vec<(Value, usize)>,
    /// Values usable here.
    scope: Vec<Value>,
    /// Prefer F64.
    floaty: bool,
    cur: usize,
    trappy: bool,
    calls: bool,
    /// Prefer old operands over new ones, which keeps many values alive.
    pressure: bool,
    line: u32,
}

impl Gen<'_> {
    fn push(&mut self, op: Op, ty: Ty) -> Value {
        // A promise, which is gone before code is made.
        if let Op::Cast(a) = op && ty == Ty::Usize && self.f.ty(a) == ty { return a }
        self.f.nodes.push(Node { op, ty });
        let v = Value(self.f.nodes.len() as u32 - 1);
        self.f.blocks[self.cur].nodes.push(v);
        if ty != Ty::Unit { self.scope.push(v); }
        v
    }
    /// For addresses and other values that must not be used freely.
    fn hidden(&mut self, op: Op, ty: Ty) -> Value {
        let v = self.push(op, ty);
        if ty != Ty::Unit { self.scope.pop(); }
        v
    }
    fn effect(&mut self, op: Op) { self.push(op, Ty::Unit); }
    fn address(&mut self, op: BinOp, a: Value, b: Value) -> Value {
        let loc = self.loc();
        self.hidden(Op::Bin { op, a, b, trap: false, loc }, Ty::Usize)
    }
    fn number(&mut self, ty: Ty, c: i64) -> Value { self.hidden(Op::Const(mask(ty, c as u64)), ty) }
    fn call_c(&mut self, f: CFn, args: &[Value]) -> Value {
        let start = self.f.pool.len() as u32;
        self.f.pool.extend(args);
        let op = Op::CallC { f, args: Args { start, len: args.len() as u32 } };
        // Addresses, and a number of which only the sign counts.
        if f.is_pure() { self.push(op, f.sig().1) } else { self.hidden(op, f.sig().1) }
    }
    fn any(&mut self) -> Ty { if self.floaty && self.r.one_in(2) || self.r.one_in(11) { Ty::F64 } else { self.r.pick(&TYPES) } }

    // ------------------------------------------------------------ Memory

    fn base(&mut self) -> (Value, usize) {
        let i = self.r.below(self.memory.len());
        let (v, l) = self.memory[i];
        match self.f.node(v).op { Op::SlotAddr(s) if self.r.one_in(2) => (self.hidden(Op::SlotAddr(s), Ty::Usize), l), _ => (v, l) }
    }
    /// An index below `count`, by a mask, a remainder or a check.
    fn index(&mut self, count: u32) -> Value {
        let ty = if count <= 100 { self.r.pick(&INTS) } else { self.r.pick(&[Ty::U32, Ty::I32, Ty::Usize, Ty::I64]) };
        let a = self.operand(ty, 1);
        let loc = self.loc();
        // With a check that may fail, a little too large.
        let check = self.trappy && self.r.one_in(3);
        let top = if check { count.next_power_of_two() } else { (count + 1).next_power_of_two() / 2 };
        // Or with anything above the bits that a narrow type keeps.
        let via = self.r.pick(&INTS);
        let narrow = via.bits() < ty.bits() && count <= 100 && self.r.one_in(3);
        let m = self.number(ty, if narrow { -1 << via.bits() } else { 0 } | (top as i64 - 1));
        let mut i = self.push(Op::Bin { op: BinOp::And, a, b: m, trap: false, loc }, ty);
        if narrow { i = self.push(Op::Cast(i), via); }
        if narrow || ty != Ty::Usize { i = self.push(Op::Cast(i), Ty::Usize); }
        if check || self.r.one_in(6) {
            let len = if self.r.one_in(3) { self.operand(Ty::Usize, 0) } else { self.number(Ty::Usize, count as i64) };
            let c = self.number(Ty::Usize, count as i64);
            let loc = self.loc();
            // With a length from elsewhere the index has to be checked again.
            if len != c && (check || self.trappy) { self.effect(Op::Bounds { index: i, len, loc }); }
            if check { let loc = self.loc(); self.effect(Op::Bounds { index: i, len: c, loc }); }
        }
        i
    }
    /// The address of an element, and an offset still to be added.
    fn element(&mut self, base: Value, l: usize) -> (Value, i32) {
        let Layout { stride, count, .. } = self.layouts[l];
        if count == 1 { return (base, 0); }
        if self.r.one_in(3) {
            let off = self.r.below(count as usize) as i32 * stride as i32;
            return match self.r.below(3) {
                0 => { let c = self.number(Ty::Usize, off as i64); (self.address(BinOp::Add, base, c), 0) }
                1 => { let c = self.number(Ty::Usize, 40 - off as i64); (self.address(BinOp::Sub, base, c), 40) }
                _ => (base, off),
            };
        }
        let mut i = self.index(count);
        let mut more = 0;
        if self.r.one_in(4) {
            // base + (i + 1) * stride - stride
            let one = self.number(Ty::Usize, 1);
            i = self.address(BinOp::Add, i, one);
            more = -(stride as i32);
        }
        let by = if stride == 1 { i } else if stride.is_power_of_two() && !self.r.one_in(4) {
            let c = self.number(Ty::U64, stride.ilog2() as i64);
            self.address(BinOp::Shl, i, c)
        } else {
            let c = self.number(Ty::Usize, stride as i64);
            self.address(BinOp::Mul, i, c)
        };
        let at = if self.r.one_in(3) { self.address(BinOp::Add, by, base) } else { self.address(BinOp::Add, base, by) };
        if self.r.one_in(6) { let c = self.number(Ty::Usize, more as i64); return (self.address(BinOp::Add, at, c), 0); }
        (at, more)
    }
    fn field(&mut self, l: usize) -> (i32, Ty) { let f = &self.layouts[l].fields; let (o, t) = f[self.r.below(f.len())]; (o as i32, t) }

    fn read(&mut self) {
        let (base, l) = self.base();
        let (at, more) = self.element(base, l);
        for _ in 0..self.r.pick(&[1, 1, 2, 3]) {
            let (off, ty) = self.field(l);
            let mut v = self.push(Op::Load { addr: at, off: off + more }, ty);
            if ty != Ty::Bool && ty != Ty::F64 && self.r.one_in(3) { let to = self.r.pick(&INTS); v = self.push(Op::Cast(v), to); }
            if self.r.one_in(4) { let t = self.f.ty(v); if t.is_int() { let a = self.operand(t, 0); let loc = self.loc(); self.push(Op::Bin { op: BinOp::Add, a, b: v, trap: false, loc }, t); } }
        }
    }
    fn write(&mut self) {
        let (base, l) = self.base();
        let (at, more) = self.element(base, l);
        for _ in 0..self.r.pick(&[1, 1, 2, 4]) {
            let (off, ty) = self.field(l);
            let a = if self.r.one_in(4) { self.number(ty, 0) } else { self.operand(ty, 2) };
            self.effect(Op::Store { addr: at, off: off + more, a });
        }
    }
    /// Copies elements or everything between places of one layout.
    fn copy(&mut self) {
        let (a, l) = self.base();
        let same: Vec<Value> = self.memory.iter().filter(|m| m.1 == l).map(|m| m.0).collect();
        let b = self.r.pick(&same);
        let Layout { stride, count, align, ref fields } = self.layouts[l];
        let bytes = fields.len() == 1 && stride == 1;
        let align = fields.iter().map(|f| f.1.size()).max().unwrap().min(align);
        if self.r.one_in(2) || count > 1000 && a == b {
            let ((x, i), (y, j)) = (self.element(a, l), self.element(b, l));
            let (x, y) = if (i, j) == (0, 0) { (x, y) } else {
                let (i, j) = (self.number(Ty::Usize, i as i64), self.number(Ty::Usize, j as i64));
                (self.address(BinOp::Add, x, i), self.address(BinOp::Add, y, j))
            };
            self.effect(Op::Copy { to: x, from: y, size: stride, align });
            return;
        }
        let size = if bytes { self.r.below(count as usize + 1) as u32 } else { stride * count };
        if self.r.one_in(4) {
            let n = self.number(Ty::Usize, size as i64);
            let f = if a == b || self.f.node(a).op == self.f.node(b).op { CFn::Memmove } else { self.r.pick(&[CFn::Memcpy, CFn::Memmove]) };
            self.call_c(f, &[a, b, n]);
        } else {
            self.effect(Op::Copy { to: a, from: b, size, align });
        }
    }
    /// Strings, bytes and the heap.
    fn odd_memory(&mut self) {
        let n = self.r.below(STRS.len() - 1);
        let text = self.hidden(Op::StrAddr(n as u32), Ty::Usize);
        let size = self.r.below(STRS[n].len() + 1) as i64;
        let len = self.number(Ty::Usize, size);
        match self.r.below(6) {
            0 => self.effect(Op::PrintBytes { addr: text, len }),
            1 => { self.format(); }
            2 => {
                let i = self.index(STRS[n].len() as u32);
                let at = self.address(BinOp::Add, text, i);
                self.push(Op::Load { addr: at, off: 0 }, Ty::U8);
            }
            3 => {
                let other = self.hidden(Op::StrAddr(3), Ty::Usize);
                let o = self.call_c(CFn::Memcmp, &[text, other, len]);
                let (zero, op) = (self.number(Ty::I32, 0), self.r.pick(&CMPS));
                self.push(Op::Cmp { op, a: o, b: zero }, Ty::Bool);
            }
            _ => {
                let k = self.number(Ty::Usize, 64);
                let mut at = if self.r.one_in(2) { self.call_c(CFn::Malloc, &[k]) } else { let one = self.number(Ty::Usize, 1); self.call_c(CFn::Calloc, &[one, k]) };
                let c = self.number(Ty::I32, 0x61);
                self.call_c(CFn::Memset, &[at, c, k]);
                self.effect(Op::Copy { to: at, from: text, size: size as u32, align: 1 });
                let (off, a) = (self.r.below(6) as i32 * 8 + 8, self.operand(Ty::F64, 1));
                self.effect(Op::Store { addr: at, off, a });
                if self.r.one_in(2) { let k = self.number(Ty::Usize, 96); at = self.call_c(CFn::Realloc, &[at, k]); }
                let eight = self.number(Ty::Usize, size.min(8));
                self.effect(Op::PrintBytes { addr: at, len: eight });
                self.push(Op::Load { addr: at, off }, Ty::F64);
                self.call_c(CFn::Free, &[at]);
            }
        }
    }
    /// Writes a value to a buffer that is just big enough, uses the text, and
    /// returns where it is.
    fn format(&mut self) -> (Value, Value) {
        let fixed = self.r.one_in(5).then(|| self.r.pick(&[0, 1, 2, 6, 30]));
        self.f.slots.push(Slot { size: FORMAT_ROOM + fixed.unwrap_or(0), align: 1 });
        let buf = self.hidden(Op::SlotAddr(SlotId(self.f.slots.len() as u32 - 1)), Ty::Usize);
        let ty = if fixed.is_some() { Ty::F64 } else { self.any() };
        let a = self.operand(ty, 1);
        let debug = self.r.one_in(2);
        let len = self.push(match fixed { Some(digits) => Op::FormatFixed { a, digits, buf }, None => Op::Format { a, debug, buf } }, Ty::Usize);
        match self.r.below(4) {
            0 => { self.push(Op::Load { addr: buf, off: 0 }, Ty::U8); }
            1 => { let two = self.number(Ty::I32, 2); self.call_c(CFn::Write, &[two, buf, len]); }
            _ => self.effect(Op::PrintBytes { addr: buf, len }),
        }
        (buf, len)
    }
    /// Writes all of every slot.
    fn fill(&mut self) {
        for i in 0..self.memory.len() {
            let (at, l) = self.memory[i];
            if !matches!(self.f.node(at).op, Op::SlotAddr(_)) { continue; }
            let Layout { stride, count, ref fields, .. } = self.layouts[l];
            if count * fields.len() as u32 > 12 {
                let (c, n) = (self.r.below(2) as i64, self.number(Ty::Usize, (stride * count) as i64));
                let c = self.number(Ty::I32, c);
                self.call_c(CFn::Memset, &[at, c, n]);
                continue;
            }
            for k in 0..count {
                for (off, ty) in self.layouts[l].fields.clone() {
                    let a = self.operand(ty, 0);
                    self.effect(Op::Store { addr: at, off: (k * stride + off) as i32, a });
                }
            }
        }
    }

    // ------------------------------------------------------------ Expressions

    fn loc(&mut self) -> Loc {
        self.line += 1;
        let func = if !self.sigs.is_empty() && self.r.one_in(4) { SymId(self.sigs[self.r.below(self.sigs.len())].sym) } else { self.f.sym };
        Loc { func, pos: Pos { line: self.line, col: self.line * 7 % 90 + 1 } }
    }
    /// A value of the type from the scope, if there is one.
    fn old(&mut self, ty: Ty) -> Option<Value> {
        let n = self.scope.len();
        for _ in 0..12 {
            if n == 0 { break; }
            let i = if self.pressure || self.r.one_in(3) { self.r.below(n) } else { n - 1 - self.r.below(n.min(6)) };
            if self.f.ty(self.scope[i]) == ty { return Some(self.scope[i]); }
        }
        None
    }
    fn operand(&mut self, ty: Ty, depth: usize) -> Value {
        if self.r.one_in(6) { let c = constant(self.r, ty); return self.push(Op::Const(c), ty); }
        if (depth == 0 || !self.r.one_in(3)) && let Some(v) = self.old(ty) { return v; }
        if depth == 0 { let c = constant(self.r, ty); return self.push(Op::Const(c), ty); }
        self.expr(ty, depth - 1)
    }
    fn amount(&mut self, bits: u32, depth: usize) -> Value {
        if !self.r.one_in(3) { let c = self.r.below(bits as usize) as u64; return self.push(Op::Const(c), Ty::U64); }
        if self.r.one_in(2) {
            let ty = self.r.pick(&INTS);
            let a = self.operand(ty, depth);
            let m = self.push(Op::Const(bits as u64 - 1), ty);
            let loc = self.loc();
            let v = self.push(Op::Bin { op: BinOp::And, a, b: m, trap: false, loc }, ty);
            return if ty == Ty::U64 { v } else { self.push(Op::Cast(v), Ty::U64) };
        }
        self.operand(Ty::U64, depth)
    }
    fn expr(&mut self, ty: Ty, d: usize) -> Value {
        let trap = self.trappy && self.r.one_in(2);
        if ty == Ty::F64 { return self.float_expr(d); }
        if ty == Ty::Bool {
            return match self.r.below(9) {
                0..5 => {
                    let t = if self.r.one_in(12) { Ty::Bool } else { match self.any() { Ty::Bool => Ty::I32, t => t } };
                    let a = self.operand(t, d);
                    let b = if self.r.one_in(3) { let c = if self.r.one_in(2) { 0 } else { constant(self.r, t) }; self.push(Op::Const(c), t) } else { self.operand(t, d) };
                    let op = self.r.pick(&CMPS);
                    self.push(Op::Cmp { op, a, b }, ty)
                }
                5 | 6 => {
                    let (a, b, loc) = (self.operand(ty, d), self.operand(ty, d), self.loc());
                    let op = self.r.pick(&[BinOp::And, BinOp::Or, BinOp::Xor]);
                    self.push(Op::Bin { op, a, b, trap, loc }, ty)
                }
                7 => { let a = self.operand(ty, d); let op = if self.r.one_in(4) { Op::Cast(a) } else { Op::Not(a) }; self.push(op, ty) }
                _ => { let (cond, a, b) = (self.operand(Ty::Bool, d), self.operand(ty, d), self.operand(ty, d)); self.push(Op::Select { cond, a, b }, ty) }
            };
        }
        let bits = ty.bits();
        match self.r.below(20) {
            0..9 => {
                let op = self.r.pick(&BINS);
                let trap = if matches!(op, BinOp::Div | BinOp::Rem) { !self.r.one_in(4) } else { trap };
                let a = self.operand(ty, d);
                let b = if matches!(op, BinOp::Shl | BinOp::Shr) { self.amount(bits, d) } else { self.operand(ty, d) };
                // Divisions by zero end the run, so make them rare.
                if matches!(op, BinOp::Div | BinOp::Rem) && !self.trappy { return self.division(ty, a, b, op == BinOp::Div); }
                let loc = self.loc();
                self.push(Op::Bin { op, a, b, trap, loc }, ty)
            }
            9 if bits == 64 && self.r.one_in(3) => {
                // Which bits a NaN has is not fixed, so there is none here.
                let (a, one) = (self.operand(Ty::F64, d), self.push(Op::Const(1f64.to_bits()), Ty::F64));
                let cond = self.push(Op::Cmp { op: CmpOp::Eq, a, b: a }, Ty::Bool);
                let a = self.push(Op::Select { cond, a, b: one }, Ty::F64);
                self.push(Op::Bits(a), ty)
            }
            9 => { let a = self.operand(ty, d); self.push(Op::Not(a), ty) }
            10 if ty.is_signed() => { let (a, loc) = (self.operand(ty, d), self.loc()); self.push(Op::Neg { a, trap, loc }, ty) }
            10..13 => { let t = self.any(); let a = self.operand(t, d); self.push(Op::Cast(a), ty) }
            13..16 => { let (cond, a, b) = (self.operand(Ty::Bool, d), self.operand(ty, d), self.operand(ty, d)); self.push(Op::Select { cond, a, b }, ty) }
            16 if ty.bits() >= 32 => { let (a, b) = (self.operand(ty, d), self.operand(ty, d)); self.push(Op::MulHi { a, b }, ty) }
            17 => { let (a, b) = (self.operand(ty, d), self.operand(ty, d)); let div = self.r.one_in(2); self.division(ty, a, b, div) }
            _ => { let c = constant(self.r, ty); self.push(Op::Const(c), ty) }
        }
    }
    fn float_expr(&mut self, d: usize) -> Value {
        let ty = Ty::F64;
        match self.r.below(24) {
            0..12 => {
                let op = if self.r.one_in(20) { BinOp::Rem } else { self.r.pick(&[BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Mul, BinOp::Div]) };
                let (a, b, loc) = (self.operand(ty, d), self.operand(ty, d), self.loc());
                self.push(Op::Bin { op, a, b, trap: false, loc }, ty)
            }
            12 | 13 => { let (a, loc) = (self.operand(ty, d), self.loc()); self.push(Op::Neg { a, trap: false, loc }, ty) }
            14..17 => {
                let op = self.r.pick(&[FloatOp::Sqrt, FloatOp::Abs, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round]);
                let a = self.operand(ty, d);
                self.push(Op::Float { op, a }, ty)
            }
            17 if self.r.one_in(2) => { let t = self.r.pick(&[Ty::I64, Ty::U64, Ty::Usize]); let a = self.operand(t, d); self.push(Op::Bits(a), ty) }
            17..20 => { let t = if self.r.one_in(12) { ty } else { self.r.pick(&INTS) }; let a = self.operand(t, d); self.push(Op::Cast(a), ty) }
            20 | 21 => { let (cond, a, b) = (self.operand(Ty::Bool, d), self.operand(ty, d), self.operand(ty, d)); self.push(Op::Select { cond, a, b }, ty) }
            22 if self.calls => {
                let f = self.r.pick(&CFn::ALL[..9]);
                let args: Vec<Value> = f.sig().0.iter().map(|_| self.operand(ty, d)).collect();
                self.call_c(f, &args)
            }
            _ => { let c = constant(self.r, ty); self.push(Op::Const(c), ty) }
        }
    }
    /// A division that cannot trap, by a constant or by (b >> 1) | 1.
    fn division(&mut self, ty: Ty, a: Value, b: Value, div: bool) -> Value {
        let b = if self.r.one_in(2) {
            let c = mask(ty, self.r.pick(&[1u64, 2, 3, 7, 8, 10, 1000, 1 << 30, (-3i64) as u64, (-8i64) as u64])).max(1);
            self.push(Op::Const(c), ty)
        } else {
            // Not negative after the shift, so not zero with the last bit set.
            let one = self.push(Op::Const(1), match ty.bits() { 8 => Ty::U8, 16 => Ty::U16, 32 => Ty::U32, _ => Ty::U64 });
            let t = self.f.ty(one);
            let u = self.push(Op::Cast(b), t);
            let by = self.push(Op::Const(1), Ty::U64);
            let loc = self.loc();
            let s = self.push(Op::Bin { op: BinOp::Shr, a: u, b: by, trap: false, loc }, t);
            let o = self.push(Op::Bin { op: BinOp::Or, a: s, b: one, trap: false, loc }, t);
            self.push(Op::Cast(o), ty)
        };
        self.push(if div { Op::DivUnchecked { a, b } } else { Op::RemUnchecked { a, b } }, ty)
    }

    fn statement(&mut self) {
        let (calls, memory) = (if self.calls { 4 } else { 0 }, if self.memory.is_empty() { 0 } else { 8 });
        match self.r.below(9 + calls + memory) + if self.calls { 0 } else { 4 } {
            0 | 1 if self.calls => self.call(),
            2 if self.calls => for _ in 0..self.r.pick(&[1, 1, 2, 3, 4, 14]) {
                if self.r.one_in(2) {
                    let s = self.r.below(self.f.strs.len()) as u32;
                    self.effect(Op::PrintStr(s));
                } else {
                    let t = self.any();
                    let a = self.operand(t, 1);
                    let digits = self.r.pick(&[0, 1, 2, 6, 9, 20]);
                    let fixed = t == Ty::F64 && !self.r.one_in(3);
                    self.effect(if fixed { Op::PrintFixed { a, digits } } else { Op::PrintVal(a) });
                }
            },
            3 if self.calls => self.odd_memory(),
            13..16 => self.read(),
            16..20 => self.write(),
            20 => self.copy(),
            _ => { let t = if self.r.one_in(4) { Ty::Bool } else { self.any() }; let d = self.r.below(4); self.expr(t, d); }
        }
    }

    fn call(&mut self) {
        let of = |sym, params: Vec<Ty>, ret| Signature { sym, params, refs: vec![], ret };
        let sig = match self.r.below(6) {
            0..3 if !self.sigs.is_empty() => { let i = self.r.below(self.sigs.len()); self.sigs[i].clone() }
            3 => of(CLOBBER8, vec![Ty::U64; 8], Ty::U64),
            4 => of(CLOBBER_MIX, [Ty::F64, Ty::I64].repeat(8), Ty::F64),
            5 => of(CLOBBER_F, vec![Ty::F64], Ty::F64),
            _ => of(CLOBBER1, vec![Ty::U64], Ty::U64),
        };
        let mut args: Vec<Value> = sig.params.iter().map(|&t| self.operand(t, 1)).collect();
        for l in sig.refs {
            let fits: Vec<Value> = self.memory.iter().filter(|m| m.1 == l).map(|m| m.0).collect();
            if fits.is_empty() { return; }
            args.push(self.r.pick(&fits));
        }
        // Now and then through its address.
        let through = args.len() < 8 && self.r.one_in(4);
        if through {
            let mut at = self.hidden(Op::FnAddr(SymId(sig.sym)), Ty::Usize);
            if self.r.one_in(2) {
                // This adds 0: a square is 0 or 1 modulo 4.
                let x = self.operand(Ty::Usize, 1);
                let loc = self.loc();
                let x = self.push(Op::Bin { op: BinOp::Mul, a: x, b: x, trap: false, loc }, Ty::Usize);
                let two = self.push(Op::Const(2), Ty::Usize);
                let off = self.push(Op::Bin { op: BinOp::And, a: x, b: two, trap: false, loc }, Ty::Usize);
                at = self.hidden(Op::Bin { op: BinOp::Add, a: at, b: off, trap: false, loc }, Ty::Usize);
            }
            args.push(at);
        }
        let start = self.f.pool.len() as u32;
        self.f.pool.extend(&args);
        if through { self.push(Op::CallAt { args: Args { start, len: args.len() as u32 } }, sig.ret); return }
        self.push(Op::Call { caller: pon_ssa::Loc { func: pon_ir::SymId(0), pos: Default::default() }, callee: SymId(sig.sym), args: Args { start, len: args.len() as u32 } }, sig.ret);
    }
}

/// A graph as lists of successors, in reverse postorder and all reachable.
fn graph(r: &mut Rng, n: usize) -> Vec<Vec<usize>> {
    let straight = r.one_in(3);
    let succ: Vec<Vec<usize>> = (0..n).map(|b| {
        let to = |r: &mut Rng| {
            // Mostly forward and near; sometimes back, never to the entry.
            if b + 1 < n && !r.one_in(if straight { 50 } else { 5 }) { let far = r.pick(&[2, 2, 2, 8]); b + 1 + r.below((n - b - 1).min(far)) }
            else { 1 + r.below(b.max(1).min(n - 1)) }
        };
        if b + 1 == n || n == 1 { return vec![]; }
        match r.below(12) { 0 => vec![], 1..5 => vec![to(r)], _ => vec![to(r), to(r)] }
    }).collect();
    let (mut post, mut seen) = (vec![], vec![false; n]);
    let mut stack = vec![(0usize, 0usize)];
    seen[0] = true;
    while let Some(&mut (b, ref mut k)) = stack.last_mut() {
        if let Some(&s) = succ[b].get(*k) { *k += 1; if !std::mem::replace(&mut seen[s], true) { stack.push((s, 0)); } }
        else { post.push(b); stack.pop(); }
    }
    post.reverse();
    let place = |b: usize| post.iter().position(|&x| x == b).unwrap();
    post.iter().map(|&b| succ[b].iter().map(|&s| place(s)).collect()).collect()
}

fn dominators(succ: &[Vec<usize>]) -> Vec<usize> {
    let mut idom = vec![usize::MAX; succ.len()];
    idom[0] = 0;
    loop {
        let old = idom.clone();
        for b in 1..succ.len() {
            let mut new = usize::MAX;
            for p in (0..succ.len()).filter(|&p| succ[p].contains(&b) && idom[p] != usize::MAX) {
                if new == usize::MAX { new = p; continue; }
                let (mut x, mut y) = (p, new);
                while x != y { if x > y { x = idom[x] } else { y = idom[y] } }
                new = x;
            }
            idom[b] = new;
        }
        if old == idom { return idom; }
    }
}

pub fn function(r: &mut Rng, sym: u32, sigs: &[Signature], layouts: &[Layout], refs: Vec<usize>) -> (Func, Signature) {
    let all = |r: &mut Rng, floaty: bool| if r.one_in(if floaty { 2 } else { 8 }) { Ty::F64 } else { r.pick(&TYPES) };
    let floaty = r.one_in(3);
    let mut params: Vec<Ty> = vec![];
    for _ in 0..r.pick(&[0, 1, 2, 3, 4, 6, 8, 12]) {
        let ty = all(r, floaty);
        // As many as there are registers.
        if params.iter().filter(|&&t| (t == Ty::F64) == (ty == Ty::F64)).count() + refs.len() < 8 { params.push(ty); }
    }
    let ret = if r.one_in(8) { Ty::Unit } else { all(r, floaty) };
    let size = r.pick(&[1, 2, 4, 8, 14]);
    let succ = graph(r, size);
    let idom = dominators(&succ);
    let pressure = r.one_in(3);
    let (many, width) = (r.one_in(5), r.pick(&[2, 5, 12]));
    let mut g = Gen {
        f: Func { raw_access: false, sym: SymId(sym), ret, nodes: vec![], pool: vec![], blocks: vec![], slots: vec![], promises: vec![], mixes: false, strs: STRS.map(String::from).to_vec(), tables: vec![] },
        sigs, layouts, memory: vec![], scope: vec![], cur: 0, trappy: r.one_in(3), calls: !r.one_in(3), pressure, floaty, line: 0, r,
    };
    for b in 0..succ.len() {
        let tys: Vec<Ty> = if b == 0 { [&params[..], &vec![Ty::Usize; refs.len()]].concat() } else { (0..g.r.below(if many { 24 } else { 4 })).map(|_| g.any()).collect() };
        let params = tys.iter().map(|&ty| { g.f.nodes.push(Node { op: Op::Param, ty }); Value(g.f.nodes.len() as u32 - 1) }).collect();
        g.f.blocks.push(Block { params, nodes: vec![], term: Term::Unreachable, loop_depth: 0 });
    }
    // The parameters after those of the signature are addresses.
    let addresses = g.f.blocks[0].params[params.len()..].to_vec();
    g.memory.extend(addresses.iter().copied().zip(refs.iter().copied()));
    // Everything visible at the end of each block.
    let mut visible: Vec<Vec<Value>> = vec![];
    for b in 0..succ.len() {
        g.cur = b;
        g.scope = if b == 0 { vec![] } else { visible[idom[b]].clone() };
        let own = g.f.blocks[b].params.clone();
        g.scope.extend(own.into_iter().filter(|p| !addresses.contains(p)));
        if b == 0 {
            if g.pressure { for _ in 0..if g.floaty { 60 } else { 30 } { let t = g.any(); g.expr(t, 0); } }
            if !g.r.one_in(3) {
                for _ in 0..1 + g.r.below(3) {
                    let l = g.r.below(layouts.len());
                    let Layout { stride, count, align, .. } = layouts[l];
                    // Sometimes one that nothing refers to.
                    if g.r.one_in(4) { g.f.slots.push(Slot { size: 1 << 30, align: 16 }); }
                    g.f.slots.push(Slot { size: stride * count, align });
                    let v = g.hidden(Op::SlotAddr(SlotId(g.f.slots.len() as u32 - 1)), Ty::Usize);
                    g.memory.push((v, l));
                }
                g.fill();
            }
        }
        for _ in 0..g.r.below(width + 1) { g.statement(); }
        // Where a list would grow: such blocks are compiled as cold ones.
        let mut from = (0..succ.len()).filter(|&p| succ[p].contains(&b));
        if g.calls && let (Some(p), None) = (from.next(), from.next()) && let [o] = succ[b][..] && succ[p].len() == 2 && succ[p].contains(&o) {
            let (none, size) = (g.number(Ty::Usize, 0), g.number(Ty::Usize, 40));
            let at = g.call_c(CFn::Realloc, &[none, size]);
            g.call_c(CFn::Free, &[at]);
        }
        let term = match succ[b][..] {
            [] => match g.r.below(10) {
                8 if g.calls => {
                    let ((addr, len), loc) = (g.format(), g.loc());
                    g.effect(Op::PanicBytes { addr, len, loc });
                    Term::Unreachable
                }
                9 if g.calls => { let code = g.operand(Ty::I32, 1); g.call_c(CFn::Exit, &[code]); Term::Unreachable }
                0 => { let msg = g.r.below(g.f.strs.len()) as u32; let loc = g.loc(); Term::Panic { msg, loc } }
                _ if ret == Ty::Unit => Term::Return(None),
                _ => Term::Return(Some(g.operand(ret, 2))),
            },
            [s] => Term::Jump(Edge { to: BlockId(s as u32), args: vec![] }),
            [s, t] => Term::Branch {
                cond: g.operand(Ty::Bool, 2),
                then: Edge { to: BlockId(s as u32), args: vec![] }, els: Edge { to: BlockId(t as u32), args: vec![] },
            },
            _ => unreachable!(),
        };
        // Arguments, often the target's own parameters in another order.
        let mut term = term;
        let fill = |g: &mut Gen, e: &mut Edge| {
            let to = g.f.blocks[e.to.0 as usize].params.clone();
            for &p in &to {
                let ty = g.f.ty(p);
                let own: Vec<Value> = to.iter().copied().filter(|&q| g.f.ty(q) == ty && g.scope.contains(&q)).collect();
                e.args.push(if !own.is_empty() && !g.r.one_in(3) { g.r.pick(&own) } else { g.operand(ty, 1) });
            }
        };
        match &mut term {
            Term::Jump(e) => fill(&mut g, e),
            Term::Branch { then, els, .. } => { fill(&mut g, then); fill(&mut g, els); }
            _ => {}
        }
        g.f.blocks[b].term = term;
        visible.push(g.scope.clone());
    }
    (g.f, Signature { sym, params, refs, ret })
}

/// Functions with `refs` can only be called by the others.
pub fn program(seed: u64) -> (Vec<Func>, Vec<Signature>) {
    let mut r = Rng(seed);
    let (mut funcs, mut sigs) = (vec![], vec![]);
    let layouts: Vec<Layout> = (0..3).map(|_| layout(&mut r)).collect();
    let n = 1 + r.below(3) as u32;
    for sym in 0..n {
        // The last one is always called from outside, so it takes no addresses.
        let refs = if sym + 1 < n && r.one_in(2) { (0..1 + r.below(2)).map(|_| r.below(3)).collect() } else { vec![] };
        let (f, s) = function(&mut r, sym, &sigs, &layouts, refs);
        funcs.push(f);
        sigs.push(s);
    }
    (funcs, sigs)
}
