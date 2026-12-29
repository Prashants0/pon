//! Types while a function is checked and lowered: numbers for the common ones,
//! small tables for the rest. Also finds out what the declarations a function
//! mentions mean, and records which ones those are.
//!
//! Every function starts from nothing here and looks only at declarations, so
//! the recorded list is complete, and what one function learns cannot differ
//! from what another does.
use crate::{ConstSig, ConstValue, FieldSig, Form, Len, Prim, Sig, Sigs, Type, consts, diag, diag_fix, suggest};
use crate::item::{ConstAt, FieldAt, OTHER_TYPES, prim_name};
use pon_ir::{Diag, Fix, SymId, Ty};
use std::cell::Cell;
use std::rc::Rc;

/// A type: a `Prim` as its number, one of the values below, or an index.
pub type Tv = u32;
pub const UNIT: Tv = 0;
pub const BOOL: Tv = 1;
pub const I32: Tv = 2;
pub const U32: Tv = 3;
pub const USIZE: Tv = 6;
pub const U8: Tv = 8;
pub const F64: Tv = 11;
pub const ISIZE: Tv = 12;
pub const CHAR: Tv = 13;
/// How many primitive types there are.
pub const PRIMS: Tv = 14;
/// The type of an expression that never produces a value.
pub const NEVER: Tv = 14;
/// Unknown because of an error already reported; agrees with everything.
pub const ERR: Tv = 15;
/// `VAR + i` is variable `i`.
pub const VAR: Tv = 16;
/// `STRUCT + i` is `structs[i]`.
pub const STRUCT: Tv = 1 << 30;
/// `DEF + i` is `defs[i]`.
pub const DEF: Tv = 1 << 31;
/// `str`
pub const STR: Tv = 3 << 30;
/// `&str`, a value of its own: Rust's `&'static str` too, since `flow` finds out how long
/// a text lasts.
pub const REF_STR: Tv = STR + 1;
pub const STRING: Tv = STR + 2;
/// `FAULT + i` is the error `FAULTS[i]` of a `parse`.
pub const FAULT: Tv = STR + 3;
pub const FAULTS: [&str; 4] = ["std::num::ParseIntError", "std::num::ParseFloatError", "std::str::ParseBoolError", "std::char::ParseCharError"];
/// The error of `parse` for a type, if there is that.
pub fn fault_of(t: Tv) -> Option<Tv> {
    match t { F64 => Some(FAULT + 1), BOOL => Some(FAULT + 2), CHAR => Some(FAULT + 3), _ => is_int_ty(t).then_some(FAULT) }
}

// States of a type variable; any other value is the type it stands for.
/// Some integer type.
pub const INT: u32 = u32::MAX;
/// Some floating-point type, of which Pon has only one.
pub const FLOAT: u32 = u32::MAX - 1;
/// Nothing known.
pub const ANY: u32 = u32::MAX - 2;
/// Nothing known, and `!` if that stays so.
pub const ANY_NEVER: u32 = u32::MAX - 3;

/// The machine type of each primitive.
const TYS: [Ty; PRIMS as usize] = [
    Ty::Unit, Ty::Bool, Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::F64, Ty::I64, Ty::U32,
];
pub fn machine(t: Tv) -> Ty { TYS[t as usize] }

pub fn is_var(t: Tv) -> bool { t.wrapping_sub(VAR) < STRUCT - VAR }
/// Of the integer types themselves, not variables.
pub fn is_int_ty(t: Tv) -> bool { t < PRIMS && 0b1_0111_1111_1100 >> t & 1 != 0 }
/// Largest value of an integer type, and whether it is signed.
pub fn limit(t: Tv) -> (u64, bool) {
    let ty = machine(t);
    (u64::MAX >> (64 - ty.bits() + ty.is_signed() as u32), ty.is_signed())
}
/// The low bits of `v` that a value of this type has.
pub fn mask(t: Tv, v: u64) -> u64 { match machine(t).bits() { 64 => v, n => v & ((1 << n) - 1) } }

/// Larger values are refused, so that every offset fits in an i32.
const MAX_SIZE: u64 = 1 << 30;
/// How deeply declarations may be built from others.
const MAX_CHAIN: u32 = 64;

/// The type variables of a function, as a union-find forest.
#[derive(Default)]
pub struct Vars(pub Vec<Cell<u32>>);
impl Vars {
    /// Follow links to a type or an unbound variable, shortening the path.
    #[inline]
    pub fn find(&self, mut t: Tv) -> Tv {
        while is_var(t) {
            let cell = &self.0[(t - VAR) as usize];
            let next = cell.get();
            if next >= ANY_NEVER { break }
            if is_var(next) {
                let after = self.0[(next - VAR) as usize].get();
                if after < ANY_NEVER { cell.set(after) }
            }
            t = next;
        }
        t
    }
    /// State of an unbound variable.
    pub fn state(&self, t: Tv) -> u32 { self.0[(t - VAR) as usize].get() }
    pub fn set(&self, t: Tv, to: u32) { self.0[(t - VAR) as usize].set(to) }
    /// The type once everything is known: rustc's defaults for what is still open.
    #[inline]
    pub fn settle(&self, t: Tv) -> Tv {
        match self.find(t) {
            t if t < PRIMS || t >= STRUCT => t,
            t if is_var(t) => match self.state(t) { INT => I32, FLOAT => F64, _ => UNIT },
            _ => UNIT,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug)]
pub enum Kind { Array, Slice, Ref, RefMut, Vec, Str, RefStr, String, Fault, Tuple, Option, Result }
impl Kind {
    /// Is it made of parts of several types, or none?
    pub fn is_compound(self) -> bool { self >= Kind::Tuple }
}
/// Text has bytes as its elements. Of a tuple, `Option` or `Result`, `len` parts are in
/// `Types::parts` from `elem` on. Of the others, only arrays have a length, and `len` says
/// which `Fault` it is.
#[derive(Clone, Copy, Debug)]
pub struct Def { pub kind: Kind, pub elem: Tv, pub len: u64 }

/// Where a type is written, which decides what references it may have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// The type of a parameter or result, which may be a reference.
    Sig,
    /// Of a variable or constant, which also may be one.
    Let,
    /// A part of the type of a variable, where `&str` stands for `&'static str`.
    LetPart,
    /// A field, or part of another type.
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Only seen as the element of a vector, whose layout does not depend on it.
    Later,
    Busy, Broken, Done,
}

