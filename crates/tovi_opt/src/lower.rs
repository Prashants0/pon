//! Division by constants through multiplication, and multiplication by
//! constants next to a power of two through a shift and an addition.
//!
//! Measured on an M4 in a chain of operations: x * 9 + 1 takes 4 cycles with a
//! multiplication and 3 without. For x * 10 it is 4 either way, and replacing
//! i * k in a loop by a second counter gained nothing, so neither is done.
//! x * 31 + y as (y - x) + (x << 5) is one step shorter for x, which is what a hash waits for.
use crate::cfg::*;
use crate::walk::{Range, plain};
use tovi_ir::{BinOp, CmpOp, Ty};
use tovi_ssa::interp::{mask, wide};
use tovi_ssa::{Func, Node, Op, Value};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
struct ConstMix(u64);
impl Hasher for ConstMix {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes { self.0 = self.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b as u64; }
    }
    fn write_u8(&mut self, n: u8) { self.0 = (self.0 ^ n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
    fn write_u64(&mut self, n: u64) { self.0 = (self.0 ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
}
type ConstMap = HashMap<(Ty, u64), Value, BuildHasherDefault<ConstMix>>;

struct Lower<'f> {
    f: &'f mut Func,
    range: &'f [Range],
    /// Values from here on were made by this pass.
    new: u32,
    consts: ConstMap,
    new_consts: Vec<Value>,
    cur: Vec<Value>,
    /// Quotients that exist: (dividend, divisor, quotient, block).
    known: Vec<(Value, Value, Value, u32)>,
    strength: bool,
    /// The multiplications (v = x * (2^k - 1), x, x << k) of the current block.
    less: Vec<(Value, Value, Value)>,
}

fn divisor(f: &Func, op: &Op, ty: Ty) -> Option<(bool, Value, Value, i128)> {
    if ty.is_float() { return None }
    let (div, a, b) = match *op {
        Op::Bin { op: BinOp::Div, a, b, .. } | Op::DivUnchecked { a, b } => (true, a, b),
        Op::Bin { op: BinOp::Rem, a, b, .. } | Op::RemUnchecked { a, b } => (false, a, b),
        _ => return None,
    };
    let Op::Const(c) = f.node(b).op else { return None };
    // What always panics must stay, and what is trivial is not worth a rule.
    let c = wide(ty, c);
    (!(-1..=1).contains(&c)).then_some((div, a, b, c))
}

/// The type in which to divide.
fn word(ty: Ty) -> Ty { match ty { Ty::I8 | Ty::I16 => Ty::I32, Ty::U8 | Ty::U16 => Ty::U32, _ => ty } }

/// `(c - 1)` or `(c + 1)` is a power of two that makes a useful shift.
fn near_power(ty: Ty, c: u64) -> Option<(u32, bool)> {
    let (less, more) = (c.wrapping_sub(1), c.wrapping_add(1));
    if c > 2 && less.is_power_of_two() { Some((less.trailing_zeros(), true)) }
    else if c > 2 && more.is_power_of_two() && more.trailing_zeros() < ty.bits() { Some((more.trailing_zeros(), false)) }
    else { None }
}

/// Returns whether anything changed. `range` may be shorter than the list of nodes.
pub fn lower(f: &mut Func, range: &[Range], division: bool, strength: bool) -> bool {
    let (mut has_mul, mut has_div) = (false, false);
    for b in &f.blocks {
        for &v in &b.nodes {
            let n = f.node(v);
            match n.op {
                Op::Bin { op: BinOp::Mul, b, trap: false, .. } if strength && !n.ty.is_float() => {
                    if matches!(f.node(b).op, Op::Const(c) if near_power(n.ty, c).is_some()) { has_mul = true }
                }
                op if division && !has_div => {
                    if divisor(f, &op, n.ty).is_some() { has_div = true }
                }
                _ => {}
            }
        }
    }
    if !has_mul && !has_div { return false }
    let dom = has_div.then(|| {
        let preds = Preds::new(f);
        Dom::new(f.blocks.len(), &preds)
    });
    // Remainders by odd numbers that are only compared with constant residues.
    let mut test = if has_div { vec![0u8; f.nodes.len()] } else { vec![] };
    if has_div {
        let mut other = vec![false; f.nodes.len()];
        let mut use_ = |v: Value| other[v.0 as usize] = true;
        for b in &f.blocks {
            for &v in &b.nodes {
                match f.node(v).op {
                    Op::Cmp { op: CmpOp::Eq | CmpOp::Ne, a, b } if let Op::Const(r) = f.node(b).op => {
                        let ty = f.ty(a);
                        if divisor(f, &f.node(a).op, ty).is_some_and(|d| !d.0 && d.3 & 1 == 1
                            && (r == 0 || !ty.is_signed() && (r as i128) < d.3)) {
                            test[a.0 as usize] = 1;
                        } else { use_(a) }
                    }
                    op => op.operands(&f.pool, &mut use_),
                }
            }
            for_term(&b.term, &mut use_);
        }
        for (t, o) in test.iter_mut().zip(other) { if o { *t = 0 } }
    }
    thread_local! { static CONSTANTS: std::cell::Cell<ConstMap> = std::cell::Cell::new(ConstMap::default()); }
    let mut consts = CONSTANTS.take();
    consts.clear();
    let mut l = Lower { new: f.nodes.len() as u32, range, consts, new_consts: vec![], cur: vec![], known: vec![], strength, less: vec![], f };
    // Constants come first, so that every one can be used anywhere.
    let mut count = 0;
    while count < l.f.blocks[0].nodes.len() && matches!(l.f.node(l.f.blocks[0].nodes[count]).op, Op::Const(_)) {
        count += 1;
    }
    if l.f.blocks[0].nodes[count..].iter().any(|&v| matches!(l.f.node(v).op, Op::Const(_))) {
        let nodes = std::mem::take(&mut l.f.blocks[0].nodes);
        let (first, rest): (Vec<Value>, _) = nodes.into_iter().partition(|&v| matches!(l.f.node(v).op, Op::Const(_)));
        count = first.len();
        l.f.blocks[0].nodes = first;
        l.f.blocks[0].nodes.extend(rest);
    }
    l.consts.reserve(count);
    for &v in &l.f.blocks[0].nodes[..count] { if let Node { op: Op::Const(c), ty } = *l.f.node(v) { l.consts.entry((ty, c)).or_insert(v); } }
    let mut rep = identity(l.f.nodes.len());
    for b in 0..l.f.blocks.len() {
        let mut nodes = std::mem::take(&mut l.f.blocks[b].nodes);
        l.cur.clear();
        l.cur.reserve(nodes.len());
        l.less.clear();
        for &v in &nodes {
            let Node { op, ty } = *l.f.node(v);
            if has_div && let Op::Cmp { op, a, b } = op && test.get(a.0 as usize) == Some(&1) {
                let Op::Const(r) = l.f.node(b).op else { unreachable!() };
                let d = divisor(l.f, &l.f.node(a).op, l.f.ty(a));
                if let Some((_, x, _, d)) = d {
                    let x = resolve(&rep, x);
                    let x = l.cast(x, word(l.f.ty(x)));
                    l.divisible(v, x, d, r, op == CmpOp::Eq);
                }
                continue;
            }
            if has_div && test.get(v.0 as usize) == Some(&1) { continue }
            let new = match op {
                Op::Bin { op: BinOp::Mul, a, b, trap: false, .. } if strength && !ty.is_float() => {
                    let Op::Const(c) = l.f.node(b).op else { l.cur.push(v); continue };
                    let a = resolve(&rep, a);
                    let new = l.times(ty, a, c);
                    if let Some(n) = new && let Op::Bin { op: BinOp::Sub, a: s, .. } = l.f.node(n).op { l.less.push((v, a, s)) }
                    new
                }
                Op::Bin { op: BinOp::Add, a, b, trap: false, .. } if !l.less.is_empty() && a != b => {
                    let Some((&(_, x, s), y)) = [(a, b), (b, a)].iter().find_map(|(m, y)| Some((l.less.iter().find(|p| p.0 == *m)?, *y))) else { l.cur.push(v); continue };
                    let rest = l.bin(BinOp::Sub, ty, resolve(&rep, y), x);
                    Some(l.bin(BinOp::Add, ty, rest, s))
                }
                op if has_div => {
                    let Some((div, x, y, d)) = divisor(l.f, &op, ty) else { l.cur.push(v); continue };
                    // Small integers are divided as 32-bit ones, which no quotient or
                    // remainder leaves. (MIN / -1 is not among the divisors.)
                    let (own, ty) = (ty, word(ty));
                    let x = resolve(&rep, x);
                    let small = x;
                    let x = l.cast(x, ty);
                    let dom = dom.as_ref().unwrap();
                    let found = l.known.iter().rev().take(16).find(|k| k.0 == small && k.1 == y && dom.dominates(k.3 as usize, b)).map(|k| k.2);
                    let v = if !div && found.is_none() && d.unsigned_abs().is_power_of_two() { l.rem_power(ty, x, d) } else {
                        let q = match found { Some(q) => q, None => {
                            let q = l.quotient(ty, x, d);
                            l.known.push((small, y, q, b as u32));
                            q
                        } };
                        if div { q } else {
                            let c = mask(ty, d as u64);
                            let back = match l.times(ty, q, c) { Some(v) => v, None => { let k = l.int(ty, d); l.bin(BinOp::Mul, ty, q, k) } };
                            l.bin(BinOp::Sub, ty, x, back)
                        }
                    };
                    Some(l.cast(v, own))
                }
                _ => None,
            };
            while rep.len() < l.f.nodes.len() { rep.push(Value(rep.len() as u32)) }
            match new { Some(n) => rep[v.0 as usize] = n, None => l.cur.push(v) }
        }
        nodes.clear();
        l.f.blocks[b].nodes = std::mem::replace(&mut l.cur, nodes);
    }
    if l.consts.capacity() <= 4096 { CONSTANTS.set(l.consts); }
    let new = std::mem::take(&mut l.new_consts);
    f.blocks[0].nodes.splice(0..0, new);
    while rep.len() < f.nodes.len() { rep.push(Value(rep.len() as u32)) }
    rewrite(f, &rep);
    recycle(rep);
    crate::clean::dead(f);
    true
}

impl Lower<'_> {
    fn node(&mut self, op: Op, ty: Ty) -> Value {
        self.f.nodes.push(Node { op, ty });
        let v = Value(self.f.nodes.len() as u32 - 1);
        self.cur.push(v);
        v
    }
    fn bits(&mut self, ty: Ty, c: u64) -> Value {
        if let Some(&v) = self.consts.get(&(ty, c)) { return v }
        self.f.nodes.push(Node { op: Op::Const(c), ty });
        let v = Value(self.f.nodes.len() as u32 - 1);
        self.consts.insert((ty, c), v);
        self.new_consts.push(v);
        v
    }
    fn int(&mut self, ty: Ty, c: i128) -> Value { self.bits(ty, mask(ty, c as u64)) }
    fn bin(&mut self, op: BinOp, ty: Ty, a: Value, b: Value) -> Value { self.node(plain(op, a, b), ty) }
    fn shift(&mut self, op: BinOp, ty: Ty, a: Value, by: u32) -> Value {
        if by == 0 { return a }
        let k = self.bits(Ty::U64, by as u64);
        self.bin(op, ty, a, k)
    }
    fn cast(&mut self, a: Value, ty: Ty) -> Value { if self.f.ty(a) == ty { a } else { self.node(Op::Cast(a), ty) } }

    /// The second operand of the addition is the shifted one, as ARM64 has it.
    fn times(&mut self, ty: Ty, a: Value, c: u64) -> Option<Value> {
        if !self.strength { return None }
        let (by, plus) = near_power(ty, c)?;
        let s = self.shift(BinOp::Shl, ty, a, by);
        Some(if plus { self.bin(BinOp::Add, ty, a, s) } else { self.bin(BinOp::Sub, ty, s, a) })
    }

    fn largest(&self, x: Value) -> Option<u128> {
        // A small integer made larger here is the same number.
        let x = match self.f.node(x).op { Op::Cast(a) if x.0 >= self.new && self.f.ty(x) == word(self.f.ty(a)) => a, _ => x };
        let r = self.range.get(x.0 as usize).copied().unwrap_or(Range::of(self.f.ty(x)));
        (r.lo >= 0).then_some(r.hi as u128)
    }

    /// x / d, for d other than -1, 0 and 1.
    fn quotient(&mut self, ty: Ty, x: Value, d: i128) -> Value {
        let size = d.unsigned_abs();
        let q = match self.largest(x) {
            Some(most) => self.quotient_unsigned(ty, x, most, size),
            None if size.is_power_of_two() => {
                let k = size.trailing_zeros();
                let bias = self.bias(ty, x, k);
                let sum = self.bin(BinOp::Add, ty, x, bias);
                self.shift(BinOp::Shr, ty, sum, k)
            }
            None => self.quotient_signed(ty, x, size),
        };
        if d > 0 { return q }
        self.node(Op::Neg { a: q, trap: false, loc: match plain(BinOp::Add, x, x) { Op::Bin { loc, .. } => loc, _ => unreachable!() } }, ty)
    }

    /// 2^k - 1 if x is negative, else 0.
    fn bias(&mut self, ty: Ty, x: Value, k: u32) -> Value {
        let w = ty.bits();
        let u = if w == 32 { Ty::U32 } else { Ty::U64 };
        let sign = if k == 1 { x } else { self.shift(BinOp::Shr, ty, x, w - 1) };
        let sign = self.cast(sign, u);
        let b = self.shift(BinOp::Shr, u, sign, w - k);
        self.cast(b, ty)
    }

    fn rem_power(&mut self, ty: Ty, x: Value, d: i128) -> Value {
        let size = d.unsigned_abs() as i128;
        if self.largest(x).is_some() { let m = self.int(ty, size - 1); return self.bin(BinOp::And, ty, x, m) }
        let bias = self.bias(ty, x, size.trailing_zeros());
        let sum = self.bin(BinOp::Add, ty, x, bias);
        let m = self.int(ty, -size);
        let low = self.bin(BinOp::And, ty, sum, m);
        self.bin(BinOp::Sub, ty, x, low)
    }

    /// Multiply by m = ceil(2^p / d) and shift right by p. The result is right
    /// when x * (m * d - 2^p) < 2^p for every x.
    fn quotient_unsigned(&mut self, ty: Ty, x: Value, most: u128, d: u128) -> Value {
        if d.is_power_of_two() { return self.shift(BinOp::Shr, ty, x, d.trailing_zeros()) }
        if most < d { return self.int(ty, 0) }
        if ty.bits() == 32 {
            let wide = if ty == Ty::I32 { self.cast(x, Ty::U32) } else { x };
            let wide = self.cast(wide, Ty::U64);
            // The product must fit in 64 bits.
            let q = match (32..64).map(|p| (p, (1u128 << p).div_ceil(d))).find(|&(p, m)| most * (m * d - (1 << p)) < 1 << p) {
                Some((p, m)) if m < 1 << 32 && most * m < 1 << 64 => {
                    let m = self.bits(Ty::U64, m as u64);
                    let all = self.bin(BinOp::Mul, Ty::U64, wide, m);
                    self.shift(BinOp::Shr, Ty::U64, all, p)
                }
                _ => {
                    let m = self.bits(Ty::U64, (1u128 << 64).div_ceil(d) as u64);
                    self.node(Op::MulHi { a: wide, b: m }, Ty::U64)
                }
            };
            return self.cast(q, ty);
        }
        let u = if ty == Ty::I64 { Ty::U64 } else { ty };
        let wide = self.cast(x, u);
        let fit = |most: u128, d: u128| (64..127).map(|p| (p, (1u128 << p).div_ceil(d)))
            .find(|&(p, m)| most * (m * d - (1 << p)) < 1 << p).filter(|&(_, m)| m < 1 << 64);
        let twos = d.trailing_zeros();
        let q = if let Some((p, m)) = fit(most, d) {
            let m = self.bits(u, m as u64);
            let hi = self.node(Op::MulHi { a: wide, b: m }, u);
            self.shift(BinOp::Shr, u, hi, p - 64)
        } else if let Some((p, m)) = fit(most >> twos, d >> twos).filter(|_| twos > 0) {
            let less = self.shift(BinOp::Shr, u, wide, twos);
            let m = self.bits(u, m as u64);
            let hi = self.node(Op::MulHi { a: less, b: m }, u);
            self.shift(BinOp::Shr, u, hi, p - 64)
        } else {
            // m has 65 bits: x * m / 2^64 = x + hi, halved early so that it fits.
            let s = 128 - (d - 1).leading_zeros();
            let m = if s == 64 { (((1u128 << 127) / d) << 1 | (((1u128 << 127) % d) * 2 >= d) as u128) + 1 } else { (1u128 << (64 + s)).div_ceil(d) };
            let m = self.bits(u, (m - (1 << 64)) as u64);
            let hi = self.node(Op::MulHi { a: wide, b: m }, u);
            let rest = self.bin(BinOp::Sub, u, wide, hi);
            let half = self.shift(BinOp::Shr, u, rest, 1);
            let sum = self.bin(BinOp::Add, u, half, hi);
            self.shift(BinOp::Shr, u, sum, s - 1)
        };
        self.cast(q, ty)
    }

    /// As for unsigned numbers, but rounding down gives one too little for
    /// every negative dividend.
    fn quotient_signed(&mut self, ty: Ty, x: Value, d: u128) -> Value {
        let w = ty.bits();
        let most = 1u128 << (w - 1);
        let (p, m) = (w..2 * w - 1).map(|p| (p, (1u128 << p).div_ceil(d))).find(|&(p, m)| most * (m * d - (1 << p)) < 1 << p)
            .unwrap_or((2 * w - 1, (1u128 << (2 * w - 1)).div_ceil(d)));
        let down = if w == 32 {
            let wide = self.cast(x, Ty::I64);
            let k = self.bits(Ty::I64, m as u64);
            let all = self.bin(BinOp::Mul, Ty::I64, wide, k);
            self.shift(BinOp::Shr, Ty::I64, all, p)
        } else {
            let k = self.bits(ty, m as u64);
            let mut hi = self.node(Op::MulHi { a: x, b: k }, ty);
            // As a signed number, m is 2^64 too small.
            if m >> 63 != 0 { hi = self.bin(BinOp::Add, ty, hi, x) }
            self.shift(BinOp::Shr, ty, hi, p - 64)
        };
        let u = self.cast(down, Ty::U64);
        let sign = self.shift(BinOp::Shr, Ty::U64, u, 63);
        let sign = self.cast(sign, Ty::I64);
        let q = self.bin(BinOp::Add, Ty::I64, down, sign);
        self.cast(q, ty)
    }

    /// `own` becomes x % d == r (or != r) for odd d. Multiplying by the inverse
    /// of d modulo 2^w maps exactly the multiples of d to the smallest numbers.
    fn divisible(&mut self, own: Value, x: Value, d: i128, r: u64, equal: bool) {
        let ty = self.f.ty(x);
        let w = ty.bits();
        let u = if w == 32 { Ty::U32 } else if ty == Ty::I64 { Ty::U64 } else { ty };
        let d = d.unsigned_abs() as u64;
        let mut inverse = d;
        for _ in 0..5 { inverse = inverse.wrapping_mul(2u64.wrapping_sub(d.wrapping_mul(inverse))) }
        let positive = self.largest(x).is_some();
        let x = self.cast(x, u);
        let k = self.bits(u, mask(u, inverse));
        let mut t = self.bin(BinOp::Mul, u, x, k);
        // For unsigned x, the solutions are r + q*d with q <= (MAX-r)/d.
        // Subtract the image of r to get q. The bound excludes wraparound.
        if r != 0 {
            let offset = self.bits(u, mask(u, inverse.wrapping_mul(r)));
            t = self.bin(BinOp::Sub, u, t, offset);
        }
        let mut most = (mask(u, !0) - r) / d;
        if !positive {
            let half = (mask(u, !0) >> 1) / d;
            let k = self.bits(u, half);
            t = self.bin(BinOp::Add, u, t, k);
            most = 2 * half;
        }
        let k = self.bits(u, most + 1);
        self.f.nodes[own.0 as usize].op = Op::Cmp { op: if equal { CmpOp::Lt } else { CmpOp::Ge }, a: t, b: k };
        self.cur.push(own);
    }
}
