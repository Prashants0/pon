//! Random valid programs. Every loop and recursion is bounded, and the interpreter
//! then drops the calls that would still run too long.
//!
//! The generator writes code in the order it runs, and keeps the borrow checker's books
//! as it goes: what has been moved away, and what the arguments of an unfinished call have
//! borrowed. Where Rust allows more than docs/DESIGN.md does, it stays within DESIGN.md.
use crate::ast::*;
use crate::infer::{self, Decls};
use crate::interp::{self, End};
use crate::util::Rng;
use std::sync::atomic::{AtomicBool, Ordering};

/// Values that own memory: text and vectors.
#[path = "grow.rs"]
mod grow;
/// References that are kept in variables or returned.
#[path = "keep.rs"]
mod keep;
pub use keep::result as borrowed;
/// Enums, `Option`, `Result`, tuples and patterns.
#[path = "choose.rs"]
mod choose;
pub use choose::{VARIANTS, failure, form, new_enum, new_made, new_variant};

/// Whether to use these at all: without them it is easier to tell what a fault belongs to.
pub static CHOICES: AtomicBool = AtomicBool::new(true);
pub fn choices() -> bool {
    CHOICES.load(Ordering::Relaxed)
}

#[derive(Clone)]
struct Local {
    v: Var,
    /// For a slice the element type.
    ty: Ty,
    mutable: bool,
    mode: Mode,
    /// What it borrows, or may borrow after an assignment. Nothing for a parameter.
    loans: Vec<(Path, bool)>,
    /// It borrows a value without a name that lives as long as it does.
    temp: bool,
    /// It may be returned, see `Gen::forever`.
    out: bool,
}

/// One step from a place to a part of it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Field(u32),
    Item,
}
/// A place: index into `Gen::scope` and the way from there.
type Path = (usize, Vec<Step>);

struct Spot {
    at: Path,
    /// What is indexed on the way.
    lens: Vec<Len>,
    ty: Ty,
    how: Use,
    /// Variables that borrow it, if there are any, are not used any more after this.
    ends: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum Len {
    Array(usize),
    Slice,
    /// Indexing one is a call, which borrows it for as long as the element is in use.
    Vector,
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// Copy, print, compare, or borrow with `&`.
    Read,
    Move,
    Write,
    BorrowMut,
}

struct LoopCtx {
    /// Type `break` must carry; `Unit` for plain `break`.
    ty: Ty,
    /// `continue` would skip the counter when it is stepped at the end.
    cont: bool,
    /// `Gen::inside` outside this loop.
    inside: usize,
    /// Moves made on the way to a `break`.
    moved: Vec<Path>,
}

pub struct Gen<'a> {
    r: &'a mut Rng,
    p: &'a Prog,
    fns: &'a [Func],
    /// Functions of the recursive group being written: callable with `n - 1`.
    group: Vec<Func>,
    depth_var: Option<Param>,
    self_calls: u32,
    scope: Vec<Local>,
    /// Names that must not be shadowed: loop counters and not yet assigned variables.
    held: Vec<Var>,
    /// Names declared but not assigned yet.
    hidden: Vec<Var>,
    loops: Vec<LoopCtx>,
    /// Variables below this index may be read but not changed (macro arguments borrow).
    barrier: usize,
    /// Variables below this index live longer than one round of the loop, so they may not be moved.
    inside: usize,
    moved: Vec<Path>,
    /// Borrows of the calls being written, `true` for `&mut`.
    locks: Vec<(Path, bool)>,
    /// A place that is assigned right after the expression being written, so it may be moved
    /// even in a loop. No jump may then come between.
    refill: Option<Path>,
    /// The reference being written will be kept, so it may not refer to a temporary value.
    keep: bool,
    /// It must have exactly the type that is wanted.
    exact: bool,
    /// In the guard of a `match`, from where there is no way out.
    still: bool,
    /// Nothing suitable was found, so what was written must be thrown away.
    lost: bool,
    /// It may refer to a constant. Pon does not let functions return that.
    fixed: bool,
    /// The parameters a returned reference may borrow from.
    tied: Vec<usize>,
    /// Borrows that may be returned later. rustc keeps those until the end of the function,
    /// also on the ways where something else is returned.
    forever: Vec<(Path, bool)>,
    ret: Ty,
    budget: i32,
}

const PLAIN: Fmt = Fmt { kind: Conv::Plain, fill: None, align: None, plus: false, alt: false, zero: false, width: None, digits: None };
pub const LINE: To = To { line: true, err: false };

fn b<T>(e: T) -> Box<T> {
    Box::new(e)
}
fn bin(op: Op, x: Expr, y: Expr) -> Expr {
    Expr::Bin(op, b(x), b(y))
}
fn num(v: u128, ty: Ty) -> Expr {
    Expr::Lit { v, ty, suffix: false, style: 0 }
}

pub fn literal(r: &mut Rng, ty: Ty) -> Expr {
    match ty {
        Ty::Char => return Expr::Char(grow::character(r), r.below(3) as u8),
        Ty::Text => return Expr::Text(grow::words(r), r.weighted(&[8, 1, 1]) as u8),
        Ty::Bool => return Expr::Bool(r.chance(50)),
        Ty::Unit => return Expr::Unit,
        Ty::F64 => return float_literal(r),
        Ty::F32 => return f32_literal(r),
        _ => {}
    }
    let (max, bits) = (ty.max_u128(), ty.bits());
    let mut v: u128 = match r.weighted(&[35, 20, 20, 25]) {
        0 => r.below(12) as u128,
        1 => max - r.below(3) as u128,
        2 => (1u128 << r.below(bits as usize)).wrapping_sub(1).wrapping_add(r.below(3) as u128),
        _ => if bits == 128 { ((r.next() as u128) | ((r.next() as u128) << 64)) >> r.below(128) } else { (r.next() >> r.below(64)) as u128 },
    };
    let neg = ty.signed() && r.chance(35);
    let top = if neg { max.saturating_add(1) } else { max };
    if v > top {
        v &= max;
    }
    let style = if r.chance(70) { 0 } else { r.below(10) as u8 };
    let e = Expr::Lit { v, ty, suffix: r.chance(25), style };
    // `-0` and the lowest value are included on purpose.
    if neg { Expr::Neg(b(e)) } else { e }
}

fn float_literal(r: &mut Rng) -> Expr {
    let v = match r.weighted(&[40, 20, 10, 12, 10, 8]) {
        0 => r.below(12) as f64 / [1.0, 2.0, 4.0][r.below(3)],
        1 => r.below(100_000) as f64 / [10.0, 100.0, 1000.0][r.below(3)],
        2 => 0.0,
        // Around the limits of the integer types and of exact integers.
        3 => {
            let v = 2f64.powi([7, 8, 15, 16, 31, 32, 53, 63, 64][r.below(9)]);
            [v, v - 1.0, v + 1.0, v - 0.5, v + 0.5][r.below(5)]
        }
        4 => *r.pick(&[1e-3, 1e15, 1e16, 1e17, 1e21, 1e-7, 1e300, 1e-300, 5e-324, 1.7976931348623157e308, 2.2250738585072014e-308, 0.1, 0.3, 1e22, 1e23]),
        _ => f64::from_bits(r.next() & !(1 << 63)),
    };
    let v = if v.is_finite() { v } else { 0.5 };
    let style = if r.chance(60) { 0 } else { r.below(9) as u8 };
    let e = Expr::Lit { v: v.to_bits() as u128, ty: Ty::F64, suffix: r.chance(15), style };
    if r.chance(25) { Expr::Neg(b(e)) } else { e }
}

fn f32_literal(r: &mut Rng) -> Expr {
    let v: f32 = match r.weighted(&[40, 20, 10, 12, 10, 8]) {
        0 => r.below(12) as f32 / [1.0, 2.0, 4.0][r.below(3)],
        1 => r.below(100_000) as f32 / [10.0, 100.0, 1000.0][r.below(3)],
        2 => 0.0,
        3 => {
            let v = 2f32.powi([7, 8, 15, 16, 23, 24, 31, 32][r.below(8)]);
            [v, v - 1.0, v + 1.0, v - 0.5, v + 0.5][r.below(5)]
        }
        4 => *r.pick(&[1e-3, 1e7, 1e15, 1e16, 1e21, 1e-7, 1e35, 1e-35, 1.4e-45, f32::MAX, f32::MIN_POSITIVE, 0.1, 0.3, 1e38]),
        _ => f32::from_bits(r.next() as u32 & !(1 << 31)),
    };
    let v = if v.is_finite() { v } else { 0.5 };
    let style = if r.chance(60) { 0 } else { r.below(9) as u8 };
    let e = Expr::Lit { v: v.to_bits() as u128, ty: Ty::F32, suffix: r.chance(25), style };
    if r.chance(25) { Expr::Neg(b(e)) } else { e }
}

/// A value of any type, made of literals only.
pub fn value(r: &mut Rng, p: &Prog, ty: Ty) -> Expr {
    match ty {
        Ty::Fail(k) => failure(k),
        ty if matches!(ty, Ty::O(_) | Ty::Re(_) | Ty::T(_)) || matches!(ty, Ty::S(s) if p.get(s).is_some_and(|s| !s.variants.is_empty())) => {
            let (id, parts) = form(r, p, ty);
            let parts: Vec<(u32, Expr)> = parts.into_iter().map(|(f, t)| (f, value(r, p, t))).collect();
            if id == 0 { Expr::Tuple(parts.into_iter().map(|x| x.1).collect()) } else { Expr::Variant { ty, id, parts, typed: false } }
        }
        Ty::S(s) => {
            let Some(s) = p.get(s) else { return Expr::Unit };
            let mut f: Vec<(u32, Expr)> = s.fields.iter().map(|f| (f.id, value(r, p, f.ty))).collect();
            if r.chance(30) {
                r.shuffle(&mut f);
            }
            Expr::New(s.id, f)
        }
        Ty::A(a) if r.chance(15) && p.copy(a.0) => Expr::Repeat(a.0, b(value(r, p, a.0)), a.1),
        Ty::A(a) => Expr::Arr(a.0, (0..a.1).map(|_| value(r, p, a.0)).collect()),
        Ty::Str => {
            let t = literal(r, Ty::Text);
            if r.chance(50) { Expr::Make("from", vec![t]) } else { Expr::Meth(*r.pick(&["to_string", "to_owned"]), vec![t]) }
        }
        Ty::V(e) => {
            let n = grow::length(r, p, *e);
            Expr::VecOf { ty: *e, items: (0..n).map(|_| value(r, p, *e)).collect(), how: grow::how(r, p, *e), typed: false }
        }
        ty => literal(r, ty),
    }
}

/// Paths where one contains the other share memory. Two elements of an array count as the
/// same place, as they do in Rust, and so does everything in them.
fn overlap(a: &Path, b: &Path) -> bool {
    let cut = |p: &Path| p.1.iter().position(|s| *s == Step::Item).unwrap_or(p.1.len());
    a.0 == b.0 && a.1[..cut(a)].iter().zip(&b.1[..cut(b)]).all(|(x, y)| x == y)
}