/// A declared struct or enum.
pub struct Struct {
    pub sym: SymId,
    state: State,
    /// Range in `Types::fields`. For an enum, the fields of all variants.
    pub first: u32,
    pub count: u32,
    /// For an enum, the range in `Types::variants`.
    pub variants: Option<(u32, u32)>,
    pub shape: Rc<Shape>,
    pub clone: bool,
    pub copy: bool,
    pub debug: bool,
    pub eq: bool,
    /// It derives `Eq` too.
    pub total: bool,
    /// Something in it must be freed.
    pub owns: bool,
    /// Not every value of it has all the scalars.
    pub varies: bool,
}
pub struct Field<'s> { pub name: &'s str, pub ty: Tv }
pub struct Variant<'s> {
    pub name: &'s str,
    pub form: Form,
    /// Its fields, counted from the first of the enum.
    pub first: u32,
    pub count: u32,
    /// What `as` makes of it, as an isize.
    pub number: u64,
}

/// How a struct, enum, tuple, `Option` or `Result` lies in memory.
///
/// If there is a choice, first comes the number of the variant, then what the variants
/// have. A part shares memory with one of another variant only if both are made of the same
/// scalars at the same distances, so nothing is read as another type than it was written with.
#[derive(Debug)]
pub struct Shape {
    pub layout: Layout,
    /// The type of the number of the variant, or Unit if there is only one way.
    pub tag: Ty,
    /// For each variant, the first of its parts and how many there are.
    pub ways: Vec<(u32, u32)>,
    pub parts: Vec<Part>,
}
impl Shape {
    /// Are there variants that do not have all the scalars?
    pub fn varies(&self) -> bool { self.tag != Ty::Unit && self.layout.scalars > 1 }
}
/// Offset in bytes, and in scalars.
#[derive(Clone, Copy, Debug)]
pub struct Part { pub ty: Tv, pub off: u32, pub scalar: u32 }

/// Sizes stop growing at a value above every limit.
#[derive(Clone, Copy, Debug)]
pub struct Layout { pub size: u64, pub align: u32, pub scalars: u64 }

/// Why something written cannot be used.
pub enum Trouble {
    /// A declaration it needs is wrong, and that is reported there.
    Blocked,
    /// It is built from itself: the declaration at which this was noticed.
    Cycle(SymId),
    /// Code, message, and perhaps a name with what to write instead of it.
    Report(&'static str, String, Option<(String, String)>),
}
use Trouble::Report;

/// What is wrong with the declaration of a struct or enum, and at which field or variant.
pub enum Fault {
    Field(usize, Trouble), Itself(&'static str, String),
    /// The constant that is the number of a variant.
    Number(usize, (Vec<Diag>, Trouble)),
}
/// The layout of what is too big to have one.
const TOO_MUCH: Layout = Layout { size: u64::MAX / 4, align: 1, scalars: u64::MAX / 4 };

pub struct Types<'s> {
    pub sigs: &'s Sigs,
    pub defs: Vec<Def>,
    /// Of tuples and the like.
    parts: Vec<Tv>,
    pub structs: Vec<Struct>,
    pub fields: Vec<Field<'s>>,
    variants: Vec<Variant<'s>>,
    /// Constants evaluated so far: type and bits. For text, those are an index into `texts`.
    consts: Vec<(SymId, State, Tv, u64)>,
    pub texts: Vec<String>,
    /// Structs in the state `Later`, which the declaration around them completes.
    later: Vec<usize>,
    /// Variables for the parts that the type to resolve next leaves open.
    pub open: Vec<Tv>,
    /// Inside how many vectors the type being resolved is.
    in_vec: u32,
    /// Types and constants looked at.
    pub uses: Vec<SymId>,
    /// Something needed is declared wrongly, and is reported there.
    pub blocked: bool,
    /// Set by the checker when a constant expression mentions the constant that
    /// is being evaluated, for `consts` to pass on.
    pub cycle: Option<SymId>,
    /// How deep the current declaration is inside others.
    chain: u32,
    too_deep: bool,
}

impl<'s> Types<'s> {
    pub fn new(sigs: &'s Sigs) -> Self {
        Types {
            sigs, defs: Vec::new(), parts: Vec::new(), structs: Vec::new(), fields: Vec::new(), variants: Vec::new(), consts: Vec::new(), texts: Vec::new(), uses: Vec::new(),
            later: Vec::new(), open: Vec::new(), in_vec: 0,
            blocked: false, cycle: None, chain: 0, too_deep: false,
        }
    }

