//! Random IR programs: structured code as the front end makes it, and
//! arbitrary control flow, which it does not make but the contract allows.
//!
//! Memory: a program has a few shapes (structs with array fields). Objects of
//! a shape live in slots or on the heap, are passed by address, copied and
//! aliased. The generator knows which fields were surely written, and reads
//! only those. A slot is used again with another shape when its object is gone.
//!
//! Vectors are an address, a capacity and a length, in locals or in memory,
//! with their elements on the heap. They grow, are passed by address, and may
//! be the rows of a matrix.
//!
//! Promises: every object has roots, a set of numbers that its address may have
//! come from. Two arguments of a call may not share one if a promise is about
//! either, unless both are only read; and nothing writes to what a parameter
//! promises not to change.
use pon_ir::*;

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
pub const TYPES: [Ty; 11] = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::Bool, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::F64];
const ROUND: [FloatOp; 6] = [FloatOp::Sqrt, FloatOp::Abs, FloatOp::Floor, FloatOp::Ceil, FloatOp::Trunc, FloatOp::Round];
const CMPS: [CmpOp; 6] = [CmpOp::Eq, CmpOp::Ne, CmpOp::Lt, CmpOp::Le, CmpOp::Gt, CmpOp::Ge];
const BINS: [BinOp; 10] = [BinOp::Add, BinOp::Sub, BinOp::Mul, BinOp::Div, BinOp::Rem, BinOp::And, BinOp::Or, BinOp::Xor, BinOp::Shl, BinOp::Shr];

pub fn value(r: &mut Rng, ty: Ty) -> u64 {
    if ty == Ty::F64 {
        let x = match r.below(8) {
            0 => r.pick(&[0.0, -0.0, f64::NAN, f64::INFINITY, -f64::INFINITY, f64::MAX, f64::MIN_POSITIVE, 5e-324]),
            1 | 2 => r.pick(&[1.0, -1.0, 2.0, 0.5, -0.5, 1.5, 2.5]),
            3 => 2f64.powi(r.below(2100) as i32 - 1070),
            4 => (r.next() as i64 >> r.below(64)) as f64,
            5 => f64::from_bits(r.next()),
            _ => r.below(100) as f64 - 20.0,
        };
        return x.to_bits();
    }
    let top = 1u64 << (ty.bits() - 1);
    let v = match r.below(12) {
        0 => 0,
        1 => 1,
        2 => !0,
        3 => top,
        4 => top.wrapping_sub(1),
        5 => 1 << r.below(64),
        6 => (1u64 << r.below(64)).wrapping_add(r.pick(&[1, !0])),
        7 => r.next(),
        8 => (r.below(40) as u64).wrapping_neg(),
        9 => r.next() >> r.below(64),
        _ => r.below(100) as u64,
    };
    v & super::mask(ty)
}

/// A slice is an address and a length. What `Out` points to is undefined at
/// first and written when the function returns.
#[derive(Clone, Copy, PartialEq)]
pub enum Param { Val(Ty), Ref(usize), Out(usize), Slice(Ty), Vector(Ty) }
/// `kept`: what is promised about each parameter, and whether it is unique.
pub struct Sig { pub params: Vec<Param>, pub kept: Vec<Option<bool>>, pub ret: Ty }
pub struct Program { pub funcs: Vec<IrFn>, pub sigs: Vec<Sig> }

#[derive(Clone)]
struct Field { off: u32, ty: Ty, count: u32, stride: u32 }
impl Field {
    /// Are the elements next to each other?
    fn dense(&self) -> bool { self.stride == self.ty.size() }
}
#[derive(Clone)]
pub struct Shape { fields: Vec<Field>, size: u32, align: u32 }
fn shape(r: &mut Rng, types: &[Ty], most: usize) -> Shape {
    let (mut fields, mut size, mut align) = (vec![], 0u32, 1);
    for _ in 0..1 + r.below(most) {
        let ty = r.pick(types);
        let count = match r.below(12) { 0..=2 => 2 + r.below(7) as u32, 3 => r.pick(&[1, 16, 17, 70]), _ => 1 };
        let off = size.next_multiple_of(ty.size()) + if r.one_in(8) { 8 } else { 0 };
        align = align.max(ty.size());
        size = off + ty.size() * count;
        fields.push(Field { off, ty, count, stride: ty.size() });
    }
    if r.one_in(3) {
        // An array of structs, whose fields are fields of this one.
        let (count, first) = (2 + r.below(5) as u32, fields.len());
        let mut end = 0u32;
        let mut most = 1;
        for _ in 0..2 + r.below(2) {
            let ty = r.pick(types);
            let off = end.next_multiple_of(ty.size());
            end = off + ty.size();
            most = most.max(ty.size());
            fields.push(Field { off, ty, count, stride: 0 });
        }
        let (stride, base) = (end.next_multiple_of(most), size.next_multiple_of(most));
        for f in &mut fields[first..] { (f.off, f.stride) = (f.off + base, stride) }
        (size, align) = (base + stride * count, align.max(most));
    }
    Shape { fields, size: size.next_multiple_of(align), align }
}

#[derive(Clone, Copy, PartialEq)]
enum Base { Slot(u32), Local(Local) }
/// `ready`: the fields that were surely written.
#[derive(Clone)]
struct Obj { base: Base, shape: usize, ready: Vec<bool>, heap: bool, roots: u32 }
impl Obj { fn full(&self) -> bool { self.ready.iter().all(|r| *r) } }
#[derive(Clone, Copy)]
struct Slice { addr: Local, len: Local, ty: Ty }
/// Where the three words of a vector are.
#[derive(Clone, Copy)]
enum Words { Locals([Local; 3]), At(Base) }
/// `own`: made here, so freed here.
#[derive(Clone, Copy)]
struct Vector { words: Words, ty: Ty, own: bool, roots: u32 }
/// What a call may do to an argument.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Use { Read, Write, Unique, Elements }
/// Fields written and the number of vectors, to return to.
type Known = (Vec<Vec<bool>>, usize);

/// Root of every address that nothing is promised about.
const UNKNOWN: u32 = 1;
/// May a call do this with its arguments?
fn agree(uses: &[(u32, Use)], frozen: u32) -> bool {
    uses.iter().all(|&(r, u)| matches!(u, Use::Read | Use::Elements) || r & frozen == 0)
        && (0..uses.len()).all(|i| uses[..i].iter().all(|&(r, u)| {
            let (r2, u2) = uses[i];
            r & r2 == 0 || match (u, u2) {
                (Use::Unique, _) | (_, Use::Unique) => false,
                (Use::Read, Use::Write) | (Use::Write, Use::Read) => false,
                // The vector could grow and leave these elements behind.
                (Use::Write, Use::Elements) | (Use::Elements, Use::Write) => false,
                _ => true,
            }
        }))
}

struct Gen<'a> {
    r: &'a mut Rng,
    f: IrFn,
    sigs: &'a [Sig],
    /// The program is mostly about memory, in few shapes and types.
    dense: bool,
    types: &'a [Ty],
    shapes: &'a [Shape],
    objs: Vec<Obj>,
    slices: Vec<Slice>,
    vectors: Vec<Vector>,
    /// The next root, and the roots of what must not be written.
    root: u32,
    frozen_roots: u32,
    /// Per parameter in the signature.
    given: Vec<(u32, Use)>,
    /// Slots of objects that are gone.
    spare: Vec<u32>,
    /// Instructions of each block; values are numbered through the whole function.
    blocks: Vec<(Vec<(u32, Inst)>, Option<Term>, u32)>,
    layout: Vec<usize>,
    at: usize,
    values: u32,
    line: u32,
    depth: u32,
    scope: Vec<Local>,
    frozen: Vec<Local>,
    /// Values of the current block.
    have: Vec<(Ty, Value)>,
    /// (continue, break)
    loops: Vec<(usize, usize)>,
    budget: usize,
    trappy: bool,
    /// Parameters to write before returning, and their shapes.
    outs: Vec<(Local, usize)>,
    /// Functions may call themselves. Then all locals are set before use,
    /// because a tail call would keep their old values.
    recursive: bool,
}