impl Gen<'_> {
    fn scalar(&mut self) -> Ty {
        match self.r.below(100) {
            0..14 => Ty::Bool,
            14..21 => Ty::F64,
            21..26 => Ty::F32,
            26..33 => Ty::Char,
            33..38 => Ty::Text,
            _ => self.int(),
        }
    }
    fn int(&mut self) -> Ty {
        INTS[self.r.weighted(&[18, 11, 9, 9, 14, 5, 8, 5, 5, 6, 5, 5])]
    }
    /// Any type a variable may have.
    fn ty(&mut self) -> Ty {
        any_type(self.r, self.p, 38).unwrap_or_else(|| self.scalar())
    }
    /// Variables that a name lookup would find, newest first.
    fn visible(&self) -> Vec<usize> {
        let mut seen = vec![];
        let mut out = vec![];
        for (i, l) in self.scope.iter().enumerate().rev() {
            if !self.hidden.contains(&l.v) && !seen.contains(&l.v) {
                seen.push(l.v);
                out.push(i);
            }
        }
        out
    }
    /// Whether the borrow checker would allow this use here.
    fn allowed(&self, at: &Path, how: Use) -> bool {
        self.allowed_if(at, how, false)
    }
    /// The same when variables that borrow the place may come to an end.
    fn allowed_if(&self, at: &Path, how: Use, ends: bool) -> bool {
        let l = &self.scope[at.0];
        if l.mode != Mode::Val && self.gone(at.0) || self.borrowers(at, how).any(|i| !ends || !self.may_end(i)) {
            return false;
        }
        if how != Use::Read {
            if at.0 < self.barrier || self.held.contains(&l.v) {
                return false;
            }
            let own = match how {
                Use::Move => l.mode == Mode::Val && !at.1.contains(&Step::Item),
                _ => matches!(l.mode, Mode::Mut | Mode::SliceMut) || l.mode == Mode::Val && l.mutable,
            };
            let refill = self.refill.as_ref().is_some_and(|r| r.0 == at.0 && at.1.starts_with(&r.1));
            if !own || how == Use::Move && at.0 < self.inside && !refill {
                return false;
            }
        }
        if self.locks.iter().chain(&self.forever).any(|(p, m)| (*m || how != Use::Read) && overlap(p, at)) {
            return false;
        }
        // An assignment makes a place whole again, unless it lies in something that is gone.
        let gone = |m: &Path| if how == Use::Write { m.0 == at.0 && m.1.len() < at.1.len() && at.1.starts_with(&m.1) } else { overlap(m, at) };
        !self.moved.iter().any(gone)
    }
    /// All places of a type `want` accepts that may be used this way.
    fn spots(&self, how: Use, want: &dyn Fn(Ty) -> bool) -> Vec<Spot> {
        self.spots_if(how, false, want)
    }
    fn spots_if(&self, how: Use, ends: bool, want: &dyn Fn(Ty) -> bool) -> Vec<Spot> {
        let mut out = vec![];
        for i in self.visible() {
            let l = &self.scope[i];
            match l.mode {
                Mode::Slice | Mode::SliceMut => self.parts(Spot { at: (i, vec![Step::Item]), lens: vec![Len::Slice], ty: l.ty, how, ends }, want, &mut out),
                // No value of a type of its own, see `look`.
                Mode::Str => {}
                _ => self.parts(Spot { at: (i, vec![]), lens: vec![], ty: l.ty, how, ends }, want, &mut out),
            }
        }
        out
    }
    fn parts(&self, s: Spot, want: &dyn Fn(Ty) -> bool, out: &mut Vec<Spot>) {
        if s.at.1.len() < 5 {
            let step = |st: Step, len: Option<Len>, ty: Ty| {
                let mut at = s.at.clone();
                at.1.push(st);
                Spot { at, lens: s.lens.iter().copied().chain(len).collect(), ty, how: s.how, ends: s.ends }
            };
            match s.ty {
                Ty::S(id) => {
                    for f in self.p.get(id).map_or(&[][..], |x| &x.fields) {
                        self.parts(step(Step::Field(f.id), None, f.ty), want, out);
                    }
                }
                Ty::T(t) => {
                    for (i, t) in t.iter().enumerate() {
                        self.parts(step(Step::Field(FIRST - i as u32), None, *t), want, out);
                    }
                }
                Ty::A(a) => self.parts(step(Step::Item, Some(Len::Array(a.1)), a.0), want, out),
                Ty::V(t) => self.parts(step(Step::Item, Some(Len::Vector), *t), want, out),
                _ => {}
            }
        }
        if want(s.ty) && self.allowed_if(&s.at, s.how, s.ends) {
            out.push(s);
        }
    }
    fn choose(&mut self, how: Use, want: &dyn Fn(Ty) -> bool) -> Option<Spot> {
        let ends = self.r.chance(30);
        let mut c = self.spots_if(how, ends, want);
        if c.is_empty() {
            return None;
        }
        // Large variables have many parts; do not let them crowd out the plain ones.
        let (i, j) = (self.r.below(c.len()), self.r.below(c.len()));
        Some(c.swap_remove(if c[i].at.1.len() <= c[j].at.1.len() { i } else { j }))
    }
    /// Write down a place. Its index expressions run now, and may not disturb it.
    fn place(&mut self, s: &Spot, d: u32) -> Expr {
        self.end_borrowers(&s.at, s.how);
        let l = self.scope[s.at.0].clone();
        let mut e = Expr::Var(l.v);
        if matches!(l.mode, Mode::Ref | Mode::Mut) && (s.at.1.is_empty() || self.r.chance(8)) {
            e = Expr::Deref(b(e));
        }
        let n = self.locks.len();
        self.locks.push(((s.at.0, vec![]), false));
        let mut lens = s.lens.iter();
        let mut inside = false;
        for st in &s.at.1 {
            e = match st {
                Step::Field(f) => Expr::Field(b(e), *f),
                Step::Item => {
                    let len = *lens.next().unwrap();
                    // Indexing a vector is a call, which borrows it for writing before the index is known.
                    if len == Len::Vector && matches!(s.how, Use::Write | Use::BorrowMut) {
                        inside = true;
                        self.locks.push(((s.at.0, vec![]), true));
                    }
                    let i = self.index(len, &e, inside, d);
                    Expr::Index(b(e), b(i))
                }
            };
        }
        self.locks.truncate(n);
        e
    }
    /// An index that is nearly always in range.
    /// `inside` a vector that is being changed nothing may ask for a length.
    fn index(&mut self, len: Len, of: &Expr, inside: bool, d: u32) -> Expr {
        // The place is written twice for `.len()`, so its own indexes may not do anything.
        let look = !has_effect(of) && !inside;
        let n = match len {
            Len::Array(n) if self.r.chance(80) || !look => num(n as u128, Ty::Usize),
            Len::Slice | Len::Vector if !look => num(1, Ty::Usize),
            _ => Expr::Len(b(of.clone())),
        };
        let refill = self.refill.take();
        let e = match self.r.below(100) {
            0..40 => {
                // Others may be shorter than the literal says, or just as long.
                let n = if let Len::Array(n) = len { n } else if self.r.chance(80) { 1 } else { 5 };
                num(self.r.below(n) as u128, Ty::Usize)
            }
            40..80 if d > 0 && self.budget > 0 => {
                self.budget -= 1;
                let x = match self.choose(Use::Read, &|t| t == Ty::Usize) {
                    Some(s) if self.r.chance(60) && s.lens.is_empty() => self.place(&s, 0),
                    _ => self.expr(Ty::Usize, d.min(2) - 1),
                };
                bin(Op::Rem, x, n)
            }
            40..90 => {
                // A loop counter as it is.
                let c: Vec<Var> = self.visible().into_iter().filter(|&i| self.scope[i].ty == Ty::Usize && self.scope[i].mode == Mode::Val && self.held.contains(&self.scope[i].v)).map(|i| self.scope[i].v).collect();
                if c.is_empty() { bin(Op::Sub, n, num(1, Ty::Usize)) } else if self.r.chance(70) { bin(Op::Rem, Expr::Var(*self.r.pick(&c)), n) } else { Expr::Var(*self.r.pick(&c)) }
            }
            90..98 => bin(Op::Sub, n, num(1, Ty::Usize)),
            98 => n,
            _ => literal(self.r, Ty::Usize),
        };
        self.refill = refill;
        e
    }
    /// Read a value of this type from a variable, moving it if it is not Copy.
    fn var(&mut self, ty: Ty) -> Option<Expr> {
        let how = if self.p.copy(ty) { Use::Read } else { Use::Move };
        let s = self.choose(how, &|t| t == ty)?;
        let e = self.place(&s, 1);
        if how == Use::Move {
            self.moved.push(s.at);
        }
        Some(e)
    }
    /// A name for a new variable; often one that is already in use, to test shadowing.
    fn name(&mut self) -> Var {
        loop {
            let v = if self.r.chance(35) && !self.scope.is_empty() {
                let i = self.r.below(self.scope.len());
                self.scope[i].v
            } else {
                self.r.below(60) as Var
            };
            if !self.held.contains(&v) && v != SELF && !self.tied.iter().any(|&i| self.scope[i].v == v) {
                return v;
            }
        }
    }
    fn declare(&mut self, v: Var, ty: Ty, mutable: bool) {
        self.declare_kept(v, ty, mutable, vec![]);
    }

    pub fn expr(&mut self, ty: Ty, d: u32) -> Expr {
        let (keep, exact) = (std::mem::take(&mut self.keep), std::mem::take(&mut self.exact));
        let e = self.value(ty, d);
        (self.keep, self.exact) = (keep, exact);
        e
    }
    fn value(&mut self, ty: Ty, d: u32) -> Expr {
        if d == 0 || self.budget <= 0 {
            return self.leaf(ty);
        }
        self.budget -= 1;
        if ty != Ty::Unit && self.r.chance(if matches!(self.ret, Ty::O(_) | Ty::Re(_)) { 15 } else { 5 }) {
            if let Some(e) = self.opened(ty, d) {
                return e;
            }
        }
        if ty.made() && self.r.chance(45) {
            if let Some(e) = self.answer(ty, d) {
                return e;
            }
        }
        match ty {
            Ty::Bool => self.boolean(d),
            Ty::Unit => match self.r.below(4) {
                0 => Expr::Unit,
                1 => self.assign(d - 1).unwrap_or(Expr::Unit),
                2 => self.call(Ty::Unit, d).unwrap_or(Expr::Unit),
                _ => Expr::Block(self.block(Ty::Unit, d - 1, 2)),
            },
            Ty::F64 => self.float(Ty::F64, d),
            Ty::F32 => self.float(Ty::F32, d),
            Ty::Char => self.character(d),
            Ty::Text => self.static_text(d),
            Ty::Str => self.string(d),
            Ty::V(_) if self.r.chance(60) => self.vector(ty, d),
            _ if ty.big() => self.big(ty, d),
            _ => self.integer(ty, d),
        }
    }
    fn leaf(&mut self, ty: Ty) -> Expr {
        if self.r.chance(68) {
            if let Some(v) = self.var(ty) {
                return v;
            }
        }
        if ty == Ty::Bool && self.r.chance(85) {
            // Compare some variable rather than write `true` everywhere.
            let t = if self.r.chance(12) { Ty::F64 } else if self.r.chance(10) { Ty::F32 } else { self.int() };
            if let Some(v) = self.var(t) {
                return bin(*self.r.pick(&CMP), v, literal(self.r, t));
            }
        }
        if ty.big() {
            return self.build(ty, 0);
        }
        if self.r.chance(12) {
            let c: Vec<u32> = self.p.consts.iter().filter(|c| c.ty == ty).map(|c| c.id).collect();
            if !c.is_empty() {
                return Expr::Const(*self.r.pick(&c));
            }
        }
        if self.r.chance(6) && (ty.is_int() || ty.is_float()) {
            return Expr::Known(ty, self.r.below(if ty.is_float() { KNOWN.len() } else { 2 }) as u8);
        }
        literal(self.r, ty)
    }
    /// A literal struct or array.
    fn build(&mut self, ty: Ty, d: u32) -> Expr {
        match ty {
            _ if !self.p.choices(ty).is_empty() && !matches!(ty, Ty::S(s) if self.p.get(s).is_some_and(|s| s.variants.is_empty())) => {
                let (id, mut parts) = form(self.r, self.p, ty);
                if self.r.chance(20) && id < INNER && id != 0 {
                    self.r.shuffle(&mut parts);
                }
                let mut read = None;
                let mut parts: Vec<(u32, Expr)> = parts.into_iter().map(|(f, t)| (f, self.listed(t, d, &mut read))).collect();
                if id == 0 {
                    return Expr::Tuple(parts.into_iter().map(|x| x.1).collect());
                }
                // Only names can be written in another order.
                if let Some(v) = self.p.structs.iter().flat_map(|s| &s.variants).find(|v| v.id == id && v.shape == Shape::Tuple) {
                    parts.sort_by_key(|x| v.fields.iter().position(|f| f.id == x.0));
                }
                Expr::Variant { ty, id, parts, typed: false }
            }
            Ty::S(s) => {
                let mut f: Vec<(u32, Ty)> = self.p.get(s).map_or(vec![], |s| s.fields.iter().map(|f| (f.id, f.ty)).collect());
                if self.r.chance(30) {
                    // They run in the order they are written.
                    self.r.shuffle(&mut f);
                }
                let mut read = None;
                Expr::New(s, f.into_iter().map(|(f, t)| (f, self.listed(t, d, &mut read))).collect())
            }
            Ty::A(a) if self.r.chance(25) && self.p.copy(a.0) => Expr::Repeat(a.0, b(self.expr(a.0, d)), a.1),
            Ty::A(a) => {
                let mut read = None;
                Expr::Arr(a.0, (0..a.1).map(|_| self.listed(a.0, d, &mut read)).collect())
            }
            Ty::V(e) => {
                let n = grow::length(self.r, self.p, *e);
                let mut read = None;
                Expr::VecOf { ty: *e, items: (0..n).map(|_| self.listed(*e, d, &mut read)).collect(), how: grow::how(self.r, self.p, *e), typed: false }
            }
            Ty::Str | Ty::Fail(_) => value(self.r, self.p, ty),
            ty => self.expr(ty, d),
        }
    }
    /// The next of several values that are worked out one after the other. Now and then one
    /// is a plain variable and a later one changes that variable, too late for the first.
    fn listed(&mut self, ty: Ty, d: u32, read: &mut Option<Spot>) -> Expr {
        if d == 0 || !self.p.copy(ty) {
            return self.expr(ty, d);
        }
        if let Some(s) = read.take_if(|_| self.r.chance(60)) {
            // The condition runs first, and may move things. With one, the earlier value lives in
            // one block and is used in another.
            let when = self.r.chance(35).then(|| self.expr(Ty::Bool, d - 1));
            let mut c = self.spots(Use::Write, &|t| t.is_int() || matches!(t, Ty::Bool | Ty::F32 | Ty::F64));
            c.retain(|x| x.at.0 == s.at.0 && x.at.1.starts_with(&s.at.1));
            let mut stmts = vec![];
            if !c.is_empty() {
                let s = self.r.pick(&c);
                let p = self.place(s, 0);
                let x = literal(self.r, s.ty);
                let change = if s.ty.is_int() && self.r.chance(50) { Expr::OpAssign(Op::Xor, b(p), b(x)) } else { Expr::Assign(b(p), b(x)) };
                stmts.push(Stmt::Expr(change, true));
            }
            if let Some(c) = when {
                stmts = vec![Stmt::Expr(Expr::If(b(c), Block { stmts, tail: None }, None), true)];
            }
            return Expr::Block(Block { stmts, tail: Some(b(self.expr(ty, d - 1))) });
        }
        if self.r.chance(15) {
            if let Some(s) = self.choose(Use::Write, &|t| t == ty).filter(|s| self.allowed(&s.at, Use::Read)) {
                let e = self.place(&s, 0);
                *read = Some(s);
                return e;
            }
        }
        self.expr(ty, d)
    }
    /// Both sides of an operator.
    fn sides(&mut self, ty: Ty, d: u32) -> (Expr, Expr) {
        let mut read = None;
        (self.listed(ty, d, &mut read), self.listed(ty, d, &mut read))
    }
    fn big(&mut self, ty: Ty, d: u32) -> Expr {
        let d1 = d - 1;
        match self.r.weighted(&[25, 25, 20, 12, 8, 6, 4]) {
            0 => self.leaf(ty),
            1 => self.build(ty, d1),
            2 => self.call(ty, d).unwrap_or_else(|| self.leaf(ty)),
            3 if self.p.clone_(ty) => match self.choose(Use::Read, &|t| t == ty) {
                Some(s) => {
                    let e = self.place(&s, 1);
                    // `r.clone()` clones what `r` refers to.
                    Expr::Clone(b(match e {
                        Expr::Deref(v) if self.r.chance(80) => *v,
                        e => e,
                    }))
                }
                None => self.leaf(ty),
            },
            4 => self.if_value(ty, d1),
            5 => Expr::Block(self.block(ty, d1, 2)),
            6 => self.loop_value(ty, d1),
            _ => self.leaf(ty),
        }
    }
    /// A value small enough that arithmetic on it seldom overflows.
    fn small(&mut self, ty: Ty, d: u32) -> Expr {
        let tiny = ty.bits() == 8;
        match self.r.below(4) {
            0 => num(self.r.below(if tiny { 12 } else { 100 }) as u128, ty),
            1 => {
                let m = if tiny { 7 } else { *self.r.pick(&[7u128, 10, 97, 1000]) };
                bin(Op::Rem, self.expr(ty, d), num(m, ty))
            }
            _ => {
                let m = if tiny { *self.r.pick(&[1u128, 7, 15]) } else { *self.r.pick(&[1u128, 7, 15, 31, 255, 1023]) };
                let style = if self.r.chance(30) { 1 } else { 0 };
                bin(Op::And, self.expr(ty, d), Expr::Lit { v: m, ty, suffix: false, style })
            }
        }
    }
    fn integer(&mut self, ty: Ty, d: u32) -> Expr {
        let d1 = d - 1;
        match self.r.weighted(&[10, 22, 14, 12, 12, 8, 16, 12, 14, 8, 6, 3, if ty == Ty::Usize { 14 } else { 2 }, 9]) {
            0 => self.leaf(ty),
            1 => {
                let op = *self.r.pick(&[Op::Add, Op::Sub, Op::Mul]);
                if self.r.chance(75) {
                    // Unsigned subtraction still underflows half the time; start from a larger value.
                    let mut x = self.small(ty, d1);
                    if op == Op::Sub && !ty.signed() {
                        x = bin(Op::Add, x, num(if ty.bits() == 8 { 100 } else { 1024 }, ty));
                    }
                    bin(op, x, self.small(ty, d1))
                } else {
                    let (x, y) = self.sides(ty, d1);
                    bin(op, x, y)
                }
            }
            2 => {
                let op = *self.r.pick(&[Op::Div, Op::Rem]);
                let x = self.expr(ty, d1);
                let y = if self.r.chance(80) {
                    match self.r.below(3) {
                        0 => num(1 + self.r.below(if ty.bits() == 8 { 100 } else { 300 }) as u128, ty),
                        1 => bin(Op::Or, self.small(ty, d1), num(1, ty)),
                        _ if ty.signed() => Expr::Neg(b(num(2 + self.r.below(30) as u128, ty))),
                        _ => num(1 << self.r.below(ty.bits().min(32) as usize - 1), ty),
                    }
                } else {
                    self.expr(ty, d1)
                };
                bin(op, x, y)
            }
            3 => {
                let op = *self.r.pick(&[Op::And, Op::Or, Op::Xor]);
                let (x, y) = self.sides(ty, d1);
                bin(op, x, y)
            }
            4 => {
                let op = *self.r.pick(&[Op::Shl, Op::Shr]);
                let x = self.expr(ty, d1);
                // The amount may have any integer type.
                let by = self.int();
                let y = match self.r.below(20) {
                    0..9 => num(self.r.below(ty.bits() as usize) as u128, by),
                    9..18 => bin(Op::And, self.expr(by, d1), num(ty.bits() as u128 - 1, by)),
                    18 => num((ty.bits() as u128 - 1 + self.r.below(3) as u128).min(by.max_u128()), by),
                    _ => self.expr(by, d1),
                };
                bin(op, x, y)
            }
            5 => {
                if ty.signed() && self.r.chance(60) {
                    if self.r.chance(80) { Expr::Neg(b(self.small(ty, d1))) } else { Expr::Neg(b(self.expr(ty, d1))) }
                } else {
                    Expr::Not(b(self.expr(ty, d1)))
                }
            }
            13 => self.number_method(ty, d1),
            6 => {
                let plain: Vec<u32> = self.p.structs.iter().filter(|s| !s.variants.is_empty() && s.all_fields().next().is_none()).map(|s| s.id).collect();
                if !plain.is_empty() && self.r.chance(20) {
                    let t = Ty::S(*self.r.pick(&plain));
                    return Expr::Cast(b(self.expr(t, d1)), ty);
                }
                let from = match self.r.below(100) {
                    0..12 => Ty::Bool,
                    12..24 => Ty::F64,
                    24..32 => Ty::F32,
                    32..42 => Ty::Char,
                    _ => self.int(),
                };
                Expr::Cast(b(self.expr(from, d1)), ty)
            }
            7 => {
                let op = *self.r.pick(&[Op::Add, Op::Sub, Op::Mul]);
                let (x, y) = self.sides(ty, d1);
                Expr::Wrap(op, b(x), b(y))
            }
            8 => match self.call(ty, d) {
                Some(c) => c,
                None => self.leaf(ty),
            },
            9 => self.if_value(ty, d1),
            10 => Expr::Block(self.block(ty, d1, 2)),
            11 => self.loop_value(ty, d1),
            _ if ty == Ty::Usize => match self.choose(Use::Read, &|t| t.item().is_some() || t.textual()) {
                Some(s) => Expr::Len(b(self.place(&s, 0))),
                None => self.leaf(ty),
            },
            _ => self.leaf(ty),
        }
    }
    fn float(&mut self, t: Ty, d: u32) -> Expr {
        let d1 = d - 1;
        match self.r.weighted(&[10, 40, 6, 14, 18, 5, 12, 6, 4, 2]) {
            0 => self.leaf(t),
            1 => {
                let op = [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem][self.r.weighted(&[4, 4, 4, 3, 1])];
                let (x, y) = self.sides(t, d1);
                bin(op, x, y)
            }
            2 => Expr::Neg(b(self.expr(t, d1))),
            3 => {
                let from = if self.r.chance(30) { if t == Ty::F32 { Ty::F64 } else { Ty::F32 } } else { self.int() };
                Expr::Cast(b(self.expr(from, d1)), t)
            }
            4 => {
                let m = if t == Ty::F32 { self.r.weighted(&[8, 8, 6, 6, 6, 8]) } else { self.r.weighted(&[8, 8, 6, 6, 6, 8, 2, 2, 2, 2, 2, 2, 2]) } as u8;
                Expr::Math(m, b(self.expr(t, d1)), None)
            }
            5 if t == Ty::F64 => Expr::Math(13 + self.r.below(2) as u8, b(self.expr(t, d1)), Some(b(self.expr(t, d1)))),
            5 => self.leaf(t),
            6 => self.call(t, d).unwrap_or_else(|| self.leaf(t)),
            7 => self.if_value(t, d1),
            8 => Expr::Block(self.block(t, d1, 2)),
            _ => self.loop_value(t, d1),
        }
    }
    fn boolean(&mut self, d: u32) -> Expr {
        let d1 = d - 1;
        match self.r.weighted(&[8, 34, 10, 10, 10, 8, 5, 6, 3, 8, 14, 12]) {
            0 => self.leaf(Ty::Bool),
            1 => {
                let ty = if self.r.chance(12) { Ty::F64 } else if self.r.chance(10) { Ty::F32 } else { self.int() };
                let op = *self.r.pick(&CMP);
                let mut read = None;
                let n = self.moved.len();
                let x = self.listed(ty, d1, &mut read);
                // Equal and neighbouring values are where comparisons go wrong.
                let y = if self.r.chance(12) && !has_effect(&x) && self.moved.len() == n { x.clone() } else { self.listed(ty, d1, &mut read) };
                bin(op, x, y)
            }
            2 => {
                let op = *self.r.pick(&CMP);
                bin(op, self.expr(Ty::Bool, d1), self.expr(Ty::Bool, d1))
            }
            3 => {
                let op = *self.r.pick(&[Op::And, Op::Or, Op::Xor]);
                bin(op, self.expr(Ty::Bool, d1), self.expr(Ty::Bool, d1))
            }
            4 => {
                let op = *self.r.pick(&[Op::AndAnd, Op::OrOr]);
                let x = self.expr(Ty::Bool, d1);
                // `x || return 5`
                let y = if self.r.chance(6) { self.jump(d1) } else { None };
                let y = match y {
                    Some(y) => y,
                    None => self.short_circuit_rhs(d1),
                };
                bin(op, x, y)
            }
            5 => Expr::Not(b(self.expr(Ty::Bool, d1))),
            6 => self.call(Ty::Bool, d).unwrap_or(Expr::Bool(true)),
            7 => self.if_value(Ty::Bool, d1),
            8 => Expr::Block(self.block(Ty::Bool, d1, 2)),
            9 => {
                let Some(ty) = any_type(self.r, self.p, 100).filter(|t| self.p.eq(*t)) else { return self.leaf(Ty::Bool) };
                let op = if self.r.chance(60) { Op::Eq } else { Op::Ne };
                let (x, y) = self.operands(ty, d1);
                bin(op, x, y)
            }
            11 => self.is_it(d1).unwrap_or_else(|| self.leaf(Ty::Bool)),
            _ => self.question(d1),
        }
    }
    /// Two sides of a comparison, which only looks at them.
    fn operands(&mut self, ty: Ty, d: u32) -> (Expr, Expr) {
        self.briefly(|g| (g.shown(ty, d), g.shown(ty, d)))
    }
    /// A value that is not a place, so that borrowing it borrows nothing else.
    fn temporary(&mut self, ty: Ty, d: u32) -> Expr {
        let e = self.expr(ty, d);
        if e.is_place() { Expr::Block(Block::value(e)) } else { e }
    }
    /// The right side may never run. In seed 232027 a matches! binding
    /// moves self on the left, and only the right side reinitializes it.
    fn short_circuit_rhs(&mut self, d: u32) -> Expr {
        let before = self.moved.clone();
        let rhs = self.expr(Ty::Bool, d);
        self.also(before);
        rhs
    }
    /// Add moves that happened on another path.
    fn also(&mut self, other: Vec<Path>) {
        for m in other {
            if !self.moved.contains(&m) {
                self.moved.push(m);
            }
        }
    }
    fn if_value(&mut self, ty: Ty, d: u32) -> Expr {
        if d > 0 && self.r.chance(45) {
            if let Some(e) = self.chosen(ty, d) {
                return e;
            }
        }
        let c = self.expr(Ty::Bool, d);
        let before = self.moved.clone();
        let then = if self.r.chance(10) { self.jump_block(d) } else { None };
        // One branch must keep a real type, or the whole `if` would have type `!`.
        let jumped = then.is_some();
        let then = then.unwrap_or_else(|| self.block(ty, d, 1));
        let after = std::mem::replace(&mut self.moved, before);
        let other = if self.r.chance(25) && d > 0 {
            match self.if_value(ty, d - 1) {
                e @ Expr::If(..) => e,
                e => Expr::Block(Block::value(e)),
            }
        } else {
            let x = if !jumped && self.r.chance(8) { self.jump_block(d) } else { None };
            let x = x.unwrap_or_else(|| self.block(ty, d, 1));
            Expr::Block(x)
        };
        self.also(after);
        Expr::If(b(c), then, Some(b(other)))
    }
    /// A block that leaves by `return`, `break` or `continue`.
    fn jump_block(&mut self, d: u32) -> Option<Block> {
        let j = self.jump(d)?;
        Some(if self.r.chance(50) { Block::value(j) } else { Block::stmt(j) })
    }
    fn jump(&mut self, d: u32) -> Option<Expr> {
        if self.still {
            return None;
        }
        let d = d.min(2);
        if let Some(l) = self.loops.last().filter(|_| self.refill.is_none()) {
            if l.cont && self.r.chance(30) {
                return Some(Expr::Continue);
            }
            if self.r.chance(60) {
                if l.ty == Ty::Unit {
                    return Some(self.break_with(None, d));
                }
                let ty = l.ty;
                return Some(self.break_with(Some(ty), d));
            }
        }
        if self.ret == Ty::Unit {
            return Some(Expr::Return(None));
        }
        if let Ty::R(_) = self.ret {
            return self.returned(d).map(|e| Expr::Return(Some(b(e))));
        }
        // Nothing after the jump sees its moves.
        let (moved, inside) = (self.moved.clone(), std::mem::take(&mut self.inside));
        let refill = self.refill.take();
        let loops = std::mem::take(&mut self.loops);
        let e = self.expr(self.ret, d);
        (self.moved, self.inside, self.refill, self.loops) = (moved, inside, refill, loops);
        Some(Expr::Return(Some(b(e))))
    }
    /// `break`, whose moves are seen by what follows the loop. The value may take what
    /// belongs to the outside, so it may not `continue` after that.
    fn break_with(&mut self, ty: Option<Ty>, d: u32) -> Expr {
        let l = self.loops.last_mut().unwrap();
        let cont = std::mem::replace(&mut l.cont, false);
        let (moved, inside) = (self.moved.clone(), std::mem::replace(&mut self.inside, l.inside));
        let value = ty.map(|t| b(self.expr(t, d)));
        self.inside = inside;
        let after = std::mem::replace(&mut self.moved, moved);
        let l = self.loops.last_mut().unwrap();
        l.moved.extend(after);
        l.cont = cont;
        Expr::Break(value)
    }
    fn call(&mut self, ret: Ty, d: u32) -> Option<Expr> {
        // What a returned reference refers to.
        if !matches!(ret, Ty::R(_)) && self.p.copy(ret) && ret != Ty::Text && self.r.chance(25) {
            let mode = if self.r.chance(50) || ret.refers() { Mode::Ref } else { Mode::Mut };
            if self.fns.iter().any(|f| f.ret == refer(ret, mode)) {
                return self.briefly(|g| g.call(refer(ret, mode), d)).map(|e| Expr::Deref(b(e)));
            }
        }
        // Inside a recursive group: at most two calls back, each one level down.
        if let (Some(n), true) = (self.depth_var, self.self_calls < 2 && self.r.chance(50)) {
            let c: Vec<usize> = (0..self.group.len()).filter(|&i| self.group[i].ret == ret).collect();
            if !c.is_empty() && self.loops.is_empty() {
                self.self_calls += 1;
                let f = self.group[*self.r.pick(&c)].clone();
                let first = f.params[f.counter().unwrap()].ty;
                let down = bin(Op::Sub, Expr::Var(n.v), num(1, n.ty));
                let down = if first == n.ty { down } else { Expr::Cast(b(down), first) };
                return Some(self.apply(&f, Some(down), d.saturating_sub(2)));
            }
        }
        let c: Vec<usize> = (0..self.fns.len()).filter(|&i| self.fns[i].ret == ret).collect();
        if c.is_empty() {
            return None;
        }
        let f = &self.fns[*self.r.pick(&c)];
        let count = f.counter().map(|i| num(self.r.below(6) as u128, f.params[i].ty));
        Some(self.apply(f, count, d - 1))
    }
    /// A call with random arguments, except for the counter of a recursive function.
    fn apply(&mut self, f: &Func, mut count: Option<Expr>, d: u32) -> Expr {
        let n = self.locks.len();
        let mut args = vec![];
        let mut read = None;
        let (keep, exact) = (self.keep, std::mem::take(&mut self.exact));
        // What the result borrows.
        let mut stay = vec![];
        for (i, p) in f.params.iter().enumerate() {
            self.keep = keep && p.tied;
            let from = self.locks.len();
            let a = match count.take_if(|_| f.counter() == Some(i)) {
                Some(c) => c,
                None if p.mode == Mode::Val => self.listed(p.ty, d, &mut read),
                None => self.arg(p, d),
            };
            args.push(a);
            if p.tied {
                stay.extend_from_slice(&self.locks[from..]);
            }
        }
        (self.keep, self.exact) = (keep, exact);
        self.locks.truncate(n);
        self.locks.extend(stay);
        Expr::Call(f.id, args)
    }
    /// An argument. A borrow stays until the call is made, that is, during all later arguments.
    fn arg(&mut self, p: &Param, d: u32) -> Expr {
        let how = match p.mode {
            Mode::Val => return self.expr(p.ty, d),
            Mode::Str => return self.look(true, d),
            Mode::Ref | Mode::Slice => Use::Read,
            Mode::Mut | Mode::SliceMut => Use::BorrowMut,
        };
        let slice = p.mode.slice();
        let fits = |t: Ty| if slice { t.item() == Some(p.ty) } else { t == p.ty };
        let m = how == Use::BorrowMut;
        if d > 0 && self.r.chance(12) {
            if let Some(e) = self.call(refer(p.ty, p.mode), d) {
                return e;
            }
        }
        // A slice as a whole is no place, but it can be passed on.
        let pass: Vec<usize> = (0..self.scope.len())
            .filter(|&i| slice && self.visible().contains(&i) && self.scope[i].ty == p.ty && matches!((self.scope[i].mode, m), (Mode::Slice, false) | (Mode::SliceMut, _)))
            .filter(|&i| self.allowed(&(i, vec![]), how))
            .collect();
        // To be kept as it is, it would move, or have another type.
        let whole = |g: &Self, i: usize| !g.exact || !g.scope[i].mode.writes();
        if !pass.is_empty() && self.r.chance(50) {
            let i = *self.r.pick(&pass);
            self.hold(&(i, vec![]), m);
            let e = Expr::Var(self.scope[i].v);
            return if self.r.chance(30) { Expr::Ref(m, b(self.cut(e, m, d))) } else if whole(self, i) { e } else { Expr::Ref(m, b(Expr::Deref(b(e)))) };
        }
        if slice && !m && p.ty == Ty::U8 && self.r.chance(30) {
            return Expr::Meth("as_bytes", vec![self.look(false, d)]);
        }
        if self.keep || self.r.chance(85) {
            if let Some(s) = self.choose(how, &fits) {
                let e = self.place(&s, 1);
                let all = s.at.1.is_empty();
                self.hold(&s.at, m);
                if slice && !m && matches!(s.ty, Ty::V(_)) && self.r.chance(10) {
                    return Expr::Meth("as_slice", vec![e]);
                }
                if slice && (self.exact || self.r.chance(35)) {
                    return Expr::Ref(m, b(self.cut(e, m, d)));
                }
                return match e {
                    // A reference passed on as it is.
                    Expr::Deref(v) if all && self.r.chance(85) && whole(self, s.at.0) => *v,
                    e => Expr::Ref(m, b(e)),
                };
            }
        }
        if self.keep {
            // Constants live forever.
            self.fixed = true;
            self.lost |= p.mode != Mode::Ref || p.ty.big() || p.ty == Ty::Text;
            return Expr::Ref(m, b(literal(self.r, p.ty)));
        }
        let ty = if !slice { p.ty } else if self.r.chance(50) { arr(p.ty, 1 + self.r.below(4)) } else { vec_of(p.ty) };
        let e = if slice { self.build(ty, d.min(1)) } else { self.temporary(ty, d) };
        Expr::Ref(m, b(e))
    }
    fn assign(&mut self, d: u32) -> Option<Expr> {
        let mut s = self.choose(Use::Write, &|_| true)?;
        // Changes that callers can see are the most interesting ones.
        for _ in 0..if self.r.chance(45) { 4 } else { 0 } {
            if self.scope[s.at.0].mode == Mode::Val {
                s = self.choose(Use::Write, &|_| true)?;
            }
        }
        let ty = s.ty;
        let before = self.moved.clone();
        if !(ty.is_int() || ty.is_float() || ty == Ty::Bool) || self.r.chance(35) {
            // `x = f(x)` may move `x` even in a loop, as it comes back at once.
            let old = std::mem::replace(&mut self.refill, (!s.at.1.contains(&Step::Item)).then(|| s.at.clone()));
            let x = self.expr(ty, d);
            self.refill = old;
            if !self.allowed_if(&s.at, Use::Write, s.ends) {
                // The value is dropped again, and with it whatever it brought back.
                self.also(before);
                return None;
            }
            // The place is worked out after the value.
            let p = self.place(&s, 1);
            self.moved.retain(|m| !(m.0 == s.at.0 && m.1.starts_with(&s.at.1)));
            return Some(Expr::Assign(b(p), b(x)));
        }
        if self.moved.iter().any(|m| overlap(m, &s.at)) {
            return None;
        }
        let (op, x) = if ty == Ty::Bool {
            (*self.r.pick(&[Op::And, Op::Or, Op::Xor]), self.expr(ty, d))
        } else if ty.is_float() {
            (*self.r.pick(&[Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem]), self.expr(ty, d))
        } else {
            let ops = [Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem, Op::And, Op::Or, Op::Xor, Op::Shl, Op::Shr];
            let op = ops[self.r.weighted(&[14, 6, 5, 8, 8, 10, 10, 14, 5, 8])];
            let rhs = match op {
                Op::Shl | Op::Shr => {
                    let by = self.int();
                    num(self.r.below(ty.bits() as usize) as u128, by)
                }
                Op::Div | Op::Rem => bin(Op::Or, self.small(ty, d), num(1, ty)),
                Op::Add | Op::Sub | Op::Mul => self.small(ty, d),
                _ => self.expr(ty, d),
            };
            (op, rhs)
        };
        if !self.allowed_if(&s.at, Use::Write, s.ends) || self.moved.iter().any(|m| overlap(m, &s.at)) {
            self.also(before);
            return None;
        }
        let p = self.place(&s, 1);
        Some(Expr::OpAssign(op, b(p), b(x)))
    }

    /// Run `f` in a nested scope.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let (n, h) = (self.scope.len(), self.held.len());
        let x = f(self);
        self.scope.truncate(n);
        self.held.truncate(h);
        self.moved.retain(|m| m.0 < n);
        x
    }
    /// Write the body of a loop with `f`: what is outside may not be moved in it.
    fn looped<T>(&mut self, ty: Ty, cont: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let (inside, refill, before) = (self.inside, self.refill.take(), self.moved.clone());
        self.loops.push(LoopCtx { ty, cont, inside, moved: vec![] });
        self.inside = self.scope.len();
        let x = f(self);
        let l = self.loops.pop().unwrap();
        let n = self.inside;
        (self.inside, self.refill) = (inside, refill);
        // It may run no time at all, and leave at any `break`.
        self.also(before);
        self.also(l.moved);
        self.moved.retain(|m| m.0 < n);
        x
    }
    /// A loop that steps a counter and has room for a body.
    /// `value` makes it a `loop` whose `break` carries a value of that type.
    fn counted(&mut self, value: Option<Ty>, d: u32) -> Block {
        self.nested(|g| {
            let ty = g.int();
            let i = g.name();
            let k = [1, 2, 3, 5, 9, 17][g.r.below(6)] as u128;
            let down = value.is_none() && g.r.chance(20);
            let start = if down { num(k, ty) } else { num(0, ty) };
            let mut stmts = vec![Stmt::Let { v: i, mutable: true, ty, typed: g.r.chance(40), init: Some(start) }];
            g.declare(i, ty, true);
            g.held.push(i);
            let bump = Stmt::Expr(Expr::OpAssign(if down { Op::Sub } else { Op::Add }, b(Expr::Var(i)), b(num(1, ty))), true);
            let more = if down { bin(Op::Gt, Expr::Var(i), num(0, ty)) } else { bin(*g.r.pick(&[Op::Lt, Op::Ne]), Expr::Var(i), num(k, ty)) };
            let plain_loop = value.is_none() && g.r.chance(30);
            let more = if value.is_none() && !plain_loop && g.r.chance(25) {
                // `break` may not appear in a loop's own condition, which runs again and again.
                let extra = g.looped(Ty::Unit, false, |g| {
                    let loops = std::mem::take(&mut g.loops);
                    let e = g.expr(Ty::Bool, d.min(2));
                    g.loops = loops;
                    e
                });
                bin(Op::AndAnd, more, extra)
            } else {
                more
            };
            let at_end = g.r.chance(40);
            let unit = value.is_none();
            let (first, body) = g.looped(value.unwrap_or(Ty::Unit), !at_end, |g| {
                // The way out stands first in the body, so it is written first.
                let first = (!unit || plain_loop).then(|| g.break_with(value, d.min(2)));
                let mut body = g.block(Ty::Unit, d, 3);
                // A block with a tail cannot take more statements after it.
                if let Some(t) = body.tail.take() {
                    body.stmts.push(Stmt::Expr(*t, true));
                }
                (first, body)
            });
            let mut all = vec![];
            if let Some(out) = first {
                let stop = match &more {
                    Expr::Bin(Op::Gt, x, y) => Expr::Bin(Op::Le, x.clone(), y.clone()),
                    Expr::Bin(_, x, y) => Expr::Bin(Op::Ge, x.clone(), y.clone()),
                    _ => unreachable!(),
                };
                all.push(Stmt::Expr(Expr::If(b(stop), Block::stmt(out), None), false));
            }
            if at_end {
                all.extend(body.stmts);
                all.push(bump);
            } else {
                all.push(bump);
                all.extend(body.stmts);
            }
            let body = Block { stmts: all, tail: None };
            let whole = if value.is_some() || plain_loop { Expr::Loop(body) } else { Expr::While(b(more), body) };
            if value.is_some() {
                return Block { stmts, tail: Some(b(whole)) };
            }
            stmts.push(Stmt::Expr(whole, g.r.chance(20)));
            Block { stmts, tail: None }
        })
    }
    fn loop_value(&mut self, ty: Ty, d: u32) -> Expr {
        Expr::Block(self.counted(Some(ty), d.min(2)))
    }
    fn for_loop(&mut self, d: u32) -> Expr {
        // Elements of an array are copied, those of a vector are taken.
        let lists: Vec<Ty> = self.p.arrays.iter().copied().filter(|t| t.item().is_some() && (self.p.copy(*t) || matches!(t, Ty::V(_)))).collect();
        let (iter, ty) = if self.r.chance(35) && !lists.is_empty() {
            let t = *self.r.pick(&lists);
            (Iter::Each(b(self.expr(t, d.min(2)))), t.item().unwrap())
        } else {
            let ty = self.int();
            let all = self.r.chance(35);
            let (x, y) = match self.r.below(10) {
                // Up to and over the edges of the type.
                0 => {
                    let k = self.r.below(3) as u128;
                    let top = ty.max_u128();
                    (Expr::Lit { v: top - k, ty, suffix: false, style: 0 }, if self.r.chance(50) { Expr::Known(ty, 0) } else { num(top, ty) })
                }
                1 if ty.signed() => (Expr::Neg(b(num(1 + self.r.below(4) as u128, ty))), num(self.r.below(4) as u128, ty)),
                2 => (self.small(ty, d.min(1)), self.small(ty, d.min(1))),
                3 if ty == Ty::Usize => match self.choose(Use::Read, &|t| t.item().is_some()) {
                    Some(s) => (num(0, ty), Expr::Len(b(self.place(&s, 0)))),
                    None => (num(0, ty), num(3, ty)),
                },
                4 => (num(0, ty), bin(Op::And, self.expr(ty, d.min(2)), num(7, ty))),
                _ => (num(self.r.below(3) as u128, ty), num(self.r.below(9) as u128, ty)),
            };
            let step = self.r.chance(15).then(|| if self.r.chance(80) { num(1 + self.r.below(4) as u128, Ty::Usize) } else { self.small(Ty::Usize, 1) });
            (Iter::Range(b(Range { from: x, to: y, closed: all, rev: self.r.chance(15), step })), ty)
        };
        let v = self.name();
        let body = self.nested(|g| {
            g.looped(Ty::Unit, true, |g| {
                // Every round has its own, so it may be moved.
                g.declare(v, ty, false);
                g.block(Ty::Unit, d, 3)
            })
        });
        Expr::For(v, iter, body)
    }

    /// The loops people write over arrays and slices, with neighbours, guards and ends that a
    /// compiler can use to leave out checks. Some go one too far.
    fn walk(&mut self) -> Option<Expr> {
        let p = self.p;
        let mut c = self.spots(Use::Read, &|t| t != Ty::Unit && p.copy(t) && (!t.big() || p.eq(t)));
        c.retain(|s| s.lens.len() == 1 && s.at.1.last() == Some(&Step::Item));
        if c.is_empty() {
            return None;
        }
        let s = c.swap_remove(self.r.below(c.len()));
        let writes = self.allowed(&s.at, Use::Write);
        let Expr::Index(base, _) = self.place(&s, 0) else { return None };
        let held = self.held.len();
        self.held.push(self.scope[s.at.0].v);
        let small = |k: usize| num(k as u128, Ty::Usize);
        // Writing to a vector, its length must be asked for before.
        let first = (writes && s.lens[0] == Len::Vector).then(|| Stmt::Let { v: 172, mutable: false, ty: Ty::Usize, typed: false, init: Some(Expr::Len(base.clone())) });
        let n = match s.lens[0] {
            Len::Vector if writes => Expr::Var(172),
            Len::Array(n) if self.r.chance(40) => small(n),
            _ => Expr::Len(base.clone()),
        };
        let end = match self.r.below(10) {
            0..5 => n.clone(),
            5..8 => bin(Op::Sub, n.clone(), small(1 + self.r.below(2))),
            8 => small(self.r.below(7)),
            _ => match self.choose(Use::Read, &|t| t == Ty::Usize).filter(|s| s.at.1.is_empty()) {
                Some(s) => {
                    self.held.push(self.scope[s.at.0].v);
                    bin(Op::And, self.place(&s, 0), small(7))
                }
                None => n.clone(),
            },
        };
        let i = self.name();
        self.held.truncate(held);
        let at = || Expr::Var(i);
        // An index, and what must hold for it to be in range.
        let index = |g: &mut Self| {
            let c = 1 + g.r.below(2);
            let (e, safe) = match g.r.below(8) {
                0 | 1 => (at(), bin(Op::Lt, at(), n.clone())),
                2 => (bin(Op::Sub, at(), small(c)), bin(Op::Ge, at(), small(c))),
                3 => (bin(Op::Add, at(), small(c)), bin(Op::Lt, bin(Op::Add, at(), small(c)), n.clone())),
                4 => (bin(Op::Sub, bin(Op::Sub, n.clone(), small(1)), at()), bin(Op::Lt, at(), n.clone())),
                5 => (Expr::Wrap(Op::Sub, b(at()), b(small(c))), bin(Op::Gt, at(), small(c - 1))),
                6 => {
                    let odd = bin(Op::Eq, bin(Op::And, at(), small(1)), small(1));
                    let other = if g.r.chance(70) { bin(Op::Sub, n.clone(), small(1)) } else { n.clone() };
                    (Expr::If(b(odd), Block::value(at()), Some(b(Expr::Block(Block::value(other))))), bin(Op::Lt, at(), n.clone()))
                }
                _ => (bin(Op::Rem, at(), n.clone()), bin(Op::Lt, at(), small(9))),
            };
            (e, g.r.chance(70).then_some(safe))
        };
        let mut body = vec![];
        for _ in 0..1 + self.r.below(2) {
            let ((x, p), (y, q)) = (index(self), index(self));
            let (x, y) = (Expr::Index(base.clone(), b(x)), Expr::Index(base.clone(), b(y)));
            let look = !writes || self.r.chance(40);
            let e = if look && s.ty.big() {
                // With a branch on the right, the place on the left must outlive a block.
                let y = if self.r.chance(50) {
                    let first = Expr::Index(base.clone(), b(small(0)));
                    Expr::If(b(bin(Op::Gt, at(), small(1))), Block::value(y), Some(b(Expr::Block(Block::value(first)))))
                } else {
                    y
                };
                Expr::Print(LINE, vec![Part::Arg(bin(Op::Eq, x, y), PLAIN)])
            } else if look {
                let f = self.format(s.ty);
                Expr::Print(LINE, vec![Part::Arg(x, f), Part::Text(" ".into()), Part::Arg(y, f)])
            } else if s.ty.is_int() && self.r.chance(50) {
                Expr::OpAssign(Op::Xor, b(x), b(y))
            } else {
                Expr::Assign(b(x), b(y))
            };
            let e = Stmt::Expr(e, true);
            body.push(match (p, q) {
                (Some(p), Some(q)) => Stmt::Expr(Expr::If(b(bin(Op::AndAnd, p, q)), Block { stmts: vec![e], tail: None }, None), false),
                (Some(p), None) | (None, Some(p)) => Stmt::Expr(Expr::If(b(p), Block { stmts: vec![e], tail: None }, None), false),
                _ => e,
            });
        }
        let (start, closed) = (small(self.r.below(3) / 2), self.r.chance(12));
        if self.r.chance(60) {
            let range = Range { from: start, to: end, closed, rev: self.r.chance(20), step: None };
            let l = Expr::For(i, Iter::Range(b(range)), Block { stmts: body, tail: None });
            return Some(match first {
                Some(n) => Expr::Block(Block { stmts: vec![n, Stmt::Expr(l, false)], tail: None }),
                None => l,
            });
        }
        body.push(Stmt::Expr(Expr::OpAssign(Op::Add, b(at()), b(small(1))), true));
        let more = bin(if closed { Op::Le } else { Op::Lt }, at(), end);
        let mut stmts: Vec<Stmt> = first.into_iter().collect();
        stmts.push(Stmt::Let { v: i, mutable: true, ty: Ty::Usize, typed: self.r.chance(40), init: Some(start) });
        stmts.push(Stmt::Expr(Expr::While(b(more), Block { stmts: body, tail: None }), false));
        Some(Expr::Block(Block { stmts, tail: None }))
    }

    fn assertion(&mut self, d: u32) -> Expr {
        let old = std::mem::replace(&mut self.barrier, self.scope.len());
        let big = any_type(self.r, self.p, 25).filter(|t| self.p.eq(*t) && self.p.debug(*t));
        let e = if let Some(ty) = big {
            let (x, y) = self.operands(ty, d.min(1));
            Expr::AssertCmp(self.r.chance(50), b(x), b(y), vec![])
        } else if self.r.chance(12) {
            let n = self.locks.len();
            let x = self.look(false, d.min(1));
            let y = self.look(false, d.min(1));
            self.locks.truncate(n);
            Expr::AssertCmp(self.r.chance(30), b(x), b(y), vec![])
        } else {
            let ty = if self.r.chance(20) { Ty::Bool } else { self.int() };
            let x = self.expr(ty, d.min(2));
            match self.r.below(12) {
                0 => Expr::AssertCmp(self.r.chance(50), b(x), b(self.expr(ty, 1)), vec![]),
                1 => Expr::Assert(b(self.expr(Ty::Bool, 2)), vec![]),
                2..5 => Expr::Assert(b(bin(Op::OrOr, Expr::Bool(true), self.short_circuit_rhs(1))), vec![]),
                _ if has_effect(&x) => Expr::Assert(b(Expr::Bool(true)), vec![]),
                5..9 => Expr::AssertCmp(true, b(x.clone()), b(x), vec![]),
                _ => Expr::AssertCmp(false, b(x.clone()), b(Expr::Not(b(x))), vec![]),
            }
        };
        let mut e = e;
        if let (Expr::Assert(_, m) | Expr::AssertCmp(_, _, _, m), true) = (&mut e, self.r.chance(25)) {
            // The message is only made when the check fails, and nothing comes after it.
            let moved = self.moved.clone();
            *m = self.parts_to_print(1);
            self.moved = moved;
        }
        self.barrier = old;
        e
    }

    /// A block of about `n` statements that ends in a value of type `ty`.
    fn block(&mut self, ty: Ty, d: u32, n: usize) -> Block {
        self.nested(|g| {
            let mut out = vec![];
            let count = if n == 1 { if g.r.chance(70) { 0 } else { 1 } } else { g.r.below(n + 1) };
            for _ in 0..count {
                g.stmt(d, &mut out);
            }
            let tail = if ty == Ty::Unit {
                match g.r.below(10) {
                    0 => g.assign(d.min(1)).map(b),
                    1 => Some(b(Expr::Unit)),
                    2 => Some(b(g.print(1))),
                    _ => None,
                }
            } else {
                Some(b(g.expr(ty, d)))
            };
            Block { stmts: out, tail }
        })
    }
    /// Two blocks of which only one runs.
    fn either<T>(&mut self, f: impl FnOnce(&mut Self) -> T, g: impl FnOnce(&mut Self) -> T) -> (T, T) {
        let before = self.moved.clone();
        let x = f(self);
        let after = std::mem::replace(&mut self.moved, before);
        let y = g(self);
        self.also(after);
        (x, y)
    }
    fn stmt(&mut self, d: u32, out: &mut Vec<Stmt>) {
        let (keep, exact, n) = (std::mem::take(&mut self.keep), std::mem::take(&mut self.exact), self.locks.len());
        self.statement(d, out);
        (self.keep, self.exact) = (keep, exact);
        self.locks.truncate(n);
    }
    fn statement(&mut self, d: u32, out: &mut Vec<Stmt>) {
        self.budget -= 1;
        let d1 = d.saturating_sub(1);
        match self.r.weighted(&[30, 6, 24, 10, 7, 10, 4, 4, 5, 3, 2, 1, 2, 1, 7, 7, 18, 10, 1, 22, 7, 5, 14, 10, 6]) {
            0 => {
                let ty = if self.r.chance(3) { Ty::Unit } else { self.ty() };
                let mutable = self.r.chance(60);
                let init = self.expr(ty, d);
                let v = self.name();
                out.push(Stmt::Let { v, mutable, ty, typed: self.r.chance(35), init: Some(init) });
                self.declare(v, ty, mutable);
            }
            1 => {
                // Declared now, assigned later, on every path.
                let (ty, v, mutable) = (self.ty(), self.name(), self.r.chance(40));
                out.push(Stmt::Let { v, mutable, ty, typed: self.r.chance(70), init: None });
                let held = self.held.len();
                self.held.push(v);
                // An outer variable of the same name cannot be reached any more.
                self.hidden.push(v);
                let set = |g: &mut Self| Stmt::Expr(Expr::Assign(b(Expr::Var(v)), b(g.expr(ty, d1))), true);
                if self.r.chance(50) && d > 0 {
                    let c = self.expr(Ty::Bool, d1);
                    let arm = |g: &mut Self| {
                        g.nested(|g| {
                            let mut stmts = vec![];
                            if g.r.chance(40) {
                                g.stmt(d1, &mut stmts);
                            }
                            stmts.push(set(g));
                            Block { stmts, tail: None }
                        })
                    };
                    let (x, y) = self.either(arm, arm);
                    out.push(Stmt::Expr(Expr::If(b(c), x, Some(b(Expr::Block(y)))), false));
                } else {
                    let s = set(self);
                    out.push(s);
                }
                self.held.truncate(held);
                self.hidden.pop();
                self.declare(v, ty, mutable);
            }
            2 => {
                if let Some(a) = self.assign(d1.max(1)) {
                    out.push(Stmt::Expr(a, true));
                }
            }
            3 if d > 0 => {
                let c = self.expr(Ty::Bool, d1);
                let kind = self.r.below(4);
                let (t, e) = self.either(
                    |g| Some(b(Expr::Block(g.block(Ty::Unit, d1, 2)))),
                    |g| match kind {
                        0 | 1 => None,
                        2 => Some(b(Expr::Block(g.block(Ty::Unit, d1, 2)))),
                        _ => {
                            let c = g.expr(Ty::Bool, d1);
                            let last = g.r.chance(50);
                            let (t, e) = g.either(|g| Some(g.block(Ty::Unit, d1, 1)), |g| last.then(|| g.block(Ty::Unit, d1, 1)));
                            Some(b(Expr::If(b(c), t.unwrap(), e.map(|e| b(Expr::Block(e))))))
                        }
                    },
                );
                let Some(Expr::Block(t)) = t.map(|t| *t) else { unreachable!() };
                out.push(Stmt::Expr(Expr::If(b(c), t, e), self.r.chance(15)));
            }
            4 if d > 0 => {
                let l = self.counted(None, d1);
                // Sometimes leave the counter visible to the code that follows.
                if self.r.chance(50) && !l.stmts.iter().any(|s| matches!(s, Stmt::Let { v, .. } if self.held.contains(v))) {
                    if let Stmt::Let { v, ty, .. } = l.stmts[0] {
                        self.declare(v, ty, true);
                    }
                    out.extend(l.stmts);
                } else {
                    out.push(Stmt::Expr(Expr::Block(l), self.r.chance(20)));
                }
            }
            5 => out.push(Stmt::Expr(self.print(d1), true)),
            6 => out.push(Stmt::Expr(self.assertion(d1), true)),
            7 => {
                let c = self.expr(Ty::Bool, d1);
                if let Some(j) = self.jump_block(d1) {
                    out.push(Stmt::Expr(Expr::If(b(c), j, None), false));
                }
            }
            8 => {
                // Mostly for its effect on what it borrows.
                let c: Vec<&Func> = self.fns.iter().filter(|f| f.params.iter().any(|p| matches!(p.mode, Mode::Mut | Mode::SliceMut))).collect();
                if !c.is_empty() && self.r.chance(70) {
                    let f = *self.r.pick(&c);
                    let count = f.counter().map(|i| num(self.r.below(6) as u128, f.params[i].ty));
                    let c = self.apply(f, count, d1);
                    out.push(Stmt::Expr(c, true));
                } else {
                    let ty = self.ty();
                    let c = if d > 0 { self.call(ty, d) } else { None };
                    out.extend(c.map(|c| Stmt::Expr(c, true)));
                }
            }
            9 => {
                let x = self.block(Ty::Unit, d1, 3);
                out.push(Stmt::Expr(Expr::Block(x), self.r.chance(20)));
            }
            10 => {
                let ty = self.ty();
                out.push(Stmt::Expr(self.expr(ty, d1), true));
            }
            11 => out.push(Stmt::Empty),
            12 => out.push(Stmt::Comment(
                self.r
                    .pick(&["// note: } { \" ' /* not open", "/* a /* nested */ comment */", "//// x", "/***/", "/* let y = 1;\n\n } */", "//", "/* \"*/", "// é → 漢"])
                    .to_string(),
            )),
            14 if d > 0 => {
                let l = self.for_loop(d1);
                out.push(Stmt::Expr(l, self.r.chance(15)));
            }
            15 => {
                if let Some(l) = self.walk() {
                    out.push(Stmt::Expr(l, false));
                }
            }
            16 => {
                if let Some(e) = self.grow(d1.min(2)) {
                    out.push(Stmt::Expr(e, true));
                }
            }
            17 if d > 0 => {
                if let Some(l) = self.over(d1) {
                    out.push(Stmt::Expr(l, self.r.chance(10)));
                }
            }
            19 => self.keep_one(d1, out),
            20 => out.extend(self.turn(d1).map(|e| Stmt::Expr(e, false))),
            21 => out.extend(self.through(d1).map(|e| Stmt::Expr(e, true))),
            22 => {
                if let Some(e) = self.chosen(Ty::Unit, d) {
                    out.push(Stmt::Expr(e, self.r.chance(15)));
                }
            }
            23 => self.let_pattern(d1, out),
            24 if d > 0 => out.extend(self.while_let(d1).map(|e| Stmt::Expr(e, false))),
            k => {
                let c = bin(Op::AndAnd, self.expr(Ty::Bool, d1), self.short_circuit_rhs(d1));
                let (moved, barrier) = (self.moved.clone(), self.barrier);
                let p = if k == 18 {
                    // 0, 1, 2 and 101 have a meaning of their own.
                    let n = [3, 7, 100, 255, 256 + 9, -4][self.r.below(6)];
                    let n = if n < 0 { Expr::Neg(b(num(-n as u128, Ty::I32))) } else { num(n as u128, Ty::I32) };
                    Expr::Exit(b(n))
                } else if self.r.chance(50) {
                    Expr::Panic(self.parts_to_print(d1.min(1)))
                } else {
                    Expr::Panic(vec![Part::Text(self.r.pick(&["stop", "a \"quoted\" word", "", "{}"]).to_string())])
                };
                (self.moved, self.barrier) = (moved, barrier);
                out.push(Stmt::Expr(Expr::If(b(c), Block::stmt(p), None), false));
            }
        }
    }
}