    pub fn def(&mut self, kind: Kind, elem: Tv, len: u64) -> Tv {
        // Reuse a recent equal one, which keeps comparisons short.
        for (i, d) in self.defs.iter().enumerate().rev().take(4) {
            if d.kind == kind && d.elem == elem && d.len == len { return DEF + i as u32 }
        }
        self.defs.push(Def { kind, elem, len });
        DEF + self.defs.len() as u32 - 1
    }
    /// A tuple, `Option` or `Result` of these. `()` is no tuple.
    pub fn compound(&mut self, kind: Kind, parts: &[Tv]) -> Tv {
        if parts.is_empty() { return UNIT }
        for (i, d) in self.defs.iter().enumerate().rev().take(8) {
            if d.kind == kind && self.parts_of(*d) == parts { return DEF + i as u32 }
        }
        let elem = self.parts.len() as u32;
        self.parts.extend_from_slice(parts);
        self.defs.push(Def { kind, elem, len: parts.len() as u64 });
        DEF + self.defs.len() as u32 - 1
    }
    /// The parts of a tuple, `Option` or `Result`. None of others.
    pub fn parts_of(&self, d: Def) -> &[Tv] {
        if d.kind.is_compound() { &self.parts[d.elem as usize..][..d.len as usize] } else { &[] }
    }
    /// The same for a type, if it is of that kind.
    pub fn parts(&self, t: Tv, kind: Kind) -> &[Tv] { self.get(t).filter(|d| d.kind == kind).map_or(&[], |d| self.parts_of(d)) }
    /// Is this true of the type, or of one that it is made of or refers to? A struct counts as
    /// one that is made of nothing.
    pub fn any(&self, vars: &Vars, t: Tv, is: &impl Fn(Tv) -> bool) -> bool {
        let mut t = vars.find(t);
        loop {
            if is(t) { return true }
            let Some(d) = self.get(t) else { return false };
            if d.kind.is_compound() { return self.parts_of(d).iter().any(|p| self.any(vars, *p, is)) }
            t = vars.find(d.elem);
        }
    }
    /// Is it a reference, or a tuple or the like with one?
    pub fn holds(&self, vars: &Vars, t: Tv) -> bool {
        if t < DEF { return false }
        let Some(d) = self.get(t) else { return false };
        matches!(d.kind, Kind::Ref | Kind::RefMut | Kind::RefStr) || self.parts_of(d).iter().any(|p| self.holds(vars, vars.find(*p)))
    }
    /// Is there a reference in it to something that is no text?
    pub fn refers(&self, vars: &Vars, t: Tv) -> bool {
        let Some(d) = self.get(t) else { return false };
        matches!(d.kind, Kind::Ref | Kind::RefMut) || self.parts_of(d).iter().any(|p| self.refers(vars, vars.settle(*p)))
    }
    /// The number of references in it, each of which has a lifetime.
    pub fn references(&self, vars: &Vars, t: Tv) -> usize {
        let Some(d) = self.get(t) else { return 0 };
        match d.kind {
            Kind::RefStr => 1,
            Kind::Str | Kind::String | Kind::Fault => 0,
            k if k.is_compound() => self.parts_of(d).iter().map(|p| self.references(vars, vars.settle(*p))).sum(),
            k => (k == Kind::Ref || k == Kind::RefMut) as usize + self.references(vars, vars.settle(d.elem)),
        }
    }
    /// For a resolved type.
    #[inline]
    pub fn get(&self, t: Tv) -> Option<Def> {
        if t < DEF { return None }
        if t < STR { return self.defs.get((t - DEF) as usize).copied() }
        if t >= FAULT { return Some(Def { kind: Kind::Fault, elem: U8, len: (t - FAULT) as u64 }) }
        Some(Def { kind: match t { STR => Kind::Str, REF_STR => Kind::RefStr, _ => Kind::String }, elem: U8, len: 0 })
    }
    pub fn kind(&self, t: Tv) -> Option<Kind> { self.get(t).map(|d| d.kind) }
    pub fn as_struct(&self, t: Tv) -> Option<&Struct> {
        if t >= STRUCT && t < DEF { self.structs.get((t - STRUCT) as usize) } else { None }
    }
    pub fn variants_of(&self, s: &Struct) -> &[Variant<'s>] { s.variants.map_or(&[], |(from, to)| &self.variants[from as usize..to as usize]) }
    pub fn is_compound(&self, t: Tv) -> bool { self.kind(t).is_some_and(Kind::is_compound) }
    /// A reference to anything but text.
    pub fn is_ref(&self, t: Tv) -> bool { matches!(self.kind(t), Some(Kind::Ref | Kind::RefMut)) }
    /// Without a size, so only something behind a reference.
    pub fn is_unsized(&self, t: Tv) -> bool { matches!(self.kind(t), Some(Kind::Slice | Kind::Str)) }
    pub fn fields_of(&self, s: &Struct) -> &[Field<'s>] { &self.fields[s.first as usize..(s.first + s.count) as usize] }

    /// Has it a property that arrays take over from their elements, and vectors
    /// too if `owners` have it, and with `behind` references from what they lead to? Open
    /// types count as numbers.
    fn has(&self, vars: &Vars, t: Tv, owners: bool, behind: bool, of: fn(&Struct) -> bool) -> bool {
        let mut t = vars.find(t);
        while let Some(d) = self.get(t) {
            match d.kind {
                Kind::Vec if !owners => return false,
                Kind::Array | Kind::Vec | Kind::Slice => t = vars.find(d.elem),
                Kind::String | Kind::Fault => return owners,
                Kind::Ref | Kind::RefMut if behind => t = vars.find(d.elem),
                Kind::Ref | Kind::RefStr | Kind::Str => return true,
                Kind::RefMut => return false,
                Kind::Tuple | Kind::Option | Kind::Result => return self.parts_of(d).iter().all(|p| self.has(vars, *p, owners, behind, of)),
            }
        }
        self.as_struct(t).is_none_or(of)
    }
    /// Is it copied when used?
    pub fn is_copy(&self, vars: &Vars, t: Tv) -> bool { t < PRIMS || self.has(vars, t, false, false, |s| s.copy) }
    pub fn is_clone(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, true, false, |s| s.clone) }
    pub fn is_eq(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, true, true, |s| s.eq) }
    pub fn is_debug(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, true, true, |s| s.debug) }
    /// Is there a value of it that `default()` gives?
    pub fn is_default(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.find(t);
        let Some(d) = self.get(t) else { return t < STRUCT };
        match d.kind {
            Kind::Vec | Kind::String | Kind::RefStr | Kind::Option => true,
            Kind::Array => d.len <= 32 && self.is_default(vars, d.elem),
            Kind::Tuple => self.parts_of(d).iter().all(|p| self.is_default(vars, *p)),
            _ => false,
        }
    }
    /// Is `==` for it true of every value and itself?
    fn is_total(&self, vars: &Vars, t: Tv) -> bool {
        self.has(vars, t, true, true, |s| s.total) && !self.any(vars, t, &|t| t == F64)
    }
    /// Must something be freed when a value of this type goes away?
    pub fn owns(&self, vars: &Vars, t: Tv) -> bool {
        let mut t = vars.settle(t);
        while let Some(d) = self.get(t) {
            match d.kind {
                Kind::Vec | Kind::String => return true,
                Kind::Array if d.len > 0 => t = vars.settle(d.elem),
                _ => return self.parts_of(d).iter().any(|p| self.owns(vars, *p)),
            }
        }
        self.as_struct(t).is_some_and(|s| s.owns)
    }

