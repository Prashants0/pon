//! Random IR programs. Every program terminates: loops have counters. Every
//! access to memory is valid, and nothing shows an address.
use super::Builder;
use super::load::{CLOBBER1, CLOBBER8, CLOBBER16};
use tovi_ir::*;
use tovi_ssa::interp::mask;
use std::rc::Rc;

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

pub const INTS: [Ty; 9] = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16];
pub const TYPES: [Ty; 11] =
    [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::Bool, Ty::F64];
/// The operations of F64.
pub const FLOATS: [BinOp; 5] = [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem];
pub const CMPS: [CmpOp; 6] = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
pub const BINS: [BinOp; 10] = [
    BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem,
    BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr,
];

pub fn value(r: &mut Rng, ty: Ty) -> u64 {
    if ty == Ty::F64 {
        let x = match r.below(10) {
            0 => 0.0,
            1 => 1.0,
            2 => r.pick(&[f64::NAN, f64::INFINITY, f64::MAX, f64::MIN_POSITIVE, 5e-324]),
            3 => f64::from_bits(r.next()),
            4 => 2f64.powi(r.below(70) as i32),
            5 | 6 => r.below(100) as f64,
            _ => r.below(1 << 20) as f64 / 1000.0,
        };
        return if r.one_in(3) { -x } else { x }.to_bits();
    }
    let v = match r.below(8) {
        0 => 0,
        1 => 1,
        2 => !0,
        3 => 1 << (ty.bits() - 1),
        4 => (1u64 << (ty.bits() - 1)).wrapping_sub(1),
        5 => 1 << r.below(64),
        6 => r.next(),
        _ => r.below(100) as u64,
    };
    mask(ty, v)
}

/// An array of structs: the offsets and types of the fields, the size of one
/// element, the alignment and the number of elements.
#[derive(PartialEq)]
pub struct Layout { fields: Vec<(u32, Ty)>, stride: u32, align: u32, count: u32 }

fn layout(r: &mut Rng) -> Rc<Layout> {
    let (mut at, mut align) = (0u32, 1);
    let mut fields = vec![];
    for _ in 0..r.pick(&[1, 1, 1, 2, 3, 6]) {
        let ty = r.pick(&TYPES);
        at = at.next_multiple_of(ty.size());
        fields.push((at, ty));
        at += ty.size();
        align = align.max(ty.size());
    }
    // Sometimes a hole before the last field, too wide for the short forms.
    if r.one_in(6) {
        fields.last_mut().unwrap().0 += 4096 * align;
        at += 4096 * align;
    }
    let stride = at.next_multiple_of(align);
    let count = match r.below(12) {
        0 => 1 + r.below(100_000 / stride as usize) as u32,
        1 => 16,
        _ => 1 + r.below(5) as u32,
    };
    Rc::new(Layout { fields, stride, align, count })
}

/// `refs`: for each parameter that is the address of an array, its layout.
pub struct Signature { pub params: Vec<Ty>, pub refs: Vec<Option<Rc<Layout>>>, pub ret: Ty }

#[derive(Clone, Copy)]
enum Base { Slot(SlotId), Local(Local) }
/// An array with all fields written.
type Object = (Base, Rc<Layout>);

struct Gen<'a> {
    r: &'a mut Rng,
    b: Builder,
    sigs: &'a [Signature],
    /// Locals that are set at this point.
    scope: Vec<Local>,
    /// Memory that may be used at this point.
    objects: Vec<Object>,
    /// Loop counters, which statements must leave alone.
    frozen: Vec<Local>,
    /// Values of the current block, for reuse much later.
    values: Vec<(Ty, Value)>,
    /// (continue, break) targets.
    loops: Vec<(Option<BlockId>, BlockId)>,
    budget: usize,
    trappy: bool,
    calls: bool,
    pressure: bool,
    pending: Option<BlockId>,
}