/// Whether running the expression twice could differ from running it once,
/// or whether copying it would be too large.
fn has_effect(e: &Expr) -> bool {
    let (mut effect, mut n) = (false, 0);
    e.clone().walk(&mut |x| {
        n += 1;
        effect |= !matches!(
            x,
            Expr::Lit { .. } | Expr::Bool(_) | Expr::Var(_) | Expr::Const(_) | Expr::Known(..) | Expr::Neg(_) | Expr::Not(_) | Expr::Deref(_) | Expr::Field(..) | Expr::Index(..) | Expr::Len(_)
                | Expr::Bin(..) | Expr::Wrap(..) | Expr::Math(..) | Expr::Cast(..) | Expr::Char(..) | Expr::Text(..)
        )
    });
    effect || n > 12
}

/// A struct, array or vector of the program, or a String, in `pct` of 100 cases.
fn any_type(r: &mut Rng, p: &Prog, pct: usize) -> Option<Ty> {
    if !r.chance(pct) {
        return None;
    }
    if r.chance(22) {
        return Some(Ty::Str);
    }
    let n = r.below(p.structs.len() * 2 + p.arrays.len());
    if n < p.structs.len() * 2 { Some(Ty::S(p.structs[n / 2].id)) } else { p.arrays.get(n - p.structs.len() * 2).copied() }
}