    /// Has it only scalars that `==` compares, all of them always there, and no text or lists?
    pub fn is_flat(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(s) = self.as_struct(t) { return !s.shape.varies() && s.shape.parts.iter().all(|p| self.is_flat(vars, p.ty)) }
        let Some(d) = self.get(t) else { return true };
        match d.kind {
            Kind::Fault => true,
            Kind::Array => self.is_flat(vars, d.elem),
            _ => d.kind.is_compound() && !self.varies(vars, t) && self.parts_of(d).iter().all(|p| self.is_flat(vars, *p)),
        }
    }

    /// May some of its scalars be unset, because a variant does not have them?
    pub fn varies(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(s) = self.as_struct(t) { return s.varies }
        let Some(d) = self.get(t) else { return false };
        match d.kind {
            Kind::Array => self.varies(vars, d.elem),
            Kind::Option | Kind::Result => self.layout(vars, t).scalars > 1,
            _ => self.parts_of(d).iter().any(|p| self.varies(vars, *p)),
        }
    }

    /// Of a type with a size.
    pub fn layout(&self, vars: &Vars, t: Tv) -> Layout {
        let t = vars.settle(t);
        if let Some(s) = self.as_struct(t) { return s.shape.layout }
        let Some(d) = self.get(t) else {
            let ty = machine(t.min(PRIMS - 1));
            return Layout { size: ty.size() as u64, align: ty.size().max(1), scalars: (ty != Ty::Unit) as u64 };
        };
        let words = match d.kind {
            Kind::Array => 0, Kind::Vec | Kind::String => 3, Kind::RefStr => 2,
            Kind::Fault => return Layout { size: 1, align: 1, scalars: 1 },
            k if k.is_compound() => return self.arrange(vars, d).map_or(TOO_MUCH, |s| s.layout),
            _ => 1 + self.is_unsized(vars.settle(d.elem)) as u64,
        };
        if words > 0 { return Layout { size: 8 * words, align: 8, scalars: words } }
        let e = self.layout(vars, d.elem);
        let times = |n: u64| n.saturating_mul(d.len).min(u64::MAX / 4);
        Layout { size: times(e.size), align: e.align, scalars: times(e.scalars) }
    }
    pub fn too_big(l: Layout) -> bool { l.size > MAX_SIZE }

    /// The shape of a tuple, `Option` or `Result`.
    pub fn arrange(&self, vars: &Vars, d: Def) -> Option<Shape> {
        let parts = self.parts_of(d);
        match d.kind {
            Kind::Option => self.shape(vars, &[&[], parts], true),
            Kind::Result => self.shape(vars, &[&parts[..1], &parts[1..]], true),
            _ => self.shape(vars, &[parts], false),
        }
    }
    /// The shape of something that has the parts of one of these. None if it is too big.
    fn shape(&self, vars: &Vars, ways: &[&[Tv]], tagged: bool) -> Option<Shape> {
        let tag = if !tagged { Ty::Unit } else if ways.len() < 256 { Ty::U8 } else { Ty::U32 };
        let mut l = Layout { size: tag.size() as u64, align: tag.size().max(1), scalars: tagged as u64 };
        let mut shape = Shape { layout: l, tag, ways: vec![], parts: vec![] };
        // Where there is something already, and the variant that used it last.
        let mut spots: Vec<(Part, u32)> = vec![];
        for (way, types) in ways.iter().enumerate() {
            shape.ways.push((shape.parts.len() as u32, types.len() as u32));
            for &t in *types {
                let ty = vars.settle(t);
                let e = self.layout(vars, ty);
                let shared = spots.iter_mut().find(|s| s.1 != way as u32 && self.alike(vars, s.0.ty, ty, e));
                let part = if let Some(spot) = shared { spot.1 = way as u32; Part { ty, ..spot.0 } } else {
                    let off = l.size.next_multiple_of(e.align as u64);
                    let part = Part { ty, off: off as u32, scalar: l.scalars as u32 };
                    l = Layout { size: off + e.size, align: l.align.max(e.align), scalars: l.scalars + e.scalars };
                    if Self::too_big(l) { return None }
                    if ways.len() > 1 && e.scalars > 0 { spots.push((part, way as u32)) }
                    part
                };
                shape.parts.push(part);
            }
        }
        l.size = l.size.next_multiple_of(l.align as u64);
        shape.layout = l;
        Some(shape)
    }
    /// Are both made of the same scalars at the same distances? `e` is the layout of the second.
    fn alike(&self, vars: &Vars, a: Tv, b: Tv, e: Layout) -> bool {
        if a == b { return true }
        let l = self.layout(vars, a);
        if (l.size, l.align, l.scalars) != (e.size, e.align, e.scalars) || l.scalars > 32 { return false }
        let (mut x, mut y) = (vec![], vec![]);
        self.scalars(vars, a, 0, &mut x);
        self.scalars(vars, b, 0, &mut y);
        x == y
    }
    /// The scalars in a value of type `t`, with their offsets from `off`.
    pub fn scalars(&self, vars: &Vars, t: Tv, off: u32, out: &mut Vec<(Ty, u32)>) {
        let t = vars.settle(t);
        if t < PRIMS { if t != UNIT { out.push((machine(t), off)) } return }
        if let Some(s) = self.as_struct(t) { return self.scalars_of(vars, &s.shape, off, out) }
        let Some(d) = self.get(t) else { return };
        if d.kind.is_compound() {
            if let Some(s) = self.arrange(vars, d) { self.scalars_of(vars, &s, off, out) }
            return;
        }
        if d.kind == Kind::Fault { return out.push((Ty::U8, off)) }
        if d.kind != Kind::Array {
            for i in 0..self.layout(vars, t).scalars as u32 { out.push((Ty::Usize, off + 8 * i)) }
            return;
        }
        let e = self.layout(vars, d.elem);
        if e.scalars == 0 { return }
        for i in 0..d.len as u32 { self.scalars(vars, d.elem, off + i * e.size as u32, out) }
    }
    pub fn scalars_of(&self, vars: &Vars, s: &Shape, off: u32, out: &mut Vec<(Ty, u32)>) {
        let before = out.len();
        if s.tag != Ty::Unit { out.push((s.tag, off)) }
        // What shares memory with an earlier part is listed there.
        for p in &s.parts { if p.scalar as usize == out.len() - before { self.scalars(vars, p.ty, off + p.off, out) } }
    }