impl Gen<'_> {
    fn block(&mut self) -> usize { self.blocks.push((vec![], None, 0)); self.blocks.len() - 1 }
    fn begin(&mut self, b: usize) { self.at = b; self.layout.push(b); self.blocks[b].2 = self.depth; self.have.clear() }
    fn end(&mut self, t: Term) { let s = &mut self.blocks[self.at].1; if s.is_none() { *s = Some(t) } }
    fn ended(&self) -> bool { self.blocks[self.at].1.is_some() }
    fn jump(&mut self, b: usize) { self.end(Term::Jump(BlockId(b as u32))) }
    fn branch(&mut self, cond: Value, t: usize, e: usize) {
        if self.r.one_in(4) {
            let cond = self.push(Inst::Not { ty: Ty::Bool, a: cond });
            return self.end(Term::Branch { cond, then: BlockId(e as u32), els: BlockId(t as u32) });
        }
        self.end(Term::Branch { cond, then: BlockId(t as u32), els: BlockId(e as u32) })
    }
    fn push(&mut self, i: Inst) -> Value {
        self.blocks[self.at].0.push((self.values, i));
        self.values += 1;
        Value(self.values - 1)
    }
    fn local(&mut self, ty: Ty) -> Local { self.f.locals.push(ty); Local(self.f.locals.len() as u32 - 1) }
    /// The address of a string, or of a table with the same in it.
    fn text_at(&mut self, s: u32) -> Value {
        if self.r.one_in(2) { return self.push(Inst::StrAddr(s)) }
        let bytes = self.f.strs[s as usize].clone().into_bytes();
        let n = self.f.tables.iter().position(|t| t.bytes == bytes).unwrap_or(self.f.tables.len());
        if n == self.f.tables.len() { self.f.tables.push(Table { bytes, ..Table::default() }.into()) }
        self.push(Inst::TableAddr(n as u32))
    }
    fn str(&mut self, s: &str) -> u32 { self.f.strs.push(s.into()); self.f.strs.len() as u32 - 1 }
    fn pos(&mut self) -> Pos { self.line += 1; Pos { line: self.line, col: self.line * 7 % 90 + 1 } }
    fn konst(&mut self, ty: Ty, v: u64) -> Value {
        // One of the two true values is that of a build with checks.
        if ty == Ty::Bool && v & 1 == 1 && self.r.one_in(2) { return self.push(Inst::Checked) }
        self.push(Inst::Const { ty, bits: v & super::mask(ty) })
    }
    fn get(&mut self, l: Local) -> Value { self.push(Inst::Get(l)) }
    fn set(&mut self, l: Local, v: Value) { self.push(Inst::Set(l, v)); }
    fn bin(&mut self, op: BinOp, ty: Ty, a: Value, b: Value, trap: bool) -> Value {
        let trap = trap && !matches!(op, BinOp::And | BinOp::Or | BinOp::Xor);
        let pos = self.pos();
        self.push(Inst::Bin { op, ty, a, b, trap, pos })
    }
    fn cmp(&mut self, op: CmpOp, ty: Ty, a: Value, b: Value) -> Value { self.push(Inst::Cmp { op, ty, a, b }) }
    fn ty(&self, l: Local) -> Ty { self.f.locals[l.0 as usize] }

    fn any(&mut self) -> Ty { self.r.pick(self.types) }
    fn leaf(&mut self, ty: Ty) -> Value {
        let fits: Vec<Local> = self.scope.iter().copied().filter(|&l| self.ty(l) == ty).collect();
        if self.r.one_in(if self.dense { 2 } else { 3 }) && let Some(v) = self.load(ty) { return v }
        if ty == Ty::Usize && !self.vectors.is_empty() && self.r.one_in(4) { let v = self.r.pick(&self.vectors); return self.word(v, 2) }
        if !fits.is_empty() && !self.r.one_in(4) { let l = self.r.pick(&fits); return self.get(l) }
        let v = value(self.r, ty);
        self.konst(ty, v)
    }

    fn expr(&mut self, ty: Ty, depth: usize) -> Value {
        if self.r.one_in(6) {
            let fits: Vec<Value> = self.have.iter().filter(|h| h.0 == ty).map(|h| h.1).collect();
            if !fits.is_empty() { return self.r.pick(&fits) }
        }
        let v = if depth == 0 || self.r.one_in(6) { self.leaf(ty) } else { self.operation(ty, depth - 1) };
        self.have.push((ty, v));
        v
    }

    /// Call a function, now and then through its address, which the optimizer sees or not.
    fn call(&mut self, callee: u32, mut args: Vec<Value>, ret: Ty) -> Value {
        if args.len() > 7 || !self.r.one_in(6) { return self.push(Inst::Call { caller: Default::default(), callee: SymId(callee), args: args.into(), ret }) }
        let mut at = self.push(Inst::FnAddr(SymId(callee)));
        // From a variable, not from memory: what the call is to fill counts as full already.
        let fits: Vec<Local> = self.scope.iter().copied().filter(|&l| self.ty(l) == Ty::Usize).collect();
        if !fits.is_empty() && !self.r.one_in(3) {
            // This adds 0: a square is 0 or 1 modulo 4.
            let l = self.r.pick(&fits);
            let x = self.get(l);
            let (x, two) = (self.bin(BinOp::Mul, Ty::Usize, x, x, false), self.konst(Ty::Usize, 2));
            let off = self.bin(BinOp::And, Ty::Usize, x, two, false);
            at = self.bin(BinOp::Add, Ty::Usize, at, off, false);
        }
        args.push(at);
        self.push(Inst::CallAt { args: args.into(), ret })
    }

    fn operation(&mut self, ty: Ty, d: usize) -> Value {
        match self.r.below(14) {
            0 => {
                let fits: Vec<usize> = (0..self.sigs.len()).filter(|&k| self.sigs[k].ret == ty).collect();
                if fits.is_empty() || self.loops.len() > 1 { return self.leaf(ty) }
                let k = self.r.pick(&fits);
                let Some(args) = self.arguments(k, d.min(1)) else { return self.leaf(ty) };
                self.call(k as u32, args, ty)
            }
            1 | 2 => {
                let from = match ty { Ty::Bool => ty, Ty::F64 if self.r.one_in(4) => ty, Ty::F64 => self.r.pick(&INTS), _ => self.any() };
                let a = self.expr(from, d);
                // From Usize to Usize it would say that the number is less than 2^63.
                if (from, ty) == (Ty::Usize, Ty::Usize) { a } else { self.push(Inst::Cast { from, to: ty, a }) }
            }
            _ if ty == Ty::F64 => self.decimal(d),
            3 => { let a = self.expr(ty, d); self.push(Inst::Not { ty, a }) }
            4 if ty.is_signed() => {
                let (a, trap, pos) = (self.expr(ty, d), self.trappy || self.r.one_in(3), self.pos());
                self.push(Inst::Neg { ty, a, trap, pos })
            }
            _ if ty == Ty::Bool => {
                if self.r.one_in(4) {
                    let (a, b) = (self.expr(ty, d), self.expr(ty, d));
                    let op = self.r.pick(&[BinOp::And, BinOp::Or, BinOp::Xor]);
                    return self.bin(op, ty, a, b, false);
                }
                let of = self.any();
                let a = if of.is_int() && self.r.one_in(5) {
                    // A test for divisibility.
                    let a = self.expr(of, d);
                    let by = self.divisor(of);
                    self.bin(BinOp::Rem, of, a, by, true)
                } else { self.expr(of, d) };
                let b = if of.is_int() && self.r.one_in(3) { let v = [0, 0, 1, 2][self.r.below(4)]; self.konst(of, v) } else { self.expr(of, d) };
                let op = self.r.pick(&CMPS);
                self.cmp(op, of, a, b)
            }
            5 | 6 => {
                let a = self.expr(ty, d);
                let by = self.divisor(ty);
                let op = self.r.pick(&[BinOp::Div, BinOp::Rem]);
                let v = self.bin(op, ty, a, by, true);
                if self.r.one_in(2) { return v }
                let w = self.bin(if op == BinOp::Div { BinOp::Rem } else { BinOp::Div }, ty, a, by, true);
                self.bin(BinOp::Xor, ty, v, w, false)
            }
            _ => {
                let op = self.r.pick(&BINS);
                let trap = if self.trappy { !self.r.one_in(4) } else { self.r.one_in(8) };
                let mut a = self.expr(ty, d);
                let b = match op {
                    BinOp::Shl | BinOp::Shr => match self.r.below(4) {
                        0 => self.expr(Ty::U64, d),
                        1 => { let s = ty.bits() as u64 + self.r.below(3) as u64 - 1; self.konst(Ty::U64, s) }
                        _ => { let s = self.r.below(ty.bits() as usize) as u64; self.konst(Ty::U64, s) }
                    },
                    BinOp::Div | BinOp::Rem => self.expr(ty, d),
                    _ => {
                        let mut b = if self.r.one_in(3) { let v = value(self.r, ty); self.konst(ty, v) } else { self.expr(ty, d) };
                        if self.r.one_in(3) {
                            // Small numbers, so that ranges have something to say.
                            let m = self.konst(ty, 0x7FFF);
                            a = self.bin(BinOp::And, ty, a, m, false);
                            b = self.bin(BinOp::And, ty, b, m, false);
                        }
                        if self.r.one_in(6) { b = a }
                        b
                    }
                };
                self.bin(op, ty, a, b, trap)
            }
        }
    }
    fn decimal(&mut self, d: usize) -> Value {
        let ty = Ty::F64;
        let a = self.expr(ty, d);
        match self.r.below(10) {
            0 => { let pos = self.pos(); self.push(Inst::Neg { ty, a, trap: false, pos }) }
            1 | 2 => { let op = self.r.pick(&ROUND); self.push(Inst::Float { op, ty, a }) }
            3 => {
                let f = self.r.pick(&[CFn::Sin, CFn::Exp, CFn::Log2, CFn::Pow, CFn::Atan2]);
                let args = if f.sig().0.len() == 2 { vec![a, self.expr(ty, d)] } else { vec![a] };
                self.push(Inst::CallC { f, args })
            }
            _ => {
                let b = if self.r.one_in(3) { let v = value(self.r, ty); self.konst(ty, v) } else if self.r.one_in(6) { a } else { self.expr(ty, d) };
                let (a, b) = if self.r.one_in(4) { (b, a) } else { (a, b) };
                let op = self.r.pick(&[BinOp::Add, BinOp::Add, BinOp::Sub, BinOp::Sub, BinOp::Mul, BinOp::Mul, BinOp::Div, BinOp::Div, BinOp::Rem]);
                self.bin(op, ty, a, b, false)
            }
        }
    }

    // ------------------------------------------------------------ Memory

    fn address(&mut self, b: Base) -> Value { match b { Base::Slot(s) => self.push(Inst::SlotAddr(SlotId(s))), Base::Local(l) => self.get(l) } }
    /// `a + off`, as one value or with the offset left for the instruction.
    fn plus(&mut self, a: Value, off: u32) -> (Value, i32) {
        if off == 0 && !self.r.one_in(8) { return (a, 0) }
        match self.r.below(4) {
            0 => { let k = self.konst(Ty::Usize, off as u64); let t = self.r.one_in(2); (self.bin(BinOp::Add, Ty::Usize, a, k, t), 0) }
            1 => { let k = self.konst(Ty::Usize, off as u64 + 16); (self.bin(BinOp::Add, Ty::Usize, a, k, false), -16) }
            2 if off >= 8 => { let k = self.konst(Ty::Usize, 8); (self.bin(BinOp::Add, Ty::Usize, k, a, false), off as i32 - 8) }
            _ => (a, off as i32),
        }
    }
    /// An index, which is mostly small enough.
    fn index(&mut self, len: Value, n: Option<u32>) -> (Value, bool) {
        let (ty, t) = (Ty::Usize, self.r.one_in(2));
        match self.r.below(12) {
            0 => (self.expr(ty, 1), false),
            1..=3 if n.is_some() => { let i = self.r.below(n.unwrap_or(1) as usize) as u64; (self.konst(ty, i), true) }
            4 => {
                let (i, one) = (self.leaf(ty), self.konst(ty, 1));
                let i = self.bin(BinOp::Rem, ty, i, len, true);
                (self.bin(BinOp::Add, ty, i, one, t), false)
            }
            5 => {
                // The last, or further down.
                let one = self.konst(ty, 1);
                let last = self.bin(BinOp::Sub, ty, len, one, t);
                if self.r.one_in(2) { return (last, false) }
                let i = self.leaf(ty);
                let i = self.bin(BinOp::Rem, ty, i, len, true);
                (self.bin(BinOp::Sub, ty, last, i, t), false)
            }
            6 => {
                // The distance of two indexes.
                let (i, j) = (self.leaf(ty), self.leaf(ty));
                let (i, j) = (self.bin(BinOp::Rem, ty, i, len, true), self.bin(BinOp::Rem, ty, j, len, true));
                (self.bin(BinOp::Sub, ty, i, j, t), false)
            }
            7 => (self.leaf(ty), false),
            _ => { let i = self.leaf(ty); (self.bin(BinOp::Rem, ty, i, len, true), true) }
        }
    }
    fn element(&mut self, base: Value, off: u32, stride: u32, len: Value, n: Option<u32>) -> (Value, i32) {
        let (i, safe) = self.index(len, n);
        if !safe || self.r.one_in(2) { let pos = self.pos(); self.push(Inst::Bounds { index: i, len, pos }); }
        let shift = stride.trailing_zeros() as u64;
        let scaled = if stride == 1 { i } else if stride.is_power_of_two() && self.r.one_in(2) { let k = self.konst(Ty::U64, shift); self.bin(BinOp::Shl, Ty::Usize, i, k, false) }
            else { let k = self.konst(Ty::Usize, stride as u64); self.bin(BinOp::Mul, Ty::Usize, i, k, false) };
        if self.r.one_in(2) {
            let (a, o) = self.plus(base, off);
            return (self.bin(BinOp::Add, Ty::Usize, a, scaled, false), o);
        }
        let a = if self.r.one_in(2) { self.bin(BinOp::Add, Ty::Usize, scaled, base, false) } else { self.bin(BinOp::Add, Ty::Usize, base, scaled, false) };
        self.plus(a, off)
    }
    /// A place in memory that holds a `ty`. With `write` it need not hold one
    /// yet, with `change` it may be written.
    fn cell(&mut self, want: Option<Ty>, write: bool, change: bool) -> Option<(Value, i32, Ty)> {
        let mut fits: Vec<(usize, usize)> = vec![];
        for (o, obj) in self.objs.iter().enumerate() {
            for (k, f) in self.shapes[obj.shape].fields.iter().enumerate() {
                if want.is_none_or(|t| t == f.ty) && (write || obj.ready[k]) && !(change && obj.roots & self.frozen_roots != 0) { fits.push((o, k)) }
            }
        }
        // Not promised: the elements of a vector whose words are not to change.
        let vectors: Vec<Vector> = self.vectors.iter().copied().filter(|v| want.is_none_or(|t| t == v.ty)).collect();
        if !vectors.is_empty() && self.r.one_in(2) {
            let v = self.r.pick(&vectors);
            let len = self.word(v, 2);
            let (i, safe) = self.index(len, None);
            if !safe || self.r.one_in(2) { let pos = self.pos(); self.push(Inst::Bounds { index: i, len, pos }); }
            let base = self.word(v, 0);
            return Some((self.at(base, i, v.ty.size()), 0, v.ty));
        }
        let slices: Vec<Slice> = self.slices.iter().copied().filter(|s| want.is_none_or(|t| t == s.ty)).collect();
        if !slices.is_empty() && (fits.is_empty() || self.r.one_in(3)) {
            let s = self.r.pick(&slices);
            let (base, len) = (self.get(s.addr), self.get(s.len));
            let (a, o) = self.element(base, 0, s.ty.size(), len, None);
            return Some((a, o, s.ty));
        }
        if fits.is_empty() { return None }
        let (o, k) = self.r.pick(&fits);
        let f = self.shapes[self.objs[o].shape].fields[k].clone();
        let base = self.address(self.objs[o].base);
        if f.count == 1 {
            if write { self.objs[o].ready[k] = true }
            let (a, o) = self.plus(base, f.off);
            return Some((a, o, f.ty));
        }
        let len = self.konst(Ty::Usize, f.count as u64);
        let (a, o) = self.element(base, f.off, f.stride, len, Some(f.count));
        Some((a, o, f.ty))
    }
    /// Part of an integer in memory, as another type.
    /// Never of a Usize, or as one: the optimizer relies on those being read
    /// only where they were written, as the contract says of every type.
    fn piece(&mut self, ty: Ty, change: bool) -> Option<(Value, i32)> {
        if !ty.is_int() || ty == Ty::Usize { return None }
        let mut fits = vec![];
        for o in self.objs.iter().filter(|o| !change || o.roots & self.frozen_roots == 0) {
            for (k, f) in self.shapes[o.shape].fields.iter().enumerate() {
                if f.dense() && f.ty.is_int() && f.ty != Ty::Usize && f.ty != ty && f.ty.size() >= ty.size() && o.ready[k] { fits.push((o.base, f.off, f.count * f.ty.size() / ty.size())) }
            }
        }
        if fits.is_empty() { return None }
        let (base, off, n) = self.r.pick(&fits);
        let base = self.address(base);
        let k = self.r.below(n as usize) as u32;
        Some(self.plus(base, off + k * ty.size()))
    }
    fn load(&mut self, ty: Ty) -> Option<Value> {
        if self.r.one_in(10) && let Some((addr, off)) = self.piece(ty, false) { return Some(self.push(Inst::Load { ty, addr, off })) }
        let (addr, off, ty) = self.cell(Some(ty), false, false)?;
        Some(self.push(Inst::Load { ty, addr, off }))
    }
    fn store(&mut self) {
        // The value first: the place may count as written once it is chosen.
        let ty = self.any();
        let v = self.expr(ty, 2);
        if self.r.one_in(10) && let Some((addr, off)) = self.piece(ty, true) { self.push(Inst::Store { ty, addr, off, a: v }); return }
        // Often what was there, changed.
        let (any, written) = (self.r.one_in(2), self.objs.iter().all(Obj::full));
        if let Some((addr, off, ty)) = self.cell(Some(ty), any, true) {
            let a = if ty.is_int() && self.r.one_in(3) && written {
                let old = self.push(Inst::Load { ty, addr, off });
                self.bin(BinOp::Add, ty, old, v, false)
            } else { v };
            self.push(Inst::Store { ty, addr, off, a });
        }
    }
    /// Write some or all fields.
    fn fill(&mut self, base: Base, shape: usize, skip: usize) -> Vec<bool> {
        let s = self.shapes[shape].clone();
        if skip == 0 && self.r.one_in(6) {
            let (a, zero, n) = (self.address(base), self.konst(Ty::I32, 0), self.konst(Ty::Usize, s.size as u64));
            self.push(Inst::CallC { f: CFn::Memset, args: vec![a, zero, n] });
            return vec![true; s.fields.len()];
        }
        s.fields.iter().map(|f| {
            if skip > 0 && self.r.one_in(skip) { return false }
            for i in 0..f.count {
                let v = if f.count > 8 { self.konst(f.ty, i as u64 & 1) } else { self.leaf(f.ty) };
                let a = self.address(base);
                let (addr, off) = self.plus(a, f.off + i * f.stride);
                self.push(Inst::Store { ty: f.ty, addr, off, a: v });
            }
            true
        }).collect()
    }
    fn object(&mut self) { let shape = self.r.below(self.shapes.len()); self.object_of(shape, false) }
    fn object_of(&mut self, shape: usize, full: bool) {
        let s = self.shapes[shape].clone();
        let heap = self.r.one_in(8);
        let base = if heap {
            let n = self.konst(Ty::Usize, s.size as u64);
            let p = if self.r.one_in(2) { self.push(Inst::CallC { f: CFn::Malloc, args: vec![n] }) } else { let one = self.konst(Ty::Usize, 1); self.push(Inst::CallC { f: CFn::Calloc, args: vec![n, one] }) };
            let l = self.local(Ty::Usize);
            self.set(l, p);
            Base::Local(l)
        } else if let Some(i) = self.spare.iter().position(|&i| { let t = self.f.slots[i as usize]; t.size >= s.size && t.align >= s.align }) && self.r.one_in(2) {
            Base::Slot(self.spare.remove(i))
        } else {
            self.f.slots.push(Slot { size: s.size, align: s.align });
            Base::Slot(self.f.slots.len() as u32 - 1)
        };
        let from: Vec<usize> = (0..self.objs.len()).filter(|&o| self.objs[o].shape == shape).collect();
        let ready = if !full && !from.is_empty() && self.r.one_in(3) {
            // Undefined parts are copied too.
            let o = self.r.pick(&from);
            let ready = self.objs[o].ready.clone();
            self.copy(base, self.objs[o].base, &s);
            ready
        } else { let skip = if full { 0 } else { self.r.pick(&[0, 0, 1, 3]) }; self.fill(base, shape, skip) };
        let roots = self.new_root();
        self.objs.push(Obj { base, shape, ready, heap, roots });
    }
    fn copy(&mut self, to: Base, from: Base, s: &Shape) {
        let (to, from) = (self.address(to), self.address(from));
        self.push(Inst::Copy { to, from, size: s.size, align: s.align });
    }
    /// Another name for one of two objects.
    fn alias(&mut self) {
        let full: Vec<usize> = (0..self.objs.len()).filter(|&o| self.objs[o].full()).collect();
        if full.is_empty() { return }
        let x = self.r.pick(&full);
        let shape = self.objs[x].shape;
        let same: Vec<usize> = full.into_iter().filter(|&o| self.objs[o].shape == shape).collect();
        let y = self.r.pick(&same);
        let roots = self.objs[x].roots | self.objs[y].roots;
        let l = self.local(Ty::Usize);
        let a = self.address(self.objs[x].base);
        self.set(l, a);
        if self.r.one_in(2) {
            let cond = self.expr(Ty::Bool, 1);
            let (then, join) = (self.block(), self.block());
            self.branch(cond, then, join);
            self.begin(then);
            let a = self.address(self.objs[y].base);
            self.set(l, a);
            self.jump(join);
            self.begin(join);
        }
        if self.r.one_in(if self.dense { 2 } else { 3 }) {
            // By way of memory, which may itself have two names.
            let p = if self.r.one_in(2) { let n = self.konst(Ty::Usize, 8); self.push(Inst::CallC { f: CFn::Malloc, args: vec![n] }) } else {
                self.f.slots.push(Slot { size: 8, align: 8 });
                self.address(Base::Slot(self.f.slots.len() as u32 - 1))
            };
            let a = self.get(l);
            self.push(Inst::Store { ty: Ty::Usize, addr: p, off: 0, a });
            let q = if self.r.one_in(2) { self.set(l, p); self.get(l) } else { p };
            let q = if self.r.one_in(2) {
                // To where nobody can tell what is there.
                let n = self.konst(Ty::Usize, 8);
                let to = self.push(Inst::CallC { f: CFn::Malloc, args: vec![n] });
                self.push(Inst::CallC { f: CFn::Memcpy, args: vec![to, q, n] });
                to
            } else { q };
            self.declare();
            let v = self.push(Inst::Load { ty: Ty::Usize, addr: q, off: 0 });
            self.set(l, v);
        }
        self.objs.push(Obj { base: Base::Local(l), shape, ready: vec![true; self.shapes[shape].fields.len()], heap: false, roots });
    }
    fn memory(&mut self) {
        if self.dense && self.r.one_in(8) { return self.alias() }
        match self.r.below(18) {
            12..=14 => self.vector_work(),
            15 => { let n = self.text(); if let Some((addr, len)) = n { self.show(addr, len) } }
            0 | 1 => self.object(),
            2 => self.alias(),
            3 | 4 => {
                // Copy one object over another, or part of an array over another part.
                if self.objs.is_empty() { return self.object() }
                let x = self.r.below(self.objs.len());
                let shape = self.objs[x].shape;
                if self.objs[x].roots & self.frozen_roots != 0 { return }
                let same: Vec<usize> = (0..self.objs.len()).filter(|&o| self.objs[o].shape == shape).collect();
                let y = self.r.pick(&same);
                let s = self.shapes[shape].clone();
                let k = self.r.below(s.fields.len());
                let f = &s.fields[k];
                if f.count >= 2 && f.dense() && self.objs[x].ready[k] && self.r.one_in(2) {
                    let half = f.count / 2;
                    let base = self.address(self.objs[x].base);
                    let (a, b) = (self.konst(Ty::Usize, f.off as u64), self.konst(Ty::Usize, (f.off + half * f.ty.size()) as u64));
                    let (a, b) = (self.bin(BinOp::Add, Ty::Usize, base, a, false), self.bin(BinOp::Add, Ty::Usize, base, b, false));
                    let (to, from) = if self.r.one_in(2) { (a, b) } else { (b, a) };
                    self.push(Inst::Copy { to, from, size: half * f.ty.size(), align: f.ty.size() });
                    return;
                }
                // Undefined fields spread to other names of the same object.
                if !self.objs[y].full() { return }
                self.objs[x].ready = self.objs[y].ready.clone();
                self.copy(self.objs[x].base, self.objs[y].base, &s);
            }
            5 => self.sum(),
            6 => {
                let s = self.str(["bytes", "", "né"][self.f.strs.len() % 3]);
                let n = self.f.strs[s as usize].len() as u64;
                let (addr, len) = (self.text_at(s), self.konst(Ty::Usize, n));
                self.push(Inst::PrintBytes { addr, len });
                if n == 0 { return }
                let i = self.leaf(Ty::Usize);
                let i = self.bin(BinOp::Rem, Ty::Usize, i, len, true);
                let addr = self.bin(BinOp::Add, Ty::Usize, addr, i, false);
                let a = self.push(Inst::Load { ty: Ty::U8, addr, off: 0 });
                self.push(Inst::PrintVal { ty: Ty::U8, a });
            }
            7 => {
                // Compare the bytes of two arrays of integers.
                let mut fits = vec![];
                for o in &self.objs { for (k, f) in self.shapes[o.shape].fields.iter().enumerate() { if f.ty.is_int() && f.dense() && o.ready[k] { fits.push((o.base, f.off, f.count * f.ty.size())) } } }
                if fits.is_empty() { return }
                let (x, y) = (self.r.pick(&fits), self.r.pick(&fits));
                let side = |g: &mut Self, (b, off, _): (Base, u32, u32)| { let (a, k) = (g.address(b), g.konst(Ty::Usize, off as u64)); g.bin(BinOp::Add, Ty::Usize, a, k, false) };
                let (a, b) = (side(self, x), side(self, y));
                let n = self.konst(Ty::Usize, x.2.min(y.2) as u64);
                let c = self.push(Inst::CallC { f: CFn::Memcmp, args: vec![a, b, n] });
                let zero = self.konst(Ty::I32, 0);
                let a = self.cmp(CmpOp::Lt, Ty::I32, c, zero);
                self.push(Inst::PrintVal { ty: Ty::Bool, a });
            }
            _ => self.store(),
        }
    }
    /// A loop over an array or slice, with or without writing to it.
    fn sum(&mut self) {
        #[derive(Clone, Copy)]
        enum From { Base(Base), Slice(Slice), Vector(Vector) }
        let mut fits = vec![];
        for o in &self.objs { for (k, f) in self.shapes[o.shape].fields.iter().enumerate() { if f.count > 1 && o.ready[k] { fits.push((From::Base(o.base), f.off, f.ty, f.count, f.stride, o.roots & self.frozen_roots == 0)) } } }
        for s in &self.slices { fits.push((From::Slice(*s), 0, s.ty, 0, s.ty.size(), true)) }
        for v in &self.vectors { fits.push((From::Vector(*v), 0, v.ty, 0, v.ty.size(), true)) }
        if fits.is_empty() { return }
        let (from, off, ty, count, stride, change) = self.r.pick(&fits);
        let (i, total) = (self.local(Ty::Usize), self.local(ty));
        let (zero, first) = (self.konst(Ty::Usize, 0), self.leaf(ty));
        self.set(i, zero);
        self.set(total, first);
        let (head, body, exit) = (self.block(), self.block(), self.block());
        self.jump(head);
        self.depth += 1;
        self.begin(head);
        let limit = |g: &mut Self| match from { From::Slice(s) => g.get(s.len), From::Vector(v) => g.word(v, 2), From::Base(_) => g.konst(Ty::Usize, count as u64) };
        let (x, n) = (self.get(i), limit(self));
        let cond = self.cmp(CmpOp::Lt, Ty::Usize, x, n);
        self.end(Term::Branch { cond, then: BlockId(body as u32), els: BlockId(exit as u32) });
        self.begin(body);
        let (x, n, pos) = (self.get(i), limit(self), self.pos());
        self.push(Inst::Bounds { index: x, len: n, pos });
        let b = match from { From::Base(b) => self.address(b), From::Slice(s) => self.get(s.addr), From::Vector(v) => self.word(v, 0) };
        let a = self.at(b, x, stride);
        let v = self.push(Inst::Load { ty, addr: a, off: off as i32 });
        let t = self.get(total);
        let new = if ty == Ty::Bool { self.bin(BinOp::Xor, ty, t, v, false) } else { self.bin(BinOp::Add, ty, t, v, false) };
        self.set(total, new);
        // `w` is made before the address is used, and cannot make the vector grow.
        if change && self.r.one_in(3) { let w = self.expr(ty, 1); self.push(Inst::Store { ty, addr: a, off: off as i32, a: w }); }
        else if change && self.r.one_in(3) { self.push(Inst::Store { ty, addr: a, off: off as i32, a: new }); }
        // Something else that changes while the loop goes on.
        let others: Vec<Vector> = self.vectors.iter().copied().filter(|v| self.may_grow(*v)).collect();
        if !others.is_empty() && count > 0 && count < 20 && self.r.one_in(3) { let v = self.r.pick(&others); let a = if v.ty == ty { self.get(total) } else { self.leaf(v.ty) }; self.grow(v, a) }
        let (x, one) = (self.get(i), self.konst(Ty::Usize, 1));
        let next = self.bin(BinOp::Add, Ty::Usize, x, one, true);
        self.set(i, next);
        self.jump(head);
        self.depth -= 1;
        self.begin(exit);
        self.scope.push(total);
    }

    // ------------------------------------------------------------ Vectors

    fn new_root(&mut self) -> u32 { self.root = (self.root + 1).min(31); 1 << self.root }
    fn may_grow(&self, v: Vector) -> bool { v.roots & self.frozen_roots == 0 }
    /// Element `i` of size `stride`.
    fn at(&mut self, base: Value, i: Value, stride: u32) -> Value {
        let k = self.konst(Ty::Usize, stride as u64);
        let y = self.bin(BinOp::Mul, Ty::Usize, i, k, false);
        self.bin(BinOp::Add, Ty::Usize, base, y, false)
    }
    /// The address, capacity or length of a vector.
    fn word(&mut self, v: Vector, k: u32) -> Value {
        match v.words {
            Words::Locals(l) => self.get(l[k as usize]),
            Words::At(b) => { let a = self.address(b); let (addr, off) = self.plus(a, k * 8); self.push(Inst::Load { ty: Ty::Usize, addr, off }) }
        }
    }
    fn set_word(&mut self, v: Vector, k: u32, a: Value) {
        match v.words {
            Words::Locals(l) => self.set(l[k as usize], a),
            Words::At(b) => { let p = self.address(b); let (addr, off) = self.plus(p, k * 8); self.push(Inst::Store { ty: Ty::Usize, addr, off, a }); }
        }
    }
    /// Add an element, in the way the library does.
    fn grow(&mut self, v: Vector, a: Value) {
        let size = v.ty.size() as u64;
        let hold = self.local(v.ty);
        self.set(hold, a);
        let (len, cap) = (self.word(v, 2), self.word(v, 1));
        let c = self.cmp(CmpOp::Eq, Ty::Usize, len, cap);
        let (more, on) = (self.block(), self.block());
        self.branch(c, more, on);
        self.begin(more);
        let (cap, two, k) = (self.word(v, 1), self.konst(Ty::Usize, 2), self.konst(Ty::Usize, 1));
        let twice = self.bin(BinOp::Mul, Ty::Usize, cap, two, false);
        let new = self.bin(BinOp::Add, Ty::Usize, twice, k, false);
        let k = self.konst(Ty::Usize, size);
        let bytes = self.bin(BinOp::Mul, Ty::Usize, new, k, false);
        let old = self.word(v, 0);
        let addr = if self.r.one_in(2) { self.push(Inst::CallC { f: CFn::Realloc, args: vec![old, bytes] }) } else {
            let addr = self.push(Inst::CallC { f: CFn::Malloc, args: vec![bytes] });
            let k = self.konst(Ty::Usize, size);
            let n = self.bin(BinOp::Mul, Ty::Usize, cap, k, false);
            self.push(Inst::CallC { f: CFn::Memcpy, args: vec![addr, old, n] });
            self.push(Inst::CallC { f: CFn::Free, args: vec![old] });
            addr
        };
        self.set_word(v, 0, addr);
        self.set_word(v, 1, new);
        self.jump(on);
        self.begin(on);
        let (base, len) = (self.word(v, 0), self.word(v, 2));
        let (addr, a) = (self.at(base, len, size as u32), self.get(hold));
        self.push(Inst::Store { ty: v.ty, addr, off: 0, a });
        let (len, one) = (if self.r.one_in(2) { len } else { self.word(v, 2) }, self.konst(Ty::Usize, 1));
        let len = self.bin(BinOp::Add, Ty::Usize, len, one, false);
        self.set_word(v, 2, len);
    }
    /// Room for `n` elements, the first of which are there already.
    fn fill_words(&mut self, v: Vector, n: Value, zeros: bool) {
        let size = self.konst(Ty::Usize, v.ty.size() as u64);
        let addr = if zeros { self.push(Inst::CallC { f: CFn::Calloc, args: vec![n, size] }) } else {
            let n = self.bin(BinOp::Mul, Ty::Usize, n, size, false);
            self.push(Inst::CallC { f: CFn::Malloc, args: vec![n] })
        };
        self.set_word(v, 0, addr);
        self.set_word(v, 1, n);
        let len = if zeros { n } else { self.konst(Ty::Usize, 0) };
        self.set_word(v, 2, len);
    }
    fn vector(&mut self) { let (ty, memory) = (self.any(), self.r.one_in(2)); self.vector_of(ty, memory) }
    fn vector_of(&mut self, ty: Ty, memory: bool) {
        let words = if !memory { Words::Locals([self.local(Ty::Usize), self.local(Ty::Usize), self.local(Ty::Usize)]) } else {
            self.f.slots.push(Slot { size: 24, align: 8 });
            Words::At(Base::Slot(self.f.slots.len() as u32 - 1))
        };
        let v = Vector { words, ty, own: true, roots: self.new_root() };
        match self.r.below(3) {
            0 => { let zero = self.konst(Ty::Usize, 0); for k in 0..3 { self.set_word(v, k, zero) } }
            1 => { let n = self.r.below(6) as u64; let n = self.konst(Ty::Usize, n); let zeros = self.r.one_in(2); self.fill_words(v, n, zeros) }
            _ => { let (n, m) = (self.leaf(Ty::Usize), self.konst(Ty::Usize, 7)); let n = self.bin(BinOp::And, Ty::Usize, n, m, false); let zeros = !self.r.one_in(4); self.fill_words(v, n, zeros) }
        }
        self.vectors.push(v);
        if self.r.one_in(2) { self.pushes(v) }
    }
    /// A loop that adds elements.
    fn pushes(&mut self, v: Vector) {
        let i = self.local(Ty::Usize);
        let zero = self.konst(Ty::Usize, 0);
        self.set(i, zero);
        let turns = self.r.below(7) as u64;
        let (head, body, exit) = (self.block(), self.block(), self.block());
        self.jump(head);
        self.depth += 1;
        self.begin(head);
        let (x, n) = (self.get(i), self.konst(Ty::Usize, turns));
        let cond = self.cmp(CmpOp::Lt, Ty::Usize, x, n);
        self.end(Term::Branch { cond, then: BlockId(body as u32), els: BlockId(exit as u32) });
        self.begin(body);
        let a = if v.ty.is_int() && self.r.one_in(2) { let a = self.get(i); self.push(Inst::Cast { from: Ty::Usize, to: v.ty, a }) } else { self.expr(v.ty, 1) };
        self.grow(v, a);
        let (x, one) = (self.get(i), self.konst(Ty::Usize, 1));
        let x = self.bin(BinOp::Add, Ty::Usize, x, one, true);
        self.set(i, x);
        self.jump(head);
        self.depth -= 1;
        self.begin(exit);
    }
    /// Vectors in a vector: make them, then go over all their elements.
    fn matrix(&mut self) {
        let (ty, u) = (self.r.pick(&[Ty::F64, Ty::I32, Ty::Usize, Ty::U8]), Ty::Usize);
        let (rows, columns) = (1 + self.r.below(4) as u64, 1 + self.r.below(4) as u64);
        let k = self.konst(u, rows * 24);
        let p = self.push(Inst::CallC { f: CFn::Malloc, args: vec![k] });
        let outer = self.local(u);
        self.set(outer, p);
        let row = Vector { words: Words::At(Base::Local(self.local(u))), ty, own: false, roots: self.new_root() };
        let Words::At(Base::Local(at)) = row.words else { return };
        let (i, j, sum) = (self.local(u), self.local(u), self.local(ty));
        let first = self.leaf(ty);
        self.set(sum, first);
        for work in [false, true] {
            // `while i < rows { .. }`, and in it `while j < row.len() { .. }`.
            let (zero, heads, bodies, exits) = (self.konst(u, 0), [self.block(), self.block()], [self.block(), self.block()], [self.block(), self.block()]);
            self.set(i, zero);
            self.jump(heads[0]);
            self.depth += 1;
            self.begin(heads[0]);
            let (x, n) = (self.get(i), self.konst(u, rows));
            let cond = self.cmp(CmpOp::Lt, u, x, n);
            self.end(Term::Branch { cond, then: BlockId(bodies[0] as u32), els: BlockId(exits[0] as u32) });
            self.begin(bodies[0]);
            let find = |g: &mut Self| {
                let (x, n, pos) = (g.get(i), g.konst(u, rows), g.pos());
                g.push(Inst::Bounds { index: x, len: n, pos });
                let base = g.get(outer);
                let a = g.at(base, x, 24);
                g.set(at, a);
            };
            find(self);
            if !work { let n = self.konst(u, columns); self.fill_words(row, n, true) } else {
                let zero = self.konst(u, 0);
                self.set(j, zero);
                self.jump(heads[1]);
                self.depth += 1;
                self.begin(heads[1]);
                let (y, n) = (self.get(j), self.word(row, 2));
                let cond = self.cmp(CmpOp::Lt, u, y, n);
                self.end(Term::Branch { cond, then: BlockId(bodies[1] as u32), els: BlockId(exits[1] as u32) });
                self.begin(bodies[1]);
                find(self);
                let (y, n, pos) = (self.get(j), self.word(row, 2), self.pos());
                self.push(Inst::Bounds { index: y, len: n, pos });
                let base = self.word(row, 0);
                let addr = self.at(base, y, ty.size());
                let v = self.push(Inst::Load { ty, addr, off: 0 });
                let t = self.get(sum);
                let new = self.bin(BinOp::Add, ty, v, t, false);
                self.set(sum, new);
                if self.r.one_in(2) { let a = if self.r.one_in(2) { new } else { let (a, i) = (self.leaf(ty), self.get(i)); if ty == u { self.bin(BinOp::Add, u, i, a, false) } else { a } }; self.push(Inst::Store { ty, addr, off: 0, a }); }
                let (y, one) = (self.get(j), self.konst(u, 1));
                let y = self.bin(BinOp::Add, u, y, one, true);
                self.set(j, y);
                self.jump(heads[1]);
                self.depth -= 1;
                self.begin(exits[1]);
            }
            let (x, one) = (self.get(i), self.konst(u, 1));
            let x = self.bin(BinOp::Add, u, x, one, true);
            self.set(i, x);
            self.jump(heads[0]);
            self.depth -= 1;
            self.begin(exits[0]);
        }
        self.scope.push(sum);
        // One of the rows goes on as a vector.
        let (x, n) = (self.leaf(u), self.konst(u, rows));
        let x = self.bin(BinOp::Rem, u, x, n, true);
        let base = self.get(outer);
        let a = self.at(base, x, 24);
        self.set(at, a);
        self.vectors.push(row);
    }
    fn vector_work(&mut self) {
        if self.vectors.is_empty() || self.vectors.len() < 4 && self.r.one_in(4) { return if self.r.one_in(5) { self.matrix() } else { self.vector() } }
        let v = self.r.pick(&self.vectors);
        if !self.may_grow(v) { return self.sum() }
        match self.r.below(8) {
            0 => self.pushes(v),
            1 => {
                // Fewer elements.
                let (n, one) = (self.word(v, 2), self.konst(Ty::U64, 1));
                let n = self.bin(BinOp::Shr, Ty::Usize, n, one, false);
                self.set_word(v, 2, n);
            }
            2 => {
                // Exchange two vectors whose words are in memory.
                let fits: Vec<(Base, Vector)> = self.vectors.iter().filter(|w| w.ty == v.ty && self.may_grow(**w)).filter_map(|w| if let Words::At(b) = w.words { Some((b, *w)) } else { None }).collect();
                if fits.is_empty() { return }
                let ((a, x), (b, y)) = (self.r.pick(&fits), self.r.pick(&fits));
                // Roots tell apart what is certainly not the same.
                if a != b && x.roots & y.roots != 0 { return }
                self.f.slots.push(Slot { size: 24, align: 8 });
                let t = Base::Slot(self.f.slots.len() as u32 - 1);
                for (to, from) in [(t, a), (a, b), (b, t)] {
                    let (to, from) = (self.address(to), self.address(from));
                    self.push(Inst::Copy { to, from, size: 24, align: 8 });
                }
            }
            3 => self.sum(),
            _ => { let a = self.expr(v.ty, 2); self.grow(v, a) }
        }
    }

    // ------------------------------------------------------------ Text

    /// The text of some value: address and length.
    fn text(&mut self) -> Option<(Value, Value)> {
        let digits = self.r.one_in(4).then(|| self.r.below(20) as u32);
        let ty = if digits.is_some() { Ty::F64 } else { self.any() };
        let a = self.expr(ty, 1);
        let size = FORMAT_ROOM + digits.unwrap_or(0);
        let buf = if self.r.one_in(3) {
            let n = self.konst(Ty::Usize, size as u64);
            self.push(Inst::CallC { f: CFn::Malloc, args: vec![n] })
        } else {
            self.f.slots.push(Slot { size, align: 1 });
            self.push(Inst::SlotAddr(SlotId(self.f.slots.len() as u32 - 1)))
        };
        let debug = self.r.one_in(2);
        let first = self.konst(Ty::U8, b'#' as u64);
        if self.r.one_in(2) { self.push(Inst::Store { ty: Ty::U8, addr: buf, off: 0, a: first }); }
        let len = self.push(match digits { Some(digits) => Inst::FormatFixed { a, digits, buf }, None => Inst::Format { ty, a, debug, buf } });
        // It is never empty.
        match self.r.below(4) {
            0 => { self.push(Inst::Store { ty: Ty::U8, addr: buf, off: 0, a: first }); }
            1 => { let a = self.push(Inst::Load { ty: Ty::U8, addr: buf, off: 0 }); self.push(Inst::PrintVal { ty: Ty::U8, a }); }
            _ => {}
        }
        Some((buf, len))
    }
    fn show(&mut self, addr: Value, len: Value) {
        if self.r.one_in(2) { self.push(Inst::PrintBytes { addr, len }); return }
        let two = self.konst(Ty::I32, 2);
        let a = self.push(Inst::CallC { f: CFn::Write, args: vec![two, addr, len] });
        self.push(Inst::PrintVal { ty: Ty::I64, a });
    }
    /// End the program from inside.
    fn stop(&mut self) {
        if self.r.one_in(3) { let code = self.expr(Ty::I32, 1); self.push(Inst::CallC { f: CFn::Exit, args: vec![code] }); }
        else if let Some((addr, len)) = self.text() {
            if self.r.one_in(3) { self.show(addr, len) }
            let pos = self.pos();
            self.push(Inst::PanicBytes { addr, len, pos });
        }
        // Whatever follows never runs.
        if self.r.one_in(3) { self.statement(0) }
        self.end(Term::Unreachable);
    }
    /// Call a function for what it does to its arguments, which are made if needed.
    fn work(&mut self) {
        let k = self.r.below(self.sigs.len());
        let mut used = vec![];
        for (p, kept) in self.sigs[k].params.clone().into_iter().zip(self.sigs[k].kept.clone()) {
            // As many of a kind as there are parameters, now and then more.
            let there = match p {
                Param::Ref(s) | Param::Out(s) => self.objs.iter().filter(|o| o.shape == s && (o.full() || p == Param::Out(s)) && (kept == Some(false) || o.roots & self.frozen_roots == 0)).count(),
                Param::Vector(ty) => self.vectors.iter().filter(|v| v.ty == ty && matches!(v.words, Words::At(_)) && (kept == Some(false) || self.may_grow(**v))).count(),
                Param::Slice(ty) => self.vectors.iter().filter(|v| v.ty == ty).count() + self.slices.iter().filter(|s| s.ty == ty).count(),
                Param::Val(_) => continue,
            };
            used.push(p);
            if there >= used.iter().filter(|u| **u == p).count() + self.r.below(2) { continue }
            match p { Param::Ref(s) | Param::Out(s) => self.object_of(s, true), Param::Vector(ty) => self.vector_of(ty, true), Param::Slice(ty) => self.vector_of(ty, false), Param::Val(_) => {} }
        }
        for _ in 0..4 {
            let Some(args) = self.arguments(k, 1) else { continue };
            let ret = self.sigs[k].ret;
            let v = self.call(k as u32, args, ret);
            if ret != Ty::Unit { let l = self.local(ret); self.set(l, v); self.scope.push(l) }
            return;
        }
    }
    /// Arguments for a call, if there is something for every parameter.
    fn arguments(&mut self, k: usize, d: usize) -> Option<Vec<Value>> {
        let params = self.sigs[k].params.clone();
        let mut out = vec![];
        let mut filled = vec![];
        let mut uses = vec![];
        for (i, p) in params.into_iter().enumerate() {
            let how = match self.sigs[k].kept[i] { Some(true) => Use::Unique, Some(false) => Use::Read, None => Use::Write };
            match p {
                Param::Val(ty) => out.push(self.expr(ty, d)),
                Param::Ref(s) | Param::Out(s) => {
                    let fits: Vec<usize> = (0..self.objs.len()).filter(|&o| self.objs[o].shape == s && (p == Param::Out(s) || self.objs[o].full())).collect();
                    if fits.is_empty() { return None }
                    let o = self.r.pick(&fits);
                    if p == Param::Out(s) { filled.push(o) }
                    uses.push((self.objs[o].roots, how));
                    out.push(self.address(self.objs[o].base));
                }
                Param::Vector(ty) => {
                    let fits: Vec<(Base, u32)> = self.vectors.iter().filter(|v| v.ty == ty).filter_map(|v| if let Words::At(b) = v.words { Some((b, v.roots)) } else { None }).collect();
                    if fits.is_empty() { return None }
                    let (b, roots) = self.r.pick(&fits);
                    uses.push((roots, how));
                    out.push(self.address(b));
                }
                Param::Slice(ty) => {
                    let vectors: Vec<Vector> = self.vectors.iter().copied().filter(|v| v.ty == ty).collect();
                    if !vectors.is_empty() && self.r.one_in(2) {
                        let v = self.r.pick(&vectors);
                        uses.push((v.roots, Use::Elements));
                        out.extend([self.word(v, 0), self.word(v, 2)]);
                        continue;
                    }
                    let own: Vec<Slice> = self.slices.iter().copied().filter(|s| s.ty == ty).collect();
                    if !own.is_empty() && self.r.one_in(2) { let s = self.r.pick(&own); uses.push((UNKNOWN, Use::Write)); out.extend([self.get(s.addr), self.get(s.len)]); continue }
                    let mut fits = vec![];
                    for o in &self.objs { for (k, f) in self.shapes[o.shape].fields.iter().enumerate() { if f.ty == ty && f.dense() && o.ready[k] { fits.push((o.base, f.off, f.count, o.roots)) } } }
                    if fits.is_empty() { return None }
                    let (base, off, n, roots) = self.r.pick(&fits);
                    uses.push((roots, Use::Write));
                    let (a, off) = (self.address(base), self.konst(Ty::Usize, off as u64));
                    let n = if self.r.one_in(4) { self.r.below(n as usize + 1) as u64 } else { n as u64 };
                    out.extend([self.bin(BinOp::Add, Ty::Usize, a, off, false), self.konst(Ty::Usize, n)]);
                }
            }
        }
        if !agree(&uses, self.frozen_roots) { return None }
        for o in filled { self.objs[o].ready.fill(true) }
        Some(out)
    }
    /// What is known of memory, to return to after code that may not run.
    fn save(&self) -> Known { (self.objs.iter().map(|o| o.ready.clone()).collect(), self.vectors.len()) }
    fn restore(&mut self, (to, vectors): Known) {
        while self.vectors.len() > vectors {
            let Some(v) = self.vectors.pop() else { break };
            if v.own && !self.ended() && !self.r.one_in(4) { let p = self.word(v, 0); self.push(Inst::CallC { f: CFn::Free, args: vec![p] }); }
        }
        while self.objs.len() > to.len() {
            let Some(o) = self.objs.pop() else { break };
            if let Base::Slot(s) = o.base { self.spare.push(s) }
            if o.heap && !self.ended() { let p = self.address(o.base); self.push(Inst::CallC { f: CFn::Free, args: vec![p] }); }
        }
        for (o, r) in self.objs.iter_mut().zip(to) { o.ready = r }
    }

    fn divisor(&mut self, ty: Ty) -> Value {
        if self.r.one_in(8) { return self.expr(ty, 1) }
        let v = match self.r.below(4) { 0 => value(self.r, ty), 3 => 1 << self.r.below(7), 1 => self.r.below(20) as u64, _ => 2 + self.r.below(1000) as u64 };
        // Zero is rare enough to let programs go on.
        let v = if v == 0 && !self.r.one_in(4) { 7 } else { v };
        self.konst(ty, v)
    }

    fn declare(&mut self) {
        let ty = self.any();
        let v = self.expr(ty, 2);
        let l = self.local(ty);
        self.set(l, v);
        self.scope.push(l);
    }
    fn target(&mut self) -> Option<Local> {
        let fits: Vec<Local> = self.scope.iter().copied().filter(|l| !self.frozen.contains(l)).collect();
        (!fits.is_empty()).then(|| self.r.pick(&fits))
    }

    fn statements(&mut self, nest: usize) {
        let (scope, memory) = (self.scope.len(), self.save());
        for _ in 0..1 + self.r.below(6) {
            if self.budget == 0 || self.ended() { break }
            self.budget -= 1;
            self.statement(nest);
        }
        self.scope.truncate(scope);
        self.restore(memory);
    }

    fn statement(&mut self, nest: usize) {
        if !self.sigs.is_empty() && self.loops.len() < 2 && self.r.one_in(if self.dense { 6 } else { 30 }) { return self.work() }
        if self.r.one_in(12) { return self.choice() }
        if self.r.one_in(if self.dense { 2 } else { 4 }) { return self.memory() }
        match self.r.below(if nest == 0 { 10 } else { 15 }) {
            9 => self.idiom(),
            0 | 1 => self.declare(),
            2..=4 => if let Some(l) = self.target() { let v = self.expr(self.ty(l), 3); self.set(l, v) },
            5 => {
                if self.r.one_in(2) { let s = self.str(["a", "%d ", "ü", ""][self.f.strs.len() % 4]); self.push(Inst::PrintStr(s)); }
                else if self.r.one_in(6) { let (a, digits) = (self.expr(Ty::F64, 1), self.r.below(5) as u32); self.push(Inst::PrintFixed { a, digits }); }
                else { let ty = self.any(); let a = self.expr(ty, 1); self.push(Inst::PrintVal { ty, a }); }
            }
            6 => {
                // Exchange two locals, as values and through copies.
                let (Some(x), Some(y)) = (self.target(), self.target()) else { return };
                if self.ty(x) != self.ty(y) { return }
                let (a, b) = (self.get(x), self.get(y));
                self.set(x, b);
                self.set(y, a);
            }
            7 => {
                // Leave early.
                let cond = self.expr(Ty::Bool, 2);
                let (out, on) = (self.block(), self.block());
                self.branch(cond, out, on);
                self.begin(out);
                let memory = self.save();
                match (self.r.below(6), self.loops.last().copied()) {
                    (5, _) => self.stop(),
                    _ if self.recursive && self.r.one_in(2) => self.tail_call(),
                    (0 | 1, Some(l)) => self.jump(l.1),
                    (2, Some(l)) => self.jump(l.0),
                    (3, _) => { let (msg, pos) = (self.str("assertion failed: x"), self.pos()); self.end(Term::Panic { msg, pos }) }
                    _ => self.finish_fn(),
                }
                self.restore(memory);
                self.begin(on);
            }
            8 | 10 | 11 => {
                let ty = self.any();
                let small = self.r.one_in(2);
                let l = if small { self.target() } else { None };
                let cond = self.expr(Ty::Bool, 2);
                let (then, els, join) = (self.block(), self.block(), self.block());
                let one = self.r.one_in(2);
                self.branch(cond, then, if one { join } else { els });
                for b in if one { vec![then] } else { vec![then, els] } {
                    self.begin(b);
                    let memory = self.save();
                    if let Some(l) = l { let v = self.expr(self.ty(l), 1); self.set(l, v) }
                    else if small { let _ = self.expr(ty, 1); }
                    else if nest > 0 { self.statements(nest - 1) }
                    self.restore(memory);
                    self.jump(join);
                }
                self.begin(join);
            }
            _ => self.counted_loop(nest),
        }
    }

    /// Small branches, which can become selects: up to three tests one after
    /// another, each of which may lead to the end at once, and at last a
    /// variable that is changed or a store to a place that was just read.
    fn choice(&mut self) {
        let test = |g: &mut Self| {
            let ty = if g.r.one_in(8) { Ty::F64 } else { g.r.pick(&INTS) };
            let (a, op) = (g.leaf(ty), g.r.pick(&[CmpOp::Lt, CmpOp::Le, CmpOp::Eq, CmpOp::Ne, CmpOp::Gt]));
            let b = if g.r.one_in(2) { g.leaf(ty) } else { let v = value(g.r, ty); g.konst(ty, v) };
            g.cmp(op, ty, a, b)
        };
        if self.r.one_in(6) {
            // Is a number one more than another, and not 0?
            let n = self.leaf(Ty::Usize);
            let (n, one) = (if self.r.one_in(2) { n } else { self.push(Inst::Not { ty: Ty::Usize, a: n }) }, self.konst(Ty::Usize, 1));
            let next = self.bin(BinOp::Add, Ty::Usize, n, one, false);
            let l = self.local(Ty::Usize);
            self.set(l, next);
            let (zero, op) = (self.konst(Ty::Usize, 0), self.r.pick(&[CmpOp::Eq, CmpOp::Ne]));
            let cond = self.cmp(op, Ty::Usize, next, zero);
            let (then, els, join) = (self.block(), self.block(), self.block());
            self.branch(cond, then, els);
            for b in [then, els] {
                self.begin(b);
                let (n, zero) = (self.get(l), self.konst(Ty::Usize, 0));
                let a = self.cmp(CmpOp::Lt, Ty::Usize, zero, n);
                self.push(Inst::PrintVal { ty: Ty::Bool, a });
                self.jump(join);
            }
            return self.begin(join);
        }
        let ty = self.any();
        let mut place = None;
        let mut never = None;
        if self.r.one_in(8) {
            // Text cannot be written, so the last test must fail.
            let s = self.str("text");
            place = Some((self.text_at(s), self.r.below(4) as i32, Ty::U8));
            never = Some(self.local(Ty::U8));
        } else if !self.r.one_in(3) {
            // Mostly in objects, of which it is known that they can be written.
            let others = (!self.r.one_in(4)).then(|| (std::mem::take(&mut self.vectors), std::mem::take(&mut self.slices)));
            if others.is_some() && self.r.one_in(3) { self.object() }
            place = self.cell(Some(ty), false, true);
            if let Some((v, s)) = others { (self.vectors, self.slices) = (v, s) }
        }
        let there = place.map(|(addr, off, ty)| {
            let (at, old) = (self.local(Ty::Usize), self.local(ty));
            self.set(at, addr);
            let a = self.push(Inst::Load { ty, addr, off });
            self.set(old, a);
            if let Some(l) = never { self.set(l, a) }
            (at, off, old)
        });
        // Then what was read may not be there any more.
        if let Some((at, off, old)) = there && never.is_none() && self.r.one_in(4) {
            if self.r.one_in(2) { self.store() } else {
                let ty = self.ty(old);
                let (addr, a) = (self.get(at), self.leaf(ty));
                self.push(Inst::Store { ty, addr, off, a });
            }
        }
        let ty = there.map_or(ty, |t| self.ty(t.2));
        let out = self.local(ty);
        let v = self.leaf(ty);
        self.set(out, v);
        let join = self.block();
        let last = self.r.below(3);
        for k in 0..=last {
            let next = self.block();
            let cond = match never { Some(l) if k == last => { let (x, zero) = (self.get(l), self.konst(Ty::U8, 0)); self.cmp(CmpOp::Eq, Ty::U8, x, zero) } _ => test(self) };
            if self.r.one_in(2) || never.is_some() { self.branch(cond, next, join) } else { self.branch(cond, join, next) }
            self.begin(next);
        }
        let (x, y) = (self.get(there.map_or(out, |t| t.2)), self.leaf(ty));
        let v = match self.r.below(4) {
            0 => y,
            _ if ty == Ty::Bool => self.bin(BinOp::Xor, ty, x, y, false),
            _ => { let op = self.r.pick(&[BinOp::Add, BinOp::Sub]); self.bin(op, ty, x, y, false) }
        };
        match there {
            Some((at, off, _)) => { let addr = self.get(at); self.push(Inst::Store { ty, addr, off, a: v }); }
            None => self.set(out, v),
        }
        if self.r.one_in(4) { self.set(out, y) }
        self.jump(join);
        self.begin(join);
        self.scope.push(out);
    }

    /// Code whose checks depend on a relation between two variables: a guarded
    /// division, `y - x` after `x < y` or `x + 1 < y`, the middle of a range.
    fn idiom(&mut self) {
        let ty = self.r.pick(&INTS);
        let mut two = [Local(0); 2];
        for l in &mut two {
            let fits: Vec<Local> = self.scope.iter().copied().filter(|&l| self.ty(l) == ty).collect();
            if !fits.is_empty() && !self.r.one_in(4) { *l = self.r.pick(&fits); continue }
            let v = self.expr(ty, 1);
            *l = self.local(ty);
            self.set(*l, v);
            if self.r.one_in(2) { self.scope.push(*l) }
        }
        let [x, y] = two;
        let out = self.local(ty);
        let v = self.expr(ty, 1);
        self.set(out, v);
        let trap = !self.r.one_in(3);
        let kind = self.r.below(3);
        let (mut a, b) = (self.get(x), if kind == 0 { self.konst(ty, 0) } else { self.get(y) });
        if kind != 0 && self.r.one_in(2) {
            let c = self.r.pick(&[1, 1, 2, 7]);
            let c = self.konst(ty, c);
            let t = self.r.one_in(2);
            a = self.bin(BinOp::Add, ty, a, c, t);
        }
        let op = if kind == 0 { self.r.pick(&[CmpOp::Ne, CmpOp::Gt]) } else { self.r.pick(&[CmpOp::Lt, CmpOp::Lt, CmpOp::Le, CmpOp::Ne, CmpOp::Ge]) };
        let cond = if self.r.one_in(6) { self.expr(Ty::Bool, 1) } else { self.cmp(op, ty, a, b) };
        let (then, join) = (self.block(), self.block());
        self.branch(cond, then, join);
        self.begin(then);
        let (a, b) = (self.get(x), self.get(y));
        let v = if kind == 0 {
            let op = self.r.pick(&[BinOp::Div, BinOp::Rem]);
            self.bin(op, ty, b, a, true)
        } else {
            let exact = trap != self.r.one_in(4);
            let d = self.bin(BinOp::Sub, ty, b, a, exact);
            if kind == 1 { d } else {
                let by = self.r.below(3) as u64;
                let h = if self.r.one_in(2) { let k = self.konst(Ty::U64, by); self.bin(BinOp::Shr, ty, d, k, trap) } else { let k = self.konst(ty, by + 1); self.bin(BinOp::Div, ty, d, k, true) };
                if self.r.one_in(2) { self.bin(BinOp::Add, ty, a, h, trap) } else { self.bin(BinOp::Add, ty, h, a, trap) }
            }
        };
        self.set(out, v);
        self.jump(join);
        self.begin(join);
        self.scope.push(out);
    }

    fn counted_loop(&mut self, nest: usize) {
        let ty = self.r.pick(&INTS);
        let i = self.local(ty);
        let up = self.r.one_in(3) == false;
        let step = 1 + self.r.below(3) as u64;
        let turns = self.r.below(6) as u64;
        let near = self.r.one_in(6);
        // Start and limit, sometimes next to the end of the type.
        let (top, bottom) = if ty.is_signed() { (super::mask(ty) >> 1, (super::mask(ty) >> 1) + 1) } else { (super::mask(ty), 0) };
        let from = match (up, near) {
            (true, false) => self.r.below(4) as u64,
            (true, true) => top.wrapping_sub(turns * step),
            (false, false) => turns * step + self.r.below(4) as u64,
            (false, true) => bottom.wrapping_add(turns * step),
        };
        let to = if up { from.wrapping_add(turns * step) } else { from.wrapping_sub(turns * step) };
        let limit = self.local(ty);
        let v = self.konst(ty, from);
        let v = if self.r.one_in(3) {
            // A start that is not known: from or from + 1.
            let x = self.expr(Ty::Bool, 1);
            let x = self.push(Inst::Cast { from: Ty::Bool, to: ty, a: x });
            self.bin(BinOp::Add, ty, v, x, false)
        } else { v };
        self.set(i, v);
        let v = self.konst(ty, to);
        self.set(limit, v);
        self.scope.extend([i, limit]);
        self.frozen.extend([i, limit]);
        let fuel = self.local(Ty::U32);
        let v = self.konst(Ty::U32, 12);
        self.set(fuel, v);
        let (head, body, latch, exit) = (self.block(), self.block(), self.block(), self.block());
        // Sometimes the first turn is not tested.
        let first = if self.r.one_in(5) { body } else { head };
        let memory = self.save();
        self.jump(first);
        self.depth += 1;
        self.begin(head);
        let c = self.get(i);
        let hidden = self.r.one_in(2);
        let n = if hidden { self.get(limit) } else { self.konst(ty, to) };
        let op = if up { self.r.pick(&[CmpOp::Lt, CmpOp::Lt, CmpOp::Le, CmpOp::Ne]) } else { self.r.pick(&[CmpOp::Gt, CmpOp::Gt, CmpOp::Ge, CmpOp::Ne]) };
        let cond = if self.r.one_in(4) { let op = match op { CmpOp::Lt => CmpOp::Gt, CmpOp::Gt => CmpOp::Lt, CmpOp::Le => CmpOp::Ge, CmpOp::Ge => CmpOp::Le, o => o }; self.cmp(op, ty, n, c) } else { self.cmp(op, ty, c, n) };
        match self.r.below(4) {
            0 => {
                // `while a && b`
                let more = self.block();
                self.branch(cond, more, exit);
                self.begin(more);
                let c = self.expr(Ty::Bool, 1);
                self.branch(c, body, exit);
            }
            1 => { let b = self.expr(Ty::Bool, 1); let c = self.bin(BinOp::Or, Ty::Bool, cond, b, false); let c = self.bin(BinOp::And, Ty::Bool, c, cond, false); self.branch(c, body, exit) }
            _ => self.branch(cond, body, exit),
        }
        self.begin(body);
        self.loops.push((latch, exit));
        self.statements(nest - 1);
        self.loops.pop();
        self.jump(latch);
        self.begin(latch);
        let trap = self.r.one_in(2);
        let (c, s) = (self.get(i), self.konst(ty, step));
        let c = self.bin(if up { BinOp::Add } else { BinOp::Sub }, ty, c, s, trap);
        self.set(i, c);
        // Loops that go wrong end too.
        let (n, one) = (self.get(fuel), self.konst(Ty::U32, 1));
        {
            let n = self.bin(BinOp::Sub, Ty::U32, n, one, false);
            self.set(fuel, n);
            let zero = self.konst(Ty::U32, 0);
            let c = self.cmp(CmpOp::Ne, Ty::U32, n, zero);
            if self.r.one_in(3) { self.branch(c, head, exit) } else {
                let back = self.block();
                self.branch(c, back, exit);
                self.begin(back);
                self.jump(head);
            }
        }
        self.depth -= 1;
        self.frozen.truncate(self.frozen.len() - 2);
        self.begin(exit);
        self.restore(memory);
    }

    /// `return f(..)`, `return x + f(..)` and near misses, for this function.
    fn tail_call(&mut self) {
        let s = &self.sigs[self.f.sym.0 as usize];
        // Count the first integer down, or this would never end.
        let count = self.f.param_count as usize;
        let mut places = vec![];
        for (i, p) in s.params.iter().enumerate() { places.extend(std::iter::repeat_n(i, if let Param::Slice(_) = p { 2 } else { 1 })) }
        let ty = |i: usize| if let Param::Val(t) = s.params[places[i]] { t } else { Ty::Unit };
        let first = (0..count).find(|&i| ty(i).is_int());
        if let Some(i) = first {
            let (p, zero) = (self.get(Local(i as u32)), self.konst(ty(i), 0));
            let c = self.cmp(CmpOp::Eq, ty(i), p, zero);
            let (stop, on) = (self.block(), self.block());
            self.branch(c, stop, on);
            self.begin(stop);
            self.finish_fn();
            self.begin(on);
        }
        let mut uses = self.given.clone();
        let args = (0..count).map(|i| {
            let t = ty(i);
            if let Param::Ref(shape) | Param::Out(shape) = s.params[places[i]] && self.r.one_in(2) {
                // An object of this call, which the next one must not take for its own.
                let fits: Vec<(Base, u32)> = self.objs.iter().filter(|o| o.shape == shape && o.full()).map(|o| (o.base, o.roots)).collect();
                if !fits.is_empty() && s.params[places[i]] == Param::Ref(shape) {
                    let (b, roots) = self.r.pick(&fits);
                    let old = std::mem::replace(&mut uses[places[i]].0, roots);
                    if agree(&uses, self.frozen_roots) { return self.address(b) }
                    uses[places[i]].0 = old;
                }
            }
            if t == Ty::Unit { return self.get(Local(i as u32)) }
            let a = if Some(i) == first { self.get(Local(i as u32)) } else { self.leaf(t) };
            if !t.is_int() || Some(i) != first && self.r.one_in(3) { return a }
            let one = self.konst(Ty::U64, 1);
            self.bin(BinOp::Shr, t, a, one, false)
        }).collect();
        let other = ((s.ret.is_int() || s.ret == Ty::F64) && !self.r.one_in(3)).then(|| self.expr(s.ret, 1));
        let v = self.push(Inst::Call { caller: Default::default(), callee: self.f.sym, args, ret: s.ret });
        if s.ret == Ty::Unit { return self.end(Term::Return(None)) }
        let v = match other {
            Some(o) => {
                let op = self.r.pick(&[BinOp::Add, BinOp::Add, BinOp::Add, BinOp::Mul, BinOp::Sub]);
                let trap = s.ret != Ty::F64 && self.r.one_in(3);
                let (a, b) = if self.r.one_in(2) { (o, v) } else { (v, o) };
                self.bin(op, s.ret, a, b, trap)
            }
            None => v,
        };
        self.end(Term::Return(Some(v)));
    }

    /// Print or return something that depends on everything in scope.
    fn finish_fn(&mut self) {
        let mut h = self.konst(Ty::U64, 7);
        let mut add = |g: &mut Self, ty: Ty, v: Value| {
            if ty == Ty::F64 { g.push(Inst::PrintVal { ty, a: v }); return }
            let v = g.push(Inst::Cast { from: ty, to: Ty::U64, a: v });
            let k = g.konst(Ty::U64, 31);
            h = g.bin(BinOp::Mul, Ty::U64, h, k, false);
            h = g.bin(BinOp::Add, Ty::U64, h, v, false);
        };
        for l in self.scope.clone() {
            if self.r.one_in(4) { continue }
            let v = self.get(l);
            add(self, self.ty(l), v);
        }
        for o in self.objs.clone() {
            for (k, f) in self.shapes[o.shape].fields.iter().enumerate() {
                if !o.ready[k] || self.r.one_in(3) { continue }
                let base = self.address(o.base);
                let at = f.off + self.r.below(f.count as usize) as u32 * f.stride;
                let (addr, off) = self.plus(base, at);
                let v = self.push(Inst::Load { ty: f.ty, addr, off });
                add(self, f.ty, v);
            }
        }
        for v in self.vectors.clone() {
            if self.r.one_in(2) { continue }
            let len = self.word(v, 2);
            add(self, Ty::Usize, len);
        }
        for (i, p) in self.outs.clone() { let ready = self.fill(Base::Local(i), p, 0); debug_assert!(ready.iter().all(|r| *r)) }
        match self.f.ret {
            Ty::Unit => { self.push(Inst::PrintVal { ty: Ty::U64, a: h }); self.end(Term::Return(None)) }
            Ty::Bool => { let k = self.konst(Ty::U64, 1 << 62); let v = self.cmp(CmpOp::Lt, Ty::U64, h, k); self.end(Term::Return(Some(v))) }
            ty => { let v = self.push(Inst::Cast { from: Ty::U64, to: ty, a: h }); self.end(Term::Return(Some(v))) }
        }
    }

    /// Only blocks and jumps, without a single value.
    fn bare(&mut self) {
        let n = 1 + self.r.below(5);
        let blocks: Vec<usize> = (0..n).map(|_| self.block()).collect();
        let entry = self.r.below(n);
        self.end(Term::Jump(BlockId(blocks[entry] as u32)));
        for (i, &b) in blocks.iter().enumerate() {
            self.begin(b);
            if self.r.one_in(3) { let s = self.str("x"); self.push(Inst::PrintStr(s)); }
            // Mostly forward, as endless programs test little.
            let to = if self.r.one_in(6) { self.r.below(n) } else { i + 1 };
            let end = if to < n && !self.r.one_in(4) { Term::Jump(BlockId(blocks[to] as u32)) }
                else if self.f.ret == Ty::Unit { Term::Return(None) }
                else { Term::Panic { msg: self.str("bare"), pos: self.pos() } };
            self.end(end);
        }
    }

    /// Any graph at all: self-loops, several entries into a loop, jumps to the
    /// entry block, unreachable blocks, both sides of a branch to one place.
    fn wild(&mut self) {
        let fuel = self.local(Ty::U32);
        for _ in 0..self.r.below(3) { self.object() }
        for _ in 0..3 + self.r.below(4) { let ty = self.any(); let l = self.local(ty); if self.recursive || self.values % 2 == 0 { let v = self.konst(ty, 3); self.set(l, v) } self.scope.push(l) }
        if self.recursive { let v = self.konst(Ty::U32, 0); self.set(fuel, v) }
        let n = 2 + self.r.below(9);
        let first = self.blocks.len();
        // The entry only counts turns; undefined locals read as zero.
        let blocks: Vec<usize> = (0..n).map(|_| self.block()).collect();
        let quit = self.block();
        let any = |g: &mut Self| if g.r.one_in(12) { 0 } else { blocks[g.r.below(n)] };
        let to = any(self);
        let step = |g: &mut Self, to: usize, other: Option<usize>| {
            let (x, one) = (g.get(fuel), g.konst(Ty::U32, 1));
            let x = g.bin(BinOp::Add, Ty::U32, x, one, false);
            g.set(fuel, x);
            let most = g.konst(Ty::U32, 40);
            let c = g.cmp(CmpOp::Lt, Ty::U32, x, most);
            match other {
                None => g.end(Term::Branch { cond: c, then: BlockId(to as u32), els: BlockId(quit as u32) }),
                Some(o) => {
                    let mid = g.block();
                    let cond = g.expr(Ty::Bool, 2);
                    g.end(Term::Branch { cond: c, then: BlockId(mid as u32), els: BlockId(quit as u32) });
                    let keep = g.at;
                    g.begin(mid);
                    let cond2 = if g.r.one_in(2) { g.expr(Ty::Bool, 1) } else { let l = g.local(Ty::Bool); g.at = keep; let t = g.blocks[keep].1.take(); g.set(l, cond); g.blocks[keep].1 = t; g.at = mid; g.have.clear(); g.get(l) };
                    g.end(Term::Branch { cond: cond2, then: BlockId(to as u32), els: BlockId(o as u32) });
                }
            }
        };
        step(self, to, None);
        for i in 0..n {
            self.depth = self.r.below(3) as u32;
            self.begin(first + i);
            let (scope, memory) = (self.scope.len(), self.save());
            for _ in 0..self.r.below(4) { self.statement(0); }
            self.restore(memory.clone());
            if self.recursive { self.scope.truncate(scope) }
            if self.ended() { continue }
            let (a, b) = (any(self), any(self));
            match self.r.below(8) {
                0 => self.finish_fn(),
                1 | 2 => step(self, a, None),
                _ => step(self, a, Some(b)),
            }
            self.restore(memory);
        }
        self.begin(quit);
        self.finish_fn();
    }

    fn finish(mut self, shuffle: bool) -> IrFn {
        if shuffle { for i in (2..self.layout.len()).rev() { let j = 1 + self.r.below(i); self.layout.swap(i, j) } }
        let mut num = vec![u32::MAX; self.values as usize];
        let mut place = vec![u32::MAX; self.blocks.len()];
        for (i, &b) in self.layout.iter().enumerate() { place[b] = i as u32 }
        for &b in &self.layout {
            let (insts, term, loop_depth) = std::mem::take(&mut self.blocks[b]);
            let start = self.f.insts.len() as u32;
            for (id, mut inst) in insts {
                num[id as usize] = self.f.insts.len() as u32;
                let fix = |v: &mut Value| v.0 = num[v.0 as usize];
                match &mut inst {
                    Inst::Set(_, a) | Inst::Not { a, .. } | Inst::Neg { a, .. } | Inst::Cast { a, .. } | Inst::PrintVal { a, .. }
                    | Inst::PrintFixed { a, .. } | Inst::Float { a, .. } | Inst::Bit { a, .. } | Inst::Load { addr: a, .. } => fix(a),
                    Inst::Bin { a, b, .. } | Inst::Cmp { a, b, .. } | Inst::Rotate { a, b, .. } | Inst::MulHi { a, b, .. }
                    | Inst::Store { addr: a, a: b, .. } | Inst::Copy { to: a, from: b, .. }
                    | Inst::Bounds { index: a, len: b, .. } | Inst::PrintBytes { addr: a, len: b } | Inst::PanicBytes { addr: a, len: b, .. }
                    | Inst::Format { a, buf: b, .. } | Inst::FormatFixed { a, buf: b, .. } => { fix(a); fix(b) }
                    Inst::Fma { a, b, c, .. } => { fix(a); fix(b); fix(c) }
                    Inst::Atomic { args, .. } | Inst::CallC { args, .. } => args.iter_mut().for_each(fix),
                    Inst::Call { args, .. } | Inst::CallAt { args, .. } => args.iter_mut().for_each(fix),
                    Inst::Const { .. } | Inst::Checked | Inst::Get(_) | Inst::SlotAddr(_) | Inst::StrAddr(_) | Inst::TableAddr(_) | Inst::FnAddr(_) | Inst::PrintStr(_) => {}
                }
                self.f.insts.push(inst);
            }
            let to = |b: BlockId| BlockId(place[b.0 as usize]);
            let v = |v: Value| Value(num[v.0 as usize]);
            let term = match term.expect("block without an end") {
                Term::Jump(b) => Term::Jump(to(b)),
                Term::Branch { cond, then, els } => Term::Branch { cond: v(cond), then: to(then), els: to(els) },
                Term::Return(a) => Term::Return(a.map(v)),
                t => t,
            };
            self.f.blocks.push(Block { start, end: self.f.insts.len() as u32, term, loop_depth });
        }
        self.f
    }
}