fn scalar_type(r: &mut Rng) -> Ty {
    match r.below(100) {
        0..2 => Ty::Unit,
        2..13 => Ty::Bool,
        13..22 => Ty::F64,
        22..29 => Ty::F32,
        29..36 => Ty::Char,
        36..42 => Ty::Text,
        _ => INTS[r.weighted(&[20, 12, 10, 10, 16, 6, 9, 5, 6, 6])],
    }
}

pub const FIELDS: [&str; 16] = ["x", "y", "a", "b", "r", "acc", "q", "n1", "len", "z", "w", "next", "clone", "i32x", "self_", "sum"];
pub const METHODS: [&str; 14] = ["get", "set", "len", "x", "sum", "step", "new", "make", "a", "abs", "with", "is", "wrapping_add", "push"];
const STRUCTS: [&str; 10] = ["P", "Vec3", "S", "Node", "Pair", "u8x", "Big_", "T", "Rgb", "Item"];
const CONSTS: [&str; 6] = ["C", "MAX_", "LIMIT", "K_K", "PI", "N"];

/// A name of the list that `taken` does not know, with a number if it must.
pub fn fresh_name(r: &mut Rng, list: &[&str], taken: impl Fn(&str) -> bool) -> String {
    let mut n = 0;
    loop {
        let s = r.pick(list).to_string();
        let s = if n < 6 { s } else { format!("{s}{}", n - 5) };
        if !taken(&s) {
            return s;
        }
        n += 1;
    }
}