    pub fn show(&self, vars: &Vars, t: Tv) -> String {
        let t = vars.find(t);
        if t < PRIMS { return prim_name(t).into() }
        if let Some(s) = self.as_struct(t) { return self.sigs.name(s.sym).into() }
        if let Some(d) = self.get(t) {
            if d.kind.is_compound() {
                let parts: Vec<String> = self.parts_of(d).iter().map(|p| self.show(vars, *p)).collect();
                let one = if d.len == 1 && d.kind == Kind::Tuple { "," } else { "" };
                let parts = parts.join(", ");
                return match d.kind { Kind::Option => format!("Option<{parts}>"), Kind::Result => format!("Result<{parts}>"), _ => format!("({parts}{one})") };
            }
            let e = self.show(vars, d.elem);
            return match d.kind {
                Kind::Array => format!("[{e}; {}]", d.len),
                Kind::Slice => format!("[{e}]"),
                Kind::Ref => format!("&{e}"),
                Kind::RefMut => format!("&mut {e}"),
                Kind::Vec => format!("Vec<{e}>"),
                Kind::Str => "str".into(),
                Kind::RefStr => "&str".into(),
                Kind::Fault => FAULTS[d.len as usize].into(),
                _ => "String".into(),
            };
        }
        match t {
            NEVER => "!",
            t if is_var(t) && vars.state(t) == INT => "integer",
            t if is_var(t) && vars.state(t) == FLOAT => "f64",
            _ => "unknown",
        }.into()
    }

    pub fn used(&mut self, sym: SymId) { if !self.uses.contains(&sym) { self.uses.push(sym) } }

    // -------------------------------------------- Written types

    /// `owner` is the type whose `impl` block the text stands in, or "".
    pub fn resolve(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        let unsupported = |m: &str| Err(Report("unsupported", m.into(), None));
        let part = if matches!(at, At::Let | At::LetPart) { At::LetPart } else { At::Other };
        match t {
            Type::Prim(p) => Ok(*p as Tv),
            Type::Named(name) => self.named(name),
            Type::String => Ok(STRING),
            Type::StaticStr => Ok(REF_STR),
            Type::Fault(i) => Ok(FAULT + *i as Tv),
            Type::Open => Ok(self.open.pop().unwrap_or(ERR)),
            Type::Str => unsupported("`str` is only supported behind a reference, as in `&str`, or as `String`"),
            Type::Ref(inner) if **inner == Type::Str => {
                if at != At::Other { return Ok(REF_STR) }
                let m = "here a text is either a `String`, which it owns, or a `&'static str`, which only literals and constants are";
                Err(Report("unsupported", m.into(), Some(("&str".into(), "String".into()))))
            }
            Type::Vec(e) => {
                self.in_vec += 1;
                let elem = self.resolve(e, owner, part);
                self.in_vec -= 1;
                let elem = elem?;
                Ok(self.def(Kind::Vec, elem, 0))
            }
            Type::Array(a) => {
                let elem = self.resolve(&a.0, owner, part)?;
                let len = match &a.1 { Len::Value(n) => *n, Len::Text(s) => consts::length(self, s, owner)? };
                let known = a.0.open() == 0;
                let t = self.def(Kind::Array, elem, len);
                if known && Self::too_big(self.layout(&Vars::default(), t)) { return unsupported(TOO_BIG) }
                Ok(t)
            }
            Type::Tuple(parts) => {
                let mut list = Vec::with_capacity(parts.len());
                for p in parts { list.push(self.resolve(p, owner, at)?) }
                self.sized(Kind::Tuple, &list, t.open() == 0)
            }
            Type::Option(part) => { let part = self.resolve(part, owner, at)?; self.sized(Kind::Option, &[part], t.open() == 0) }
            Type::Result(both) => { let list = [self.resolve(&both.0, owner, at)?, self.resolve(&both.1, owner, at)?]; self.sized(Kind::Result, &list, t.open() == 0) }
            Type::Slice(_) => unsupported("a slice is only supported behind a reference, as in `&[i32]`"),
            Type::Ref(_) | Type::RefMut(_) if part == at => unsupported("a reference cannot be a field or an element, only a parameter, result or variable; own the value instead, with `.clone()` if need be"),
            Type::Ref(inner) | Type::RefMut(inner) => {
                let inner = match &**inner {
                    Type::Slice(e) => { let e = self.resolve(e, owner, part)?; self.def(Kind::Slice, e, 0) }
                    Type::Ref(_) | Type::RefMut(_) | Type::StaticStr => return unsupported("references to references are not supported"),
                    Type::Str => return unsupported("`&mut str` is not supported; use `&mut String`"),
                    other => self.resolve(other, owner, part)?,
                };
                Ok(self.def(if matches!(t, Type::Ref(_)) { Kind::Ref } else { Kind::RefMut }, inner, 0))
            }
        }
    }