pub fn function(r: &mut Rng, sym: u32, sigs: &[Signature]) -> (IrFn, Signature) {
    let (mut params, mut refs) = (vec![], vec![]);
    let mut left = [8, 8];
    for _ in 0..r.pick(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16]) {
        let object = r.one_in(12).then(|| layout(r));
        let ty = if object.is_some() { Ty::Usize } else { r.pick(&TYPES) };
        let left = &mut left[(ty == Ty::F64) as usize];
        if *left > 0 {
            *left -= 1;
            params.push(ty);
            refs.push(object);
        }
    }
    let ret = if r.one_in(8) { Ty::Unit } else { r.pick(&TYPES) };
    let b = Builder::new(sym, &params, ret);
    let budget = [5, 15, 40, 90][r.below(4)];
    let trappy = r.one_in(4);
    let calls = !r.one_in(3);
    let pressure = r.one_in(2);
    let mut g = Gen {
        scope: (0..params.len()).filter(|&p| refs[p].is_none()).map(|p| Local(p as u32)).collect(),
        objects: refs.iter().enumerate().filter_map(|(p, l)| Some((Base::Local(Local(p as u32)), l.clone()?))).collect(),
        r, b, sigs, frozen: vec![], values: vec![], loops: vec![], budget, trappy, calls, pressure, pending: None,
    };
    if g.r.one_in(4) {
        // A base case to return from at once.
        let cond = g.expr(Ty::Bool, 2);
        let (out, on) = (g.b.block(), g.b.block());
        if g.r.one_in(2) { g.b.branch(cond, out, on) } else { g.b.branch(cond, on, out) }
        for b in if g.r.one_in(2) { [out, on] } else { [on, out] } {
            g.begin(b);
            if b == out {
                // Only parameters are set here.
                let arrays = refs.iter().flatten().count();
                let (scope, objects) = (g.scope.split_off(params.len() - arrays), g.objects.split_off(arrays));
                let v = (ret != Ty::Unit).then(|| g.expr(ret, 1));
                g.scope.extend(scope);
                g.objects.extend(objects);
                g.b.end(Term::Return(v));
            } else {
                g.statement(2);
                if g.b.ended() {
                    continue;
                }
                // The rest follows in a new block, after both.
                let rest = g.b.block();
                g.b.end(Term::Jump(rest));
                g.pending = Some(rest);
            }
        }
        match g.pending.take() {
            Some(rest) => g.begin(rest),
            None => return (g.b.finish(), Signature { params, refs, ret }),
        }
    }
    if g.r.one_in(3) {
        // Many locals, all live to the end.
        for _ in 0..g.r.below(40) {
            g.declare();
        }
    }
    g.statements(3);
    if !g.b.ended() {
        g.finish_with_everything(ret);
    }
    // Unusual block orders take a different path in the code generator.
    if g.r.one_in(6) {
        let r = &mut *g.r;
        g.b.shuffle(|n| r.below(n));
    } else if g.r.one_in(3) {
        // Small changes often leave an order that is odd but still regular.
        for _ in 0..1 + g.r.below(6) {
            let r = &mut *g.r;
            g.b.swap_neighbours(|n| r.below(n));
        }
    }
    (g.b.finish(), Signature { params, refs, ret })
}