/// A struct with about `size` scalars.
pub fn new_struct(r: &mut Rng, p: &mut Prog, size: usize) -> Struct {
    let id = p.id();
    let name = fresh_name(r, &STRUCTS, |n| p.structs.iter().any(|s| s.name == n));
    let mut fields: Vec<Field> = vec![];
    let mut left = size;
    // Often one kind of number only: such structs are passed in registers of one sort.
    let only = r.chance(25).then(|| if r.chance(40) { Ty::F64 } else if r.chance(35) { Ty::F32 } else { scalar_type(r) });
    while left > 0 && fields.len() < 20 {
        let ty = any_type(r, p, 25).filter(|t| {
            let n = p.scalars(*t);
            n.0 + n.1 <= left && n.0 + n.1 > 0
        });
        let ty = ty.unwrap_or_else(|| only.unwrap_or_else(|| scalar_type(r)));
        let n = p.scalars(ty);
        // A text is two scalars, which may be one more than is left.
        left = left.saturating_sub(n.0 + n.1);
        let name = fresh_name(r, &FIELDS, |n| fields.iter().any(|f| f.name == n));
        fields.push(Field { id: p.id(), name, ty, public: r.chance(30) });
    }
    let mut s = Struct { id, name, fields, variants: vec![], derives: Derives::default(), key: r.next() as u32 };
    s.derives = derives(r, p, &s);
    s
}