    /// `known`: no part of it is left open, so it has a size.
    fn sized(&mut self, kind: Kind, parts: &[Tv], known: bool) -> Result<Tv, Trouble> {
        let t = self.compound(kind, parts);
        if known && Self::too_big(self.layout(&Vars::default(), t)) { return Err(Report("unsupported", TOO_BIG.into(), None)) }
        Ok(t)
    }

    /// A type in the header of the function being lowered, which reports what is
    /// wrong with it.
    pub fn in_header(&mut self, t: &Type, owner: &str, to: At, at: (u32, u32), src: &[u8], diags: &mut Vec<Diag>) -> Tv {
        if let Type::Prim(p) = t { return *p as Tv }
        self.resolve(t, owner, to).unwrap_or_else(|e| { self.report(e, at, src, diags); ERR })
    }

    /// `at` is where the type or value stands in `src`.
    #[cold]
    pub fn report(&mut self, t: Trouble, at: (u32, u32), src: &[u8], diags: &mut Vec<Diag>) {
        match t {
            Report(code, msg, near) => {
                let fix = near.and_then(|(name, s)| {
                    // The name may be only a part, as in `&[Name; 2]`.
                    let i = src[at.0 as usize..at.1 as usize].windows(name.len()).position(|w| w == name.as_bytes())? as u32;
                    let start = at.0 + i;
                    Some(Fix { description: format!("use `{s}`"), start, end: start + name.len() as u32, replacement: s })
                });
                diags.push(diag_fix(code, at.0, at.1, msg, fix));
            }
            Trouble::Cycle(sym) => (self.blocked, self.cycle) = (true, Some(sym)),
            Trouble::Blocked => self.blocked = true,
        }
    }

    pub fn named(&mut self, name: &str) -> Result<Tv, Trouble> {
        match self.sigs.lookup(name) {
            Some((sym, Sig::Struct(_))) => self.structure(sym),
            Some((_, sig)) => {
                let what = if matches!(sig, Sig::Fn(_)) { "a function" } else { "a constant" };
                Err(Report("unknown-type", format!("`{name}` is {what}, not a type"), None))
            }
            None if OTHER_TYPES.contains(&name) => Err(Report("unsupported", format!("type `{name}` is not supported"), None)),
            None => {
                let near = suggest(name.as_bytes(), self.sigs.names(|s| matches!(s, Sig::Struct(_))));
                let near = near.or_else(|| if name == "string" { Some("String".into()) } else { None });
                Err(Report("unknown-type", format!("there is no type `{name}`"), near.map(|n| (name.to_string(), n))))
            }
        }
    }

    fn structure(&mut self, sym: SymId) -> Result<Tv, Trouble> {
        if let Some(i) = self.structs.iter().position(|s| s.sym == sym) {
            match self.structs[i].state {
                State::Broken => return Err(Trouble::Blocked),
                State::Done => return Ok(STRUCT + i as u32),
                State::Busy | State::Later if self.in_vec > 0 => return Ok(STRUCT + i as u32),
                State::Busy => return Err(Trouble::Cycle(sym)),
                State::Later => {}
            }
        } else if self.in_vec > 0 && self.chain > 0 {
            // It may contain what is being declared.
            let i = self.entry(sym);
            self.later.push(i);
            return Ok(STRUCT + i as u32);
        }
        match self.declare(sym) {
            Ok(t) => Ok(t),
            Err(Fault::Field(_, Trouble::Cycle(at))) if at != sym => Err(Trouble::Cycle(at)),
            Err(_) => Err(Trouble::Blocked),
        }
    }

    /// A struct of which only what it derives is known.
    fn entry(&mut self, sym: SymId) -> usize {
        self.used(sym);
        let [clone, copy, debug, eq, total] = match self.sigs.signature(sym) { Some(Sig::Struct(s)) => [s.clone, s.copy, s.debug, s.eq, s.total], _ => [false; 5] };
        let shape = Rc::new(Shape { layout: Layout { size: 0, align: 1, scalars: 0 }, tag: Ty::Unit, ways: vec![], parts: vec![] });
        self.structs.push(Struct { sym, state: State::Later, first: 0, count: 0, variants: None, shape, clone, copy, debug, eq, total, owns: false, varies: false });
        self.structs.len() - 1
    }