impl Gen<'_> {
    fn begin(&mut self, b: BlockId) {
        self.b.begin(b);
        self.values.clear();
    }
    fn keep(&mut self, ty: Ty, v: Value) -> Value {
        self.values.push((ty, v));
        v
    }
    fn ty(&self, l: Local) -> Ty { self.b.f.locals[l.0 as usize] }

    fn declare(&mut self) {
        let ty = self.r.pick(&TYPES);
        let v = self.expr(ty, 2);
        let l = self.b.local(ty);
        self.b.set(l, v);
        self.scope.push(l);
    }

    // ------------------------------------------------------------ Memory

    fn usize(&mut self, v: u32) -> Value { self.b.konst(Ty::Usize, v as i64) }

    fn address(&mut self, base: Base) -> Value {
        match base {
            Base::Slot(s) => self.b.push(Inst::SlotAddr(s)),
            Base::Local(l) => self.b.get(l),
        }
    }

    /// Makes an array, in the frame or on the heap, and writes all of it.
    fn object(&mut self, l: Rc<Layout>) -> Object {
        let size = l.stride * l.count;
        let base = if self.r.one_in(6) {
            let zeroed = self.r.one_in(2);
            let (n, one) = (self.usize(l.count), self.usize(l.stride));
            let p = if zeroed {
                self.b.push(Inst::CallC { f: CFn::Calloc, args: vec![n, one] })
            } else {
                let n = self.usize(size);
                self.b.push(Inst::CallC { f: CFn::Malloc, args: vec![n] })
            };
            let local = self.b.local(Ty::Usize);
            self.b.set(local, p);
            if zeroed {
                return (Base::Local(local), l);
            }
            Base::Local(local)
        } else {
            let align = l.align.max(self.r.pick(&[1, 1, 16]));
            Base::Slot(self.b.slot(size, align))
        };
        let same = self.objects.iter().find(|o| o.1 == l).cloned();
        if let Some(from) = same && self.r.one_in(2) {
            let (to, from) = (self.address(base), self.address(from.0));
            self.b.push(Inst::Copy { to, from, size, align: l.align });
        } else if l.count > 5 || self.r.one_in(4) {
            let (at, zero, n) = (self.address(base), self.b.konst(Ty::I32, 0), self.usize(size));
            self.b.push(Inst::CallC { f: CFn::Memset, args: vec![at, zero, n] });
        } else {
            for k in 0..l.count {
                for &(off, ty) in &l.fields {
                    let v = self.expr(ty, 1);
                    let at = self.address(base);
                    self.b.store(ty, at, (k * l.stride + off) as i32, v);
                }
            }
        }
        (base, l)
    }

    /// The address of an element of an array, in one of the ways a front end
    /// may write it, and the rest of the offset.
    fn element(&mut self, o: &Object) -> (Value, i32) {
        let (stride, count) = (o.1.stride, o.1.count);
        if self.r.one_in(3) {
            let k = self.r.below(count as usize) as u32 * stride;
            let at = self.address(o.0);
            if self.r.one_in(2) {
                return (at, k as i32);
            }
            let k = self.usize(k);
            return (self.b.bin(BinOp::Add, Ty::Usize, at, k, false), 0);
        }
        let from = self.r.pick(&[Ty::Usize, Ty::U8, Ty::U32]);
        let mut i = self.expr(from, 1);
        if from != Ty::Usize {
            i = self.b.push(Inst::Cast { from, to: Ty::Usize, a: i });
        }
        let n = self.usize(count);
        let unknown = self.trappy && self.r.one_in(4);
        if !unknown {
            i = self.b.bin(BinOp::Rem, Ty::Usize, i, n, false);
        }
        if unknown || self.r.one_in(2) {
            let pos = self.b.pos();
            self.b.push(Inst::Bounds { index: i, len: n, pos });
        }
        // The address may come before or after the index.
        let early = self.r.one_in(2).then(|| self.address(o.0));
        let scaled = if stride.is_power_of_two() && self.r.one_in(2) {
            let by = self.b.konst(Ty::U64, stride.trailing_zeros() as i64);
            self.b.bin(BinOp::Shl, Ty::Usize, i, by, false)
        } else {
            let by = self.usize(stride);
            self.b.bin(BinOp::Mul, Ty::Usize, i, by, false)
        };
        let at = early.unwrap_or_else(|| self.address(o.0));
        let (x, y) = if self.r.one_in(4) { (scaled, at) } else { (at, scaled) };
        (self.b.bin(BinOp::Add, Ty::Usize, x, y, false), 0)
    }

    fn field(&mut self, o: &Object) -> (Value, i32, Ty) {
        let (off, ty) = self.r.pick(&o.1.fields);
        let (mut at, rest) = self.element(o);
        let mut off = off as i32 + rest;
        if self.r.one_in(4) {
            let k = self.usize(off as u32);
            at = self.b.bin(BinOp::Add, Ty::Usize, at, k, false);
            off = 0;
        }
        (at, off, ty)
    }

    fn memory(&mut self) {
        if self.objects.is_empty() || self.r.one_in(4) {
            let l = layout(self.r);
            let o = self.object(l);
            return self.objects.push(o);
        }
        let o = self.objects[self.r.below(self.objects.len())].clone();
        match self.r.below(5) {
            0 => {
                // One element to another of the same kind: the same or apart.
                let same: Vec<Object> = self.objects.iter().filter(|p| p.1 == o.1).cloned().collect();
                let from = same[self.r.below(same.len())].clone();
                let ((to, a), (from, b)) = (self.element(&o), self.element(&from));
                let (a, b) = (self.usize(a as u32), self.usize(b as u32));
                let to = self.b.bin(BinOp::Add, Ty::Usize, to, a, false);
                let from = self.b.bin(BinOp::Add, Ty::Usize, from, b, false);
                self.b.push(Inst::Copy { to, from, size: o.1.stride, align: o.1.align });
            }
            1 => {
                // x op= y, with the address used twice.
                let (at, off, ty) = self.field(&o);
                let v = self.b.load(ty, at, off);
                let w = self.expr(ty, 1);
                let op = if ty == Ty::Bool { BinOp::Xor } else { BinOp::Add };
                let v = self.b.bin(op, ty, v, w, false);
                self.b.store(ty, at, off, v);
            }
            _ => {
                let early = self.r.one_in(2);
                let mut v = None;
                let place = if early {
                    self.field(&o)
                } else {
                    // The value may be the last to be computed, or the first.
                    let ty = o.1.fields[0].1;
                    v = Some(self.expr(ty, 3));
                    let (at, off) = self.element(&o);
                    (at, off + o.1.fields[0].0 as i32, ty)
                };
                let (at, off, ty) = place;
                let v = v.unwrap_or_else(|| self.expr(ty, 3));
                self.b.store(ty, at, off, v);
            }
        }
    }

    /// Writes a value to a buffer that is just big enough, uses the text in
    /// some way, and returns where it is.
    fn format(&mut self) -> (Value, Value) {
        let fixed = self.r.one_in(6).then(|| self.r.pick(&[0, 1, 2, 5, 40]));
        let slot = self.b.slot(FORMAT_ROOM + fixed.unwrap_or(0), 1);
        let ty = if fixed.is_some() { Ty::F64 } else { self.r.pick(&TYPES) };
        let a = self.expr(ty, 2);
        let buf = self.b.push(Inst::SlotAddr(slot));
        let len = match fixed {
            Some(digits) => self.b.push(Inst::FormatFixed { a, digits, buf }),
            None => {
                let debug = self.r.one_in(2);
                self.b.push(Inst::Format { ty, a, debug, buf })
            }
        };
        self.keep(Ty::Usize, len);
        let addr = if self.r.one_in(2) { buf } else { self.b.push(Inst::SlotAddr(slot)) };
        match self.r.below(4) {
            0 => {
                let first = self.b.load(Ty::U8, addr, 0);
                self.keep(Ty::U8, first);
            }
            1 => {
                let err = self.b.konst(Ty::I32, 2);
                let n = self.b.push(Inst::CallC { f: CFn::Write, args: vec![err, addr, len] });
                self.keep(Ty::I64, n);
            }
            _ => { self.b.push(Inst::PrintBytes { addr, len }); }
        }
        (addr, len)
    }

    fn statements(&mut self, nesting: usize) {
        let scope = self.scope.len();
        let objects = self.objects.len();
        for _ in 0..1 + self.r.below(8) {
            if self.budget == 0 || self.b.ended() {
                break;
            }
            self.budget -= 1;
            self.statement(nesting);
        }
        self.scope.truncate(scope);
        self.objects.truncate(objects);
    }

    fn statement(&mut self, nesting: usize) {
        if self.r.one_in(5) {
            return self.memory();
        }
        match self.r.below(if nesting == 0 { 9 } else { 13 }) {
            0 | 1 => self.declare(),
            2..=4 => {
                let l = if self.scope.is_empty() { return self.declare() } else { self.r.pick(&self.scope) };
                if self.frozen.contains(&l) {
                    return;
                }
                let v = self.expr(self.ty(l), 4);
                self.b.set(l, v);
            }
            5 => {
                for _ in 0..1 + self.r.below(12) {
                    if self.r.one_in(6) {
                        self.format();
                    } else if self.r.one_in(2) {
                        let s = ["%d %s%%", "\n", "x = ", "", "größe ✓"];
                        let s = self.b.str(s[self.r.below(5)]);
                        self.b.push(Inst::PrintStr(s));
                    } else if self.r.one_in(8) {
                        let s = self.b.str("some bytes %s");
                        let addr = if self.r.below(2) == 0 { self.b.push(Inst::StrAddr(s)) } else {
                            self.b.f.tables.push(Table { bytes: self.b.f.strs[s as usize].clone().into_bytes(), ..Table::default() }.into());
                            self.b.push(Inst::TableAddr(self.b.f.tables.len() as u32 - 1))
                        };
                        let len = self.expr(Ty::Usize, 1);
                        let n = self.usize(14);
                        let len = self.b.bin(BinOp::Rem, Ty::Usize, len, n, false);
                        self.b.push(Inst::PrintBytes { addr, len });
                    } else if self.r.one_in(6) {
                        let a = self.expr(Ty::F64, 1);
                        let digits = self.r.below(9) as u32;
                        self.b.push(Inst::PrintFixed { a, digits });
                    } else {
                        let ty = self.r.pick(&TYPES);
                        let a = self.expr(ty, 1);
                        self.b.push(Inst::PrintVal { ty, a });
                    }
                }
            }
            6 => {
                let ty = self.r.pick(&TYPES);
                self.call(ty, 2);
            }
            7 => {
                // Leave early, by return, panic, break or continue.
                let cond = self.expr(Ty::Bool, 3);
                let (out, on) = (self.b.block(), self.b.block());
                if self.r.one_in(2) { self.b.branch(cond, out, on) } else { self.b.branch(cond, on, out) }
                self.begin(out);
                match (self.r.below(4), self.loops.last().copied()) {
                    (0, Some((_, brk))) => self.b.end(Term::Jump(brk)),
                    (1, Some((Some(cont), _))) => self.b.end(Term::Jump(cont)),
                    (2, _) if self.r.one_in(2) => {
                        if self.r.one_in(2) {
                            let s = self.b.str("last words ");
                            self.b.push(Inst::PrintStr(s));
                            self.fold_values();
                        }
                        let pos = self.b.pos();
                        match self.r.below(4) {
                            0 => {
                                let (addr, len) = self.format();
                                self.b.push(Inst::PanicBytes { addr, len, pos });
                                self.b.end(Term::Unreachable);
                            }
                            1 => {
                                let code = self.expr(Ty::I32, 1);
                                self.b.push(Inst::CallC { f: CFn::Exit, args: vec![code] });
                                self.b.end(Term::Unreachable);
                            }
                            _ => {
                                let msg = self.b.str("assertion failed: 100% of %s");
                                self.b.end(Term::Panic { msg, pos });
                            }
                        }
                    }
                    _ => self.finish_with_everything(self.b.f.ret),
                }
                self.begin(on);
            }
            8 => {
                // A local set on both sides of a branch, as for an `if` value.
                let ty = self.r.pick(&TYPES);
                let l = self.b.local(ty);
                let cond = self.expr(Ty::Bool, 3);
                let (then, els, join) = (self.b.block(), self.b.block(), self.b.block());
                self.b.branch(cond, then, els);
                for b in [then, els] {
                    self.begin(b);
                    let v = self.expr(ty, 2);
                    self.b.set(l, v);
                    self.b.end(Term::Jump(join));
                }
                self.begin(join);
                self.scope.push(l);
            }
            9 | 10 => {
                let cond = self.expr(Ty::Bool, 3);
                let (then, els, join) = (self.b.block(), self.b.block(), self.b.block());
                self.b.branch(cond, then, if self.r.one_in(2) { els } else { join });
                let one_sided = !matches!(self.b.blocks[self.b.current].1, Some(Term::Branch { els: e, .. }) if e == els);
                self.begin(then);
                self.statements(nesting - 1);
                if !self.b.ended() {
                    self.b.end(Term::Jump(join));
                }
                if !one_sided {
                    self.begin(els);
                    self.statements(nesting - 1);
                    if !self.b.ended() {
                        self.b.end(Term::Jump(join));
                    }
                }
                self.begin(join);
            }
            _ => {
                let ty = self.r.pick(&INTS);
                let counter = self.b.local(ty);
                let zero = self.b.konst(ty, 0);
                self.b.set(counter, zero);
                self.scope.push(counter);
                self.frozen.push(counter);
                let (header, body, latch, exit) = (self.b.block(), self.b.block(), self.b.block(), self.b.block());
                self.b.end(Term::Jump(header));
                self.b.depth += 1;
                self.begin(header);
                if self.r.one_in(3) {
                    self.declare();
                    self.scope.pop();
                }
                let n = self.b.get(counter);
                let limit = self.r.below(7) as i64;
                let limit = self.b.konst(ty, limit);
                let cond = self.b.cmp(CmpOp::Lt, ty, n, limit);
                self.b.branch(cond, body, exit);
                self.begin(body);
                // `continue` has to pass through the latch, which counts.
                self.loops.push((Some(latch), exit));
                self.statements(nesting - 1);
                self.loops.pop();
                if !self.b.ended() {
                    self.b.end(Term::Jump(latch));
                }
                self.begin(latch);
                let n = self.b.get(counter);
                let one = self.b.konst(ty, 1);
                let trap = self.r.one_in(2);
                let n = self.b.bin(BinOp::Add, ty, n, one, trap);
                self.b.set(counter, n);
                if self.r.one_in(3) {
                    // An empty block that only jumps back.
                    let back = self.b.block();
                    self.b.end(Term::Jump(back));
                    self.begin(back);
                }
                self.b.end(Term::Jump(header));
                self.b.depth -= 1;
                self.begin(exit);
                self.frozen.pop();
            }
        }
    }

    fn call(&mut self, ty: Ty, depth: usize) -> Value {
        if self.calls {
            let fits: Vec<usize> = (0..self.sigs.len()).filter(|&k| self.sigs[k].ret == ty).collect();
            if !fits.is_empty() && self.r.one_in(2) {
                let k = self.r.pick(&fits);
                let sig = &self.sigs[k];
                let args = sig.params.iter().zip(&sig.refs).map(|(&t, o)| {
                    let Some(l) = o else { return self.expr(t, depth.min(1)) };
                    let have = self.objects.iter().find(|o| o.1 == *l).cloned();
                    let base = match have {
                        Some(o) if self.r.one_in(2) => o.0,
                        _ => self.object(l.clone()).0,
                    };
                    self.address(base)
                }).collect();
                let v = self.reach(k as u32, args, ty);
                return self.keep(ty, v);
            }
            if ty == Ty::F64 && self.r.one_in(2) {
                let args = (0..16).map(|k| self.expr(if k < 8 { Ty::U64 } else { ty }, k & 1)).collect();
                let v = self.b.call(CLOBBER16, args, ty);
                return self.keep(ty, v);
            }
            if ty == Ty::F64 {
                use CFn::*;
                let f = self.r.pick(&[Pow, Atan2, Sin, Cos, Tan, Exp, Ln, Log2, Log10]);
                let args = f.sig().0.iter().map(|_| self.expr(ty, depth)).collect();
                let v = self.b.push(Inst::CallC { f, args });
                return self.keep(ty, v);
            }
            if ty == Ty::U64 {
                let v = if self.r.one_in(2) {
                    let a = self.expr(ty, depth);
                    self.reach(CLOBBER1, vec![a], ty)
                } else {
                    let args = (0..8).map(|_| self.expr(ty, 1)).collect();
                    self.b.call(CLOBBER8, args, ty)
                };
                return self.keep(ty, v);
            }
        }
        self.expr(ty, 1)
    }

    /// Call a function, now and then through its address.
    fn reach(&mut self, callee: u32, args: Vec<Value>, ret: Ty) -> Value {
        if args.len() > 7 || !self.r.one_in(4) { return self.b.call(callee, args, ret) }
        let off = self.r.one_in(2).then(|| {
            // This is 0: a square is 0 or 1 modulo 4.
            let x = self.expr(Ty::Usize, 1);
            let (x, two) = (self.b.bin(BinOp::Mul, Ty::Usize, x, x, false), self.b.konst(Ty::Usize, 2));
            self.b.bin(BinOp::And, Ty::Usize, x, two, false)
        });
        self.b.call_at(callee, args, ret, off)
    }

    fn expr(&mut self, ty: Ty, depth: usize) -> Value {
        // Reusing old values makes for long lifetimes.
        if self.r.one_in(if self.pressure { 3 } else { 8 }) {
            let fits: Vec<Value> = self.values.iter().filter(|v| v.0 == ty).map(|v| v.1).collect();
            if !fits.is_empty() {
                return if self.r.one_in(2) { fits[0] } else { self.r.pick(&fits) };
            }
        }
        if depth == 0 || self.r.one_in(5) {
            // Sometimes a local that is set only on some of the ways here, or later
            // on, or never, and is 0 then. A Usize could be an address.
            if ty != Ty::Usize && self.r.one_in(24) {
                let (params, k) = (self.b.f.param_count, self.r.below(4));
                let l = match (0..self.b.f.locals.len() as u32).map(Local).filter(|&l| l.0 >= params && self.ty(l) == ty).nth(k) {
                    Some(l) => l,
                    None => self.b.local(ty),
                };
                let v = self.b.get(l);
                return self.keep(ty, v);
            }
            let fits: Vec<Local> = self.scope.iter().copied().filter(|&l| self.ty(l) == ty).collect();
            let v = if !fits.is_empty() && !self.r.one_in(4) {
                let l = self.r.pick(&fits);
                self.b.get(l)
            } else {
                let bits = value(self.r, ty);
                self.b.push(if ty == Ty::Bool && bits == 1 { Inst::Checked } else { Inst::Const { ty, bits } })
            };
            return self.keep(ty, v);
        }
        let d = depth - 1;
        if self.r.one_in(8) {
            // From memory, if there is such a field.
            let fits: Vec<(Object, u32)> =
                self.objects.iter().flat_map(|o| o.1.fields.iter().filter(|f| f.1 == ty).map(|f| (o.clone(), f.0))).collect();
            if !fits.is_empty() {
                let (o, field) = fits[self.r.below(fits.len())].clone();
                let (at, off) = self.element(&o);
                let v = self.b.load(ty, at, off + field as i32);
                return self.keep(ty, v);
            }
        }
        let v = match self.r.below(12) {
            0 => return self.call(ty, d),
            1 => {
                let from = self.r.pick(&TYPES);
                let from = match (from, ty) {
                    (_, Ty::Bool) => Ty::Bool,
                    (Ty::Bool, Ty::F64) => Ty::I32,
                    _ => from,
                };
                let a = self.expr(from, d);
                self.b.push(Inst::Cast { from, to: ty, a })
            }
            2 if ty != Ty::F64 => {
                let a = self.expr(ty, d);
                self.b.push(Inst::Not { ty, a })
            }
            2 => {
                use FloatOp::*;
                let op = self.r.pick(&[Sqrt, Abs, Floor, Ceil, Trunc, Round]);
                let a = self.expr(ty, d);
                self.b.push(Inst::Float { op, ty, a })
            }
            3 if ty == Ty::F64 => {
                let a = self.expr(ty, d);
                self.b.push(Inst::Neg { ty, a, trap: false, pos: Pos::default() })
            }
            3 if ty.is_signed() => {
                let a = self.expr(ty, d);
                let pos = self.b.pos();
                let trap = self.trappy;
                self.b.push(Inst::Neg { ty, a, trap, pos })
            }
            _ if ty == Ty::Bool => {
                if self.r.one_in(4) {
                    let (a, b) = (self.expr(ty, d), self.expr(ty, d));
                    let op = self.r.pick(&[BinOp::And, BinOp::Or, BinOp::Xor]);
                    self.b.bin(op, ty, a, b, false)
                } else {
                    let of = self.r.pick(&TYPES);
                    let (a, b) = (self.expr(of, d), self.expr(of, d));
                    let op = self.r.pick(&CMPS);
                    self.b.cmp(op, of, a, b)
                }
            }
            _ if ty == Ty::F64 => {
                let (a, b) = (self.expr(ty, d), self.expr(ty, d));
                let op = self.r.pick(&FLOATS);
                self.b.bin(op, ty, a, b, false)
            }
            _ => {
                let op = self.r.pick(&BINS);
                let mut a = self.expr(ty, d);
                let mut trap = self.trappy;
                let b = match op {
                    BinOp::Shl | BinOp::Shr => {
                        let mut by = self.expr(Ty::U64, d);
                        if self.r.one_in(2) {
                            let amount = self.r.below(ty.bits() as usize) as i64;
                            by = self.b.konst(Ty::U64, amount);
                            trap = true;
                        }
                        by
                    }
                    BinOp::Div | BinOp::Rem => {
                        let b = self.expr(ty, d);
                        if self.trappy {
                            b
                        } else if self.r.one_in(2) {
                            let c = value(self.r, ty);
                            // Not 0, and not -1 either.
                            let c = if mask(ty, c.wrapping_add(1)) <= 1 { 10 } else { c };
                            self.b.push(Inst::Const { ty, bits: c })
                        } else {
                            // Clear the sign and set a low bit.
                            let one = self.b.konst(ty, 1);
                            let by = self.b.konst(Ty::U64, 1);
                            let b = self.b.push(Inst::Bin { op: BinOp::And, ty, a: b, b: one, trap: false, pos: Pos::default() });
                            let b = self.b.bin(BinOp::Shl, ty, b, by, false);
                            self.b.bin(BinOp::Add, ty, b, one, true)
                        }
                    }
                    _ => {
                        let mut b = self.expr(ty, d);
                        if self.r.one_in(4) && matches!(op, BinOp::Add | BinOp::Mul) {
                            // Small enough not to overflow, so the check can be on.
                            let m = self.b.konst(ty, (1 << (ty.bits() / 2 - 1)) - 1);
                            a = self.b.bin(BinOp::And, ty, a, m, false);
                            b = self.b.bin(BinOp::And, ty, b, m, false);
                            trap = true;
                        }
                        b
                    }
                };
                self.b.bin(op, ty, a, b, trap)
            }
        };
        self.keep(ty, v)
    }

    /// Combines all values of the block, so all are live at once.
    fn fold_values(&mut self) -> Value {
        let mut h = self.b.konst(Ty::U64, 7);
        let k = self.b.konst(Ty::U64, 31);
        for (from, v) in self.values.clone() {
            if from == Ty::F64 && self.r.one_in(3) {
                self.b.push(Inst::PrintVal { ty: from, a: v });
                continue;
            }
            let v = self.b.push(Inst::Cast { from, to: Ty::U64, a: v });
            h = self.b.bin(BinOp::Mul, Ty::U64, h, k, false);
            h = self.b.bin(BinOp::Add, Ty::U64, h, v, false);
        }
        h
    }

    /// Prints and returns something that depends on everything in scope.
    fn finish_with_everything(&mut self, ret: Ty) {
        for l in self.scope.clone() {
            let v = self.b.get(l);
            let ty = self.ty(l);
            self.keep(ty, v);
        }
        for o in self.objects.clone() {
            for _ in 0..3 {
                let (at, off, ty) = self.field(&o);
                let v = self.b.load(ty, at, off);
                self.keep(ty, v);
            }
        }
        let h = self.fold_values();
        self.b.push(Inst::PrintVal { ty: Ty::U64, a: h });
        if ret == Ty::Unit {
            return self.b.end(Term::Return(None));
        }
        let v = if ret == Ty::Bool {
            let ten = self.b.konst(Ty::U64, 1 << 62);
            self.b.cmp(CmpOp::Lt, Ty::U64, h, ten)
        } else {
            self.b.push(Inst::Cast { from: Ty::U64, to: ret, a: h })
        };
        self.b.ret(v);
    }
}

pub struct Program { pub funcs: Vec<IrFn>, pub sigs: Vec<Signature> }

/// Functions 0..n, each calling only earlier ones.
pub fn program(seed: u64) -> Program {
    let mut r = Rng(seed);
    let mut p = Program { funcs: vec![], sigs: vec![] };
    for sym in 0..1 + r.below(4) as u32 {
        let (f, s) = function(&mut r, sym, &p.sigs);
        p.funcs.push(f);
        p.sigs.push(s);
    }
    p
}