/// Any derives the fields allow.
pub fn derives(r: &mut Rng, p: &Prog, s: &Struct) -> Derives {
    // What holds more of its own kind can do what the rest of it can. It is printed at once.
    let own = vec_of(Ty::S(s.id));
    let more = s.all_fields().any(|f| f.ty == own);
    let all = |f: &dyn Fn(Ty) -> bool| s.all_fields().all(|x| x.ty == own || f(x.ty));
    let clone = r.chance(70) && all(&|t| p.clone_(t));
    Derives { clone, copy: clone && !more && r.chance(65) && all(&|t| p.copy(t)), debug: (more || r.chance(60)) && all(&|t| p.debug(t)), eq: r.chance(65) && all(&|t| p.eq(t)) }
}

pub fn new_const(r: &mut Rng, p: &mut Prog, ty: Ty) -> Const {
    let id = p.id();
    let name = fresh_name(r, &CONSTS, |n| p.consts.iter().any(|c| c.name == n));
    Const { id, name, ty, value: const_value(r, p, ty), key: r.next() as u32 }
}

/// A constant expression that does not panic.
pub fn const_value(r: &mut Rng, p: &Prog, ty: Ty) -> Expr {
    fn make(r: &mut Rng, p: &Prog, ty: Ty, d: u32) -> Expr {
        let c: Vec<u32> = p.consts.iter().filter(|c| c.ty == ty).map(|c| c.id).collect();
        if !c.is_empty() && r.chance(25) {
            return Expr::Const(*r.pick(&c));
        }
        if d == 0 || r.chance(30) || matches!(ty, Ty::Char | Ty::Text) {
            return if r.chance(10) && (ty.is_int() || ty.is_float()) { Expr::Known(ty, r.below(2) as u8) } else { literal(r, ty) };
        }
        let sub = |r: &mut Rng, t| b(make(r, p, t, d - 1));
        match (ty, r.below(4)) {
            (Ty::Bool, 0) => Expr::Not(sub(r, ty)),
            (Ty::Bool, _) => {
                let t = *r.pick(&INTS);
                Expr::Bin(*r.pick(&CMP), sub(r, t), sub(r, t))
            }
            (_, 0) => {
                let from = *r.pick(&[Ty::F64, Ty::F32, Ty::I32, Ty::U8, Ty::I64, Ty::Usize]);
                Expr::Cast(sub(r, from), ty)
            }
            (Ty::F64 | Ty::F32, _) => Expr::Bin(*r.pick(&[Op::Add, Op::Sub, Op::Mul, Op::Div]), sub(r, ty), sub(r, ty)),
            (_, 1) => Expr::Not(sub(r, ty)),
            _ => Expr::Bin(*r.pick(&[Op::Add, Op::Sub, Op::Mul, Op::Div, Op::Rem, Op::And, Op::Or, Op::Xor]), sub(r, ty), sub(r, ty)),
        }
    }
    for _ in 0..5 {
        let mut e = Block::value(make(r, p, ty, 3));
        infer::settle(&[], ty, &mut e, &Decls::new(p, []));
        let e = *e.tail.unwrap();
        if interp::constant(p, &e).is_some() {
            return e;
        }
    }
    literal(r, ty)
}