    /// Look at a struct's declaration, for the first time.
    pub fn declare(&mut self, sym: SymId) -> Result<Tv, Fault> {
        let i = self.structs.iter().position(|s| s.sym == sym).unwrap_or_else(|| self.entry(sym));
        self.structs[i].state = State::Busy;
        self.chain += 1;
        let in_vec = std::mem::replace(&mut self.in_vec, 0);
        let mut r = if self.deep(self.chain) { Err(Fault::Field(0, Trouble::Blocked)) } else { self.fill(i, sym) };
        self.in_vec = in_vec;
        self.chain -= 1;
        self.structs[i].state = if r.is_ok() { State::Done } else { State::Broken };
        while self.chain == 0 && let Some(j) = self.later.pop() {
            if self.structs[j].state != State::Later { continue }
            // What that one adds to `later` is also left to this loop.
            self.chain = 1;
            if self.declare(self.structs[j].sym).is_err() && r.is_ok() { r = Err(Fault::Field(0, Trouble::Blocked)) }
            self.chain = 0;
        }
        r.map(|()| STRUCT + i as u32)
    }

    /// Is `chain` too much? Then the declaration at the start of the chain says so.
    fn deep(&mut self, chain: u32) -> bool {
        self.too_deep |= chain > MAX_CHAIN;
        chain > MAX_CHAIN
    }

    /// What to report at the declaration of a struct with a fault, if anything.
    #[cold]
    pub fn explain(&mut self, fault: Fault, name: (u32, u32), derive: Option<(u32, u32)>, at: &[FieldAt], src: &[u8]) -> Option<Diag> {
        let (i, t) = match fault {
            Fault::Itself(code, m) => { let at = derive.unwrap_or(name); return Some(diag(code, at.0, at.1, m)) }
            Fault::Field(i, t) => (i, t),
            Fault::Number(i, (found, t)) => {
                // What is wrong inside of it, at its place in the text.
                let from = at.get(i).map_or(0, |f| f.ty.0);
                if let Some(mut d) = found.into_iter().next() {
                    (d.start, d.end) = (d.start + from, d.end + from);
                    if let Some(f) = &mut d.fix { (f.start, f.end) = (f.start + from, f.end + from) }
                    return Some(d);
                }
                (i, t)
            }
        };
        let mut diags = vec![];
        let ty = at.get(i).map_or(name, |f| f.ty);
        match t {
            Report("duplicate-name", ..) => self.report(t, at.get(i).map_or(name, |f| f.name), src, &mut diags),
            Trouble::Cycle(_) => {
                diags.push(diag("recursive-type", ty.0, ty.1, "a type cannot contain itself, because it would have no finite size; put it in a `Vec`, which may be empty".into()));
            }
            Trouble::Blocked if self.too_deep => diags.push(diag("too-deep", ty.0, ty.1, TOO_DEEP.into())),
            _ => self.report(t, ty, src, &mut diags),
        }
        diags.pop()
    }