pub fn program(seed: u64) -> Program {
    let mut r = Rng(seed);
    let count = 1 + r.below(4);
    // Signatures first, so that functions can call themselves and later ones.
    let dense = r.one_in(3);
    let few = [r.pick(&[Ty::U64, Ty::I32, Ty::F64, Ty::U8]), Ty::Usize, r.pick(&TYPES)];
    let types: &[Ty] = if dense { &few } else { &TYPES };
    let shapes: Vec<Shape> = (0..if dense { 1 } else { 1 + r.below(3) }).map(|_| shape(&mut r, types, if dense { 2 } else { 5 })).collect();
    let mut sigs: Vec<Sig> = (0..count).map(|k| Sig {
        kept: vec![],
        params: (0..r.below(5)).map(|_| {
            // The last one is called from outside.
            if k + 1 == count || r.one_in(if dense { 5 } else { 2 }) { return Param::Val(r.pick(types)) }
            match r.below(7) { 5 | 6 => Param::Vector(r.pick(if dense { types } else { &[Ty::I32, Ty::F64, Ty::Usize, Ty::U8] })), 0 => Param::Out(r.below(shapes.len())), 1 => { let f = r.below(shapes[0].fields.len()); Param::Slice(shapes[0].fields[f].ty) } _ => Param::Ref(r.below(shapes.len())) }
        }).collect(),
        ret: if r.one_in(8) { Ty::Unit } else { r.pick(&TYPES) },
    }).collect();
    for s in &mut sigs {
        s.kept = s.params.iter().map(|p| match p {
            Param::Ref(_) | Param::Vector(_) => r.pick(&[None, Some(true), Some(true), Some(false)]),
            Param::Out(_) => r.pick(&[None, Some(true)]),
            _ => None,
        }).collect();
    }
    let recursive = r.one_in(4);
    let mut funcs = vec![];
    for sym in 0..count {
        let s = &sigs[sym];
        let budget = r.pick(&[2, 4, 12, 30, 60]);
        let trappy = r.one_in(3);
        let (bare, wild, shuffle) = (r.one_in(16), r.one_in(4), r.one_in(6));
        let (mut locals, mut scope, mut objs, mut slices, mut outs) = (vec![], vec![], vec![], vec![], vec![]);
        let (mut vectors, mut promises, mut given, mut root, mut frozen_roots) = (vec![], vec![], vec![], 0, 0);
        for (&p, &kept) in s.params.iter().zip(&s.kept) {
            let l = Local(locals.len() as u32);
            let roots = if kept.is_some() { root += 1; 1 << root } else { UNKNOWN };
            if kept == Some(false) { frozen_roots |= roots }
            given.push((roots, match kept { Some(true) => Use::Unique, Some(false) => Use::Read, None => Use::Write }));
            if let Some(unique) = kept {
                let size = match p { Param::Ref(k) | Param::Out(k) => shapes[k].size, _ => 24 };
                // Less may be promised than is there.
                promises.push(Promise { param: l.0, size: if r.one_in(6) { r.below(size as usize + 1) as u32 } else { size }, unique, out: matches!(p, Param::Out(_)) });
            }
            let object = |shape: usize, ready| Obj { base: Base::Local(l), shape, ready: vec![ready; shapes[shape].fields.len()], heap: false, roots };
            match p {
                Param::Val(t) => { locals.push(t); scope.push(l) }
                Param::Ref(k) => { locals.push(Ty::Usize); objs.push(object(k, true)) }
                Param::Out(k) => { locals.push(Ty::Usize); objs.push(object(k, false)); outs.push((l, k)) }
                Param::Vector(ty) => { locals.push(Ty::Usize); vectors.push(Vector { words: Words::At(Base::Local(l)), ty, own: false, roots }) }
                Param::Slice(ty) => { locals.extend([Ty::Usize; 2]); slices.push(Slice { addr: l, len: Local(l.0 + 1), ty }) }
            }
        }
        let bare = bare && outs.is_empty();
        let mut g = Gen {
            f: IrFn { raw_access: false, sym: SymId(sym as u32), param_count: locals.len() as u32, locals, ret: s.ret, insts: vec![], blocks: vec![], slots: vec![], promises, mixes: false, strs: vec![], tables: vec![] },
            vectors, root, frozen_roots, given,
            sigs: if recursive { &sigs } else { &sigs[..sym] }, shapes: &shapes, objs, slices, spare: vec![], outs,
            dense, types, r: &mut r, blocks: vec![], layout: vec![], at: 0, values: 0, line: 0, depth: 0,
            scope, frozen: vec![], have: vec![], loops: vec![], budget, trappy, recursive,
        };
        let entry = g.block();
        g.begin(entry);
        if bare { g.bare() } else if wild { g.wild() } else {
            for _ in 0..1 + g.r.below(3) { g.declare() }
            g.budget_statements();
            if !g.ended() { g.finish_fn() }
        }
        funcs.push(g.finish(shuffle));
    }
    Program { funcs, sigs }
}
impl Gen<'_> {
    fn budget_statements(&mut self) {
        while self.budget > 0 && !self.ended() { self.budget -= 1; self.statement(3) }
    }
}

pub fn inputs(r: &mut Rng, s: &Sig, n: usize) -> Vec<Vec<u64>> {
    (0..n).map(|_| s.params.iter().map(|&p| if let Param::Val(t) = p { value(r, t) } else { unreachable!("the last function takes values only") }).collect()).collect()
}