/// Structs, arrays and constants for a program.
fn declarations(r: &mut Rng) -> Prog {
    let mut p = Prog { style: r.next() | 1, ..Prog::empty() };
    for _ in 0..r.below(4) + 1 {
        for _ in 0..1 + r.below(3) {
            // Arrays of what is there already.
            let e = any_type(r, &p, 40).filter(|t| p.scalars(*t).0 + p.scalars(*t).1 <= 8).unwrap_or_else(|| scalar_type(r));
            let n = p.scalars(e);
            let t = if r.chance(55) { vec_of(e) } else { arr(e, 1 + r.below((20 / (n.0 + n.1).max(1)).min(9))) };
            if !p.arrays.contains(&t) {
                p.arrays.push(t);
            }
        }
        for _ in 0..if choices() { r.below(3) } else { 0 } {
            let t = new_made(r, &p);
            if !p.arrays.contains(&t) {
                p.arrays.push(t);
            }
        }
        if choices() && r.chance(60) {
            let s = new_enum(r, &mut p);
            p.structs.push(s);
        }
        let size = [0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 8, 9, 12, 16, 20][r.below(17)];
        // Without a field there is nothing to look at, so few of them.
        let size = if size == 0 && r.chance(70) { 3 } else { size };
        let s = new_struct(r, &mut p, size);
        p.structs.push(s);
    }
    for _ in 0..r.below(5) {
        let ty = if r.chance(12) { Ty::F64 } else if r.chance(10) { Ty::F32 } else if r.chance(25) { *r.pick(&[Ty::Bool, Ty::Char, Ty::Text, Ty::Text]) } else { *r.pick(&INTS) };
        let c = new_const(r, &mut p, ty);
        p.consts.push(c);
    }
    p
}

/// A signature with no body yet. `name` is used for a free function.
pub fn signature(r: &mut Rng, p: &mut Prog, name: String, rec: bool) -> Func {
    let id = p.id();
    let mut owner = None;
    let mut name = name;
    if r.chance(45) && !p.structs.is_empty() {
        let s = r.pick(&p.structs).id;
        owner = Some((s, r.below(2) as u8));
        name = fresh_name(r, &METHODS, |n| p.fns.iter().any(|f| f.name == n && f.owner.is_some_and(|o| o.0 == s)));
    }
    let (mut params, mut ret): (Vec<Param>, Ty);
    loop {
        params = vec![];
        if let Some((s, _)) = owner.filter(|_| r.chance(80)) {
            let mode = [Mode::Val, Mode::Ref, Mode::Mut][r.weighted(&[25, 40, 35])];
            params.push(Param { v: SELF, ty: Ty::S(s), mutable: mode == Mode::Val && r.chance(40), mode, tied: false });
        }
        let first = params.len();
        let n = [0, 1, 1, 2, 2, 2, 3, 3, 4, 5, 6, 7, 8, 8][r.below(14)].max(first + rec as usize);
        while params.len() < n {
            let v = r.below(60) as Var;
            if params.iter().any(|p| p.v == v) {
                continue;
            }
            let count = rec && params.len() == first;
            let mut ty = any_type(r, p, 25).unwrap_or_else(|| scalar_type(r));
            let mut mode = Mode::Val;
            if count {
                ty = *r.pick(&INTS);
            } else {
                mode = [Mode::Val, Mode::Ref, Mode::Mut][r.weighted(if ty.big() { &[45, 25, 30] } else { &[80, 3, 10] })];
                let lists: Vec<Ty> = p.arrays.iter().filter_map(|t| t.item()).collect();
                if r.chance(12) && !lists.is_empty() {
                    ty = *r.pick(&lists);
                    mode = if r.chance(50) { Mode::Slice } else { Mode::SliceMut };
                } else if r.chance(9) {
                    (ty, mode) = (Ty::Text, Mode::Str);
                }
                if ty == Ty::Text && mode != Mode::Str {
                    mode = Mode::Val; // Pon refuses references to references.
                }
                if ty.refers() && mode == Mode::Mut {
                    mode = Mode::Ref;
                }
            }
            let mutable = !count && !mode.writes() && r.chance(if mode == Mode::Val { 40 } else { 20 });
            params.push(Param { v, ty, mutable, mode, tied: false });
        }
        ret = match r.below(20) {
            0 | 1 => Ty::Unit,
            2..5 => Ty::Bool,
            5..7 => Ty::F64,
            7 => Ty::F32,
            8 => *r.pick(&[Ty::Char, Ty::Text]),
            9..14 => any_type(r, p, 100).unwrap_or(Ty::I32),
            _ => *r.pick(&INTS),
        };
        if r.chance(22) {
            ret = keep::result(r, p, &mut params).unwrap_or(ret);
        }
        if p.callable(&params, ret) {
            break;
        }
    }
    let head = ["", "", "", "", "pub ", "#[inline]\n", "#[inline(never)] ", "#[inline(always)]\npub ", "#[inline(never)]\n"][r.below(9)];
    Func { id, name, owner, params, ret, body: Block::default(), rec, head: head.into(), key: r.next() as u32 }
}