    fn fill(&mut self, i: usize, sym: SymId) -> Result<(), Fault> {
        let sigs = self.sigs;
        let Some(Sig::Struct(s)) = sigs.signature(sym) else { return Err(Fault::Itself("unknown-type", "this is not a type".into())) };
        let vars = Vars::default();
        let mut fields = Vec::with_capacity(s.fields.len());
        let mut variants = vec![];
        // The number of what is looked at, as in the list of places that `item` makes.
        let mut n = 0;
        let mut look = |tt: &mut Self, list: &'s [FieldSig], n: &mut usize| {
            for (k, f) in list.iter().enumerate() {
                let fault = |code, m: String| Err(Fault::Field(*n, Report(code, m, None)));
                let ty = tt.resolve(&f.ty, sigs.name(sym), At::Other).map_err(|t| Fault::Field(*n, t))?;
                if list[..k].iter().any(|g| g.name == f.name) {
                    return fault("duplicate-name", format!("field `{}` is declared twice", f.name));
                }
                for (trait_, wanted, ok) in [
                    ("Clone", s.clone, tt.is_clone(&vars, ty)), ("Copy", s.copy, tt.is_copy(&vars, ty)), ("Debug", s.debug, tt.is_debug(&vars, ty)),
                    ("PartialEq", s.eq, tt.is_eq(&vars, ty)), ("Eq", s.total, tt.is_total(&vars, ty)),
                ] {
                    if wanted && !ok {
                        let why = if trait_ == "Eq" && tt.any(&vars, ty, &|t| t == F64) { "a `f64` can be NaN, which is not equal to itself".into() } else {
                            format!("`{}` does not derive it", tt.show(&vars, ty))
                        };
                        return fault("bad-derive", format!("`{trait_}` cannot be derived here, because {why}"));
                    }
                }
                fields.push(Field { name: &f.name, ty });
                if Self::too_big(tt.layout(&vars, ty)) { return fault("unsupported", TOO_BIG.into()) }
                *n += 1;
            }
            Ok(())
        };
        look(self, &s.fields, &mut n)?;
        let mut number = 0i64;
        let mut first = 0;
        for (k, v) in s.variants.iter().flatten().enumerate() {
            let fault = |code, m: String| Err(Fault::Field(n, Report(code, m, None)));
            let list = s.variants.as_deref().unwrap_or(&[]);
            if list[..k].iter().any(|o| o.name == v.name) { return fault("duplicate-name", format!("variant `{}` is declared twice", v.name)) }
            if let Some(text) = &v.number {
                if list.iter().any(|v| !v.fields.is_empty()) { return fault("unsupported", "only an enum without values in it can give numbers to its variants".into()) }
                number = match text {
                    ConstValue::Bits(b) => *b,
                    ConstValue::Text(t) => consts::value(self, t, ISIZE, sigs.name(sym)).map_err(|e| Fault::Number(n, e))?,
                } as i64;
            } else if k > 0 {
                let Some(next) = number.checked_add(1) else { return fault("literal-out-of-range", "the number of this variant would be too large".into()) };
                number = next;
            }
            if let Some(o) = variants.iter().find(|o: &&Variant| o.number == number as u64) {
                return fault("duplicate-name", format!("this variant has the same number as `{}`, which is {number}", o.name));
            }
            n += 1;
            let count = v.fields.len() as u32;
            variants.push(Variant { name: &v.name, form: v.form, first, count, number: number as u64 });
            first += count;
            look(self, &v.fields, &mut n)?;
        }
        if s.copy && !s.clone {
            return Err(Fault::Itself("bad-derive", "`Copy` can only be derived together with `Clone`".into()));
        }
        if s.total && !s.eq {
            return Err(Fault::Itself("bad-derive", "`Eq` can only be derived together with `PartialEq`".into()));
        }
        let types: Vec<Tv> = fields.iter().map(|f| f.ty).collect();
        let ways: Vec<&[Tv]> = if s.variants.is_none() { vec![&types] } else { variants.iter().map(|v| &types[v.first as usize..][..v.count as usize]).collect() };
        let Some(shape) = self.shape(&vars, &ways, s.variants.is_some()) else { return Err(Fault::Itself("unsupported", TOO_BIG.into())) };
        let owns = types.iter().any(|t| self.owns(&vars, *t));
        let varies = shape.varies() || types.iter().any(|t| self.varies(&vars, *t));
        let (first, from) = (self.fields.len() as u32, self.variants.len() as u32);
        self.fields.extend(fields);
        self.variants.extend(variants);
        let to = self.variants.len() as u32;
        let st = &mut self.structs[i];
        (st.first, st.count, st.shape, st.owns, st.varies) = (first, types.len() as u32, Rc::new(shape), owns, varies);
        st.variants = s.variants.is_some().then_some((from, to));
        Ok(())
    }

    // -------------------------------------------- Constants

    /// Type and bits of a constant.
    pub fn constant(&mut self, sym: SymId) -> Result<(Tv, u64), Trouble> {
        if let Some(c) = self.consts.iter().find(|c| c.0 == sym) {
            return match c.1 {
                State::Broken => Err(Trouble::Blocked),
                State::Done => Ok((c.2, c.3)),
                _ => Err(Trouble::Cycle(sym)),
            };
        }
        self.used(sym);
        let i = self.consts.len();
        self.consts.push((sym, State::Busy, ERR, 0));
        let r = self.evaluate(sym);
        self.consts[i].1 = State::Broken;
        match r {
            Ok((t, v)) => { self.consts[i] = (sym, State::Done, t, v); Ok((t, v)) }
            Err(Trouble::Cycle(at)) if at != sym => Err(Trouble::Cycle(at)),
            Err(_) => Err(Trouble::Blocked),
        }
    }
    fn evaluate(&mut self, sym: SymId) -> Result<(Tv, u64), Trouble> {
        let sigs = self.sigs;
        let Some(Sig::Const(c)) = sigs.signature(sym) else { return Err(Trouble::Blocked) };
        let t = constant_type(&c.ty).ok_or(Trouble::Blocked)?;
        match &c.value {
            ConstValue::Bits(b) => Ok((t, *b)),
            ConstValue::Text(s) => consts::value(self, s, t, crate::owner(sigs.name(sym))).map(|v| (t, v)).map_err(|e| e.1),
        }
    }

    /// Do something with a constant expression whose syntax tree is `depth` high,
    /// one level further from where it all started. The stack must suffice for
    /// all levels together.
    pub fn deeper<T>(&mut self, depth: u8, f: impl FnOnce(&mut Self) -> T) -> Result<T, Trouble> {
        let cost = 1 + depth as u32 / 4;
        self.chain += cost;
        let r = if self.deep(self.chain) { Err(Trouble::Blocked) } else { Ok(f(self)) };
        self.chain -= cost;
        r
    }

    /// Check the constant being declared, whose text is `src`. Returns what is
    /// wrong with it.
    pub fn declare_const(&mut self, sym: SymId, c: &ConstSig, at: &ConstAt, src: &str) -> Vec<Diag> {
        let mut diags = vec![];
        self.used(sym);
        let t = match constant_type(&c.ty) {
            Some(t) => t,
            None => {
                match self.resolve(&c.ty, "", At::Let) {
                    Ok(_) => diags.push(diag("unsupported", at.ty.0, at.ty.1, "constants can only be numbers, bool, char and `&str`".into())),
                    Err(e) => self.report(e, at.ty, src.as_bytes(), &mut diags),
                }
                return diags;
            }
        };
        if let ConstValue::Bits(_) = c.value { return diags }
        self.consts.push((sym, State::Busy, ERR, 0));
        let expr = &src[at.expr.0 as usize..at.expr.1 as usize];
        if let Err((found, why)) = consts::value(self, expr, t, crate::owner(self.sigs.name(sym))) {
            diags = found;
            for d in &mut diags {
                d.start += at.expr.0;
                d.end += at.expr.0;
                if let Some(f) = &mut d.fix { f.start += at.expr.0; f.end += at.expr.0 }
            }
            let whole = |code, m: &str| diag(code, at.expr.0, at.expr.1, m.into());
            match why {
                Trouble::Cycle(_) => diags.push(whole("recursive-constant", "the value of this constant depends on itself")),
                Trouble::Blocked if diags.is_empty() && self.too_deep => diags.push(whole("too-deep", TOO_DEEP)),
                _ => {}
            }
            self.blocked = true;
        }
        diags
    }
}

/// The type of a constant, if it can be one.
fn constant_type(t: &Type) -> Option<Tv> {
    match t {
        Type::Prim(p) if *p != Prim::Unit => Some(*p as Tv),
        Type::StaticStr => Some(REF_STR),
        Type::Ref(inner) if **inner == Type::Str => Some(REF_STR),
        _ => None,
    }
}

const TOO_DEEP: &str = "this is built from too many levels of other declarations";
pub const TOO_BIG: &str = "values of more than 1 GB are not supported";