/// Write a body for `f`, which may call the first `before` functions and, if recursive, its `group`.
pub fn body(r: &mut Rng, p: &Prog, f: &Func, before: usize, group: &[Func], size: i32) -> Block {
    let count = f.counter().map(|i| f.params[i]);
    let mut g = Gen {
        r,
        p,
        fns: &p.fns[..before],
        group: group.to_vec(),
        depth_var: count,
        self_calls: 0,
        scope: f.params.iter().map(|p| Local { v: p.v, ty: p.ty, mutable: p.mutable, mode: p.mode, loans: vec![], temp: false, out: false }).collect(),
        held: count.iter().map(|p| p.v).collect(),
        hidden: vec![],
        loops: vec![],
        barrier: 0,
        inside: 0,
        moved: vec![],
        locks: vec![],
        refill: None,
        keep: false,
        exact: false,
        still: false,
        lost: false,
        fixed: false,
        tied: (0..f.params.len()).filter(|&i| f.params[i].tied).collect(),
        forever: vec![],
        ret: f.ret,
        budget: size,
    };
    let mut stmts = vec![];
    if let Some(n) = count {
        let stop = bin(if n.ty.signed() { Op::Le } else { Op::Eq }, Expr::Var(n.v), num(0, n.ty));
        let out = (f.ret != Ty::Unit).then(|| b(g.result(1)));
        g.moved.clear();
        stmts.push(Stmt::Expr(Expr::If(b(stop), Block::stmt(Expr::Return(out)), None), false));
    }
    let depth = 2 + g.r.below(3) as u32;
    let want = 1 + g.r.below(7);
    for _ in 0..want {
        g.stmt(depth, &mut stmts);
    }
    let d = 2 + g.r.below(3) as u32;
    let result = g.result(d);
    let mut out = Block { stmts, tail: None };
    if f.ret == Ty::Unit {
        out.stmts.push(Stmt::Expr(result, true));
    } else if g.r.chance(15) {
        out.stmts.push(Stmt::Expr(Expr::Return(Some(b(result))), true));
    } else {
        out.tail = Some(b(result));
    }
    infer::settle(&f.params, f.ret, &mut out, &Decls::new(p, p.fns[..before].iter().chain(group)));
    out
}

/// Whether a value may have different forms.
fn forks(p: &Prog, t: Ty) -> bool {
    matches!(t, Ty::O(_) | Ty::Re(_)) || matches!(t, Ty::S(s) if p.get(s).is_some_and(|s| !s.variants.is_empty()))
}
/// What is behind the reference `v`. A dot looks through it by itself.
fn behind(p: &Prog, v: Var, t: Ty) -> Expr {
    if matches!(t, Ty::S(_) | Ty::T(_)) && !forks(p, t) { Expr::Var(v) } else { Expr::Deref(b(Expr::Var(v))) }
}
/// Every scalar inside a value, as expressions to print. Vectors go to `lists`, and what has forms.
fn leaves(p: &Prog, e: Expr, ty: Ty, out: &mut Vec<Expr>, lists: &mut Vec<(Expr, Ty)>) {
    match ty {
        Ty::Unit => {}
        _ if forks(p, ty) => lists.push((e, ty)),
        Ty::T(t) => {
            for (i, t) in t.iter().enumerate() {
                leaves(p, Expr::Field(b(e.clone()), FIRST - i as u32), *t, out, lists);
            }
        }
        Ty::S(s) => {
            for f in p.get(s).map_or(&[][..], |s| &s.fields) {
                leaves(p, Expr::Field(b(e.clone()), f.id), f.ty, out, lists);
            }
        }
        Ty::A(a) => (0..a.1).for_each(|i| leaves(p, Expr::Index(b(e.clone()), b(num(i as u128, Ty::Usize))), a.0, out, lists)),
        Ty::V(_) => lists.push((e, ty)),
        _ => out.push(e),
    }
}
/// Print the value `e`, `depth` loops deep.
fn show(p: &Prog, label: &str, e: Expr, ty: Ty, depth: Var, out: &mut Vec<Stmt>) {
    let line = |parts| Stmt::Expr(Expr::Print(LINE, parts), true);
    // Every other type by itself, to see that it is all there, and part by part.
    let whole = ty.item().is_some() || forks(p, ty) || matches!(ty, Ty::T(_));
    if whole && p.debug(ty) && !matches!(ty, Ty::A(a) if a.1 % 2 == 0) {
        out.push(line(vec![Part::Text(format!("{label} ")), Part::Arg(if let Expr::Deref(r) = e { *r } else { e }, Fmt::new(Conv::Debug))]));
        return;
    }
    let (mut all, mut lists) = (vec![], vec![]);
    leaves(p, e, ty, &mut all, &mut lists);
    for part in all.chunks(8) {
        let mut parts = vec![Part::Text(label.into())];
        for e in part {
            parts.extend([Part::Text(" ".into()), Part::Arg(e.clone(), PLAIN)]);
        }
        out.push(line(parts));
    }
    for (e, ty) in lists {
        if forks(p, ty) {
            let arms = p.choices(ty).into_iter().map(|(id, parts)| {
                let mut stmts = vec![line(vec![Part::Text(format!("{label} form {}", p.structs.iter().flat_map(|s| &s.variants).position(|v| v.id == id).unwrap_or((NONE.wrapping_sub(id) % 9) as usize)))])];
                let names = 110 + depth..;
                let bind = |v| Pat::Bind { v, mode: Mode::Ref, word: false, mutable: false, sub: None };
                for (v, (_, t)) in names.clone().zip(&parts) {
                    show(p, label, behind(p, v, *t), *t, depth + parts.len() as Var, &mut stmts);
                }
                Arm { pat: Pat::Parts(id, names.zip(&parts).map(|(v, f)| (f.0, bind(v))).collect()), guard: None, body: Expr::Block(Block { stmts, tail: None }) }
            });
            out.push(Stmt::Expr(Expr::Match(b(Expr::Ref(false, b(e))), arms.collect()), false));
            continue;
        }
        let t = ty.item().unwrap();
        out.push(line(vec![Part::Text(format!("{label} len ")), Part::Arg(Expr::Len(b(e.clone())), PLAIN)]));
        let v = 110 + depth;
        let mut stmts = vec![];
        show(p, label, behind(p, v, t), t, depth + 1, &mut stmts);
        if !stmts.is_empty() {
            out.push(Stmt::Expr(Expr::For(v, Iter::Refs(0, b(e), None), Block { stmts, tail: None }), false));
        }
    }
}

/// Call `f` and print everything that comes back: the result, and what it changed through
/// references. For a simple call that is `println!("name {}", name(args));`.
pub fn call_stmt(r: &mut Rng, p: &Prog, f: &Func) -> Stmt {
    let mut stmts = vec![];
    let mut changed = vec![];
    // Variables that may be changed while the result is still in use, and those that may only be read.
    let (mut free, mut lent) = (vec![], vec![]);
    let mut args = vec![];
    let (to, mode) = f.ret.split();
    for (i, x) in f.params.iter().enumerate() {
        if f.counter() == Some(i) {
            args.push(num(r.below(9) as u128, x.ty));
            continue;
        }
        if x.mode == Mode::Str {
            let t = literal(r, Ty::Text);
            args.push(if x.tied || r.chance(50) { t } else { Expr::Ref(false, b(Expr::Make("from", vec![t]))) });
            continue;
        }
        let ty = if !matches!(x.mode, Mode::Slice | Mode::SliceMut) { x.ty } else if r.chance(50) { arr(x.ty, 1 + r.below(5)) } else { vec_of(x.ty) };
        let mut e = value(r, p, ty);
        // Give each literal its type through the parameter or the declaration.
        e.walk(&mut |x| {
            if let Expr::Lit { suffix, .. } = x {
                *suffix = false
            }
        });
        let write = matches!(x.mode, Mode::Mut | Mode::SliceMut);
        args.push(match x.mode {
            Mode::Val => e,
            _ if write || mode != Mode::Val || r.chance(30) => {
                let v = 100 + i as Var;
                let again = mode != Mode::Val && !x.tied && r.chance(60);
                if again {
                    free.push((v, ty));
                } else if x.tied && !write && r.chance(30) {
                    lent.push((v, ty));
                }
                stmts.push(Stmt::Let { v, mutable: write || again, ty, typed: true, init: Some(e) });
                if write {
                    changed.push((v, ty));
                }
                Expr::Ref(write, b(Expr::Var(v)))
            }
            _ => Expr::Ref(false, b(e)),
        });
    }
    let c = Expr::Call(f.id, args);
    if mode != Mode::Val {
        let v = || Expr::Var(99);
        stmts.push(Stmt::Let { v: 99, mutable: false, ty: f.ret, typed: false, init: Some(c) });
        for (v, ty) in free {
            let e = value(r, p, ty);
            stmts.push(Stmt::Expr(Expr::Assign(b(Expr::Var(v)), b(e)), true));
        }
        for (v, ty) in lent {
            show(p, "  &", Expr::Var(v), ty, 0, &mut stmts);
        }
        let of = if mode.slice() { vec_of(to) } else { to };
        show(p, &f.name, if mode == Mode::Str { v() } else { behind(p, 99, of) }, of, 0, &mut stmts);
        if mode == Mode::Mut && r.chance(60) {
            let mut e = value(r, p, to);
            e.walk(&mut |x| if let Expr::Lit { suffix, .. } = x { *suffix = false });
            stmts.push(Stmt::Expr(Expr::Assign(b(Expr::Deref(b(v()))), b(e)), true));
        }
    } else if f.ret.big() && f.ret != Ty::Str {
        stmts.push(Stmt::Let { v: 99, mutable: false, ty: f.ret, typed: false, init: Some(c) });
        show(p, &f.name, Expr::Var(99), f.ret, 0, &mut stmts);
    } else if f.ret == Ty::Unit {
        stmts.push(Stmt::Expr(c, true));
    } else {
        stmts.push(Stmt::Expr(Expr::Print(LINE, vec![Part::Text(format!("{} ", f.name)), Part::Arg(c, PLAIN)]), true));
    }
    for (v, ty) in changed {
        show(p, "  &mut", Expr::Var(v), ty, 0, &mut stmts);
    }
    if stmts.len() == 1 { stmts.pop().unwrap() } else { Stmt::Expr(Expr::Block(Block { stmts, tail: None }), false) }
}

fn functions(r: &mut Rng, p: &mut Prog, n: usize) {
    while p.fns.len() < n {
        let i = p.fns.len();
        let kind = r.below(10);
        let size = [15, 30, 60, 120][r.below(4)];
        if kind < 2 {
            // One function calling itself, or two calling each other.
            let mut group: Vec<Func> = vec![];
            for k in 0..1 + kind {
                let f = signature(r, p, format!("f{}", i + k), true);
                // Two methods of one struct would not see each other's names yet.
                if group.iter().all(|g| g.name != f.name) {
                    group.push(f);
                }
            }
            for k in 0..group.len() {
                group[k].body = body(r, p, &group[k], p.fns.len(), &group, size);
            }
            p.fns.extend(group);
        } else {
            let mut f = signature(r, p, format!("f{i}"), false);
            f.body = body(r, p, &f, p.fns.len(), &[], size);
            p.fns.push(f);
        }
    }
}

/// Reasons for the panics that ended up in a program, for the coverage report.
pub type Panics = Vec<&'static str>;

/// A program whose first `main` runs to the end and whose others each end in a panic.
pub fn program(r: &mut Rng, n: usize, max_panics: usize) -> (Prog, Panics) {
    let mut p = declarations(r);
    functions(r, &mut p, n);
    let (mut good, mut bad) = (vec![], vec![]);
    for i in 0..p.fns.len() {
        for _ in 0..6 {
            let s = call_stmt(r, &p, &p.fns[i]);
            let one = Block { stmts: vec![s.clone()], tail: None };
            match interp::run_block(&p, &one, interp::FUEL / 10) {
                End::Done(_, 0, "") => good.push(s),
                End::Done(_, _, why) => bad.push((s, why)),
                End::TooLong => {}
                End::Invalid(e) => panic!("generator made an invalid program: {e}\n{}", Prog { mains: vec![one], ..p.clone() }.text(0)),
            }
        }
    }
    p.mains.push(Block { stmts: good.clone(), tail: None });
    r.shuffle(&mut bad);
    let mut why = vec![];
    for _ in 0..max_panics {
        // Prefer kinds of panic not used yet.
        let Some(i) = bad.iter().position(|x| !why.contains(&x.1)).or((!bad.is_empty()).then_some(0)) else { break };
        let (s, w) = bad.swap_remove(i);
        let mut stmts: Vec<Stmt> = (0..r.below(3)).filter_map(|_| (!good.is_empty()).then(|| r.pick(&good).clone())).collect();
        stmts.push(s);
        p.mains.push(Block { stmts, tail: None });
        why.push(w);
    }
    if r.chance(30) {
        let t = Block::stmt(Expr::Assert(b(Expr::Bool(true)), vec![]));
        let id = p.id();
        p.fns.push(Func { id, name: "t0".into(), owner: None, params: vec![], ret: Ty::Unit, body: t, rec: false, head: "#[test]\n".into(), key: r.next() as u32 });
    }
    (p, why)
}
