//! Types while a function is checked and lowered: numbers for the common ones,
//! small tables for the rest. Also finds out what the declarations a function
//! mentions mean, and records which ones those are.
//!
//! Every function starts from nothing here and looks only at declarations, so
//! the recorded list is complete, and what one function learns cannot differ
//! from what another does.
use crate::written::{Bound, Generics, ANON, FIRST, LINK, Lt, Of, STATIC, each_life};
use crate::parse::{K, Parser, special};
use crate::check::{Distinct, Hold, Plan};
use crate::instance::{self, Calls, Made};
use crate::consts::Tree;
use crate::list::List;
use crate::run::Stop;
use crate::traits::{Reason, Trait, Want};
use crate::{AliasSig, ConstSig, ConstValue, FieldSig, FnSig, Form, Known, Len, Prim, Sig, Sigs, StructSig, Type, consts, diag, diag_fix, is_std, suggest};
use crate::item::{ConstAt, FieldAt, prim_name};
use pon_ir::{Diag, Fix, SymId, Ty};
use std::borrow::Cow;
use std::collections::HashMap;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// A type: a `Prim` as its number, one of the values below, or an index.
pub type Tv = u32;
pub const UNIT: Tv = 0;
pub const BOOL: Tv = 1;
pub const I32: Tv = 2;
pub const U32: Tv = 3;
pub const USIZE: Tv = 6;
pub const I8: Tv = 7;
pub const U8: Tv = 8;
pub const F64: Tv = 11;
pub const ISIZE: Tv = 12;
pub const CHAR: Tv = 13;
pub const F32: Tv = 14;
pub const I128: Tv = 15;
pub const U128: Tv = 16;
/// How many primitive types there are.
pub const PRIMS: Tv = 17;
/// The type of an expression that never produces a value.
pub const NEVER: Tv = 17;
/// Unknown because of an error already reported; agrees with everything.
pub const ERR: Tv = 18;
/// `VAR + i` is variable `i`.
pub const VAR: Tv = 19;
/// `STRUCT + i` is `structs[i]`.
pub const STRUCT: Tv = 1 << 30;
/// `PARAM + i` is `params[i]`: a type of which only its bounds are known, because the function being
/// checked is one for many types.
pub const PARAM: Tv = 3 << 29;
/// `LEN + i` is no type, but the number `numbers[i]` that is given for a parameter such as `const N: usize`.
pub const LEN: Tv = 7 << 28;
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
    match t { F32 | F64 => Some(FAULT + 1), BOOL => Some(FAULT + 2), CHAR => Some(FAULT + 3), _ => is_int_ty(t).then_some(FAULT) }
}

// States of a type variable; any other value is the type it stands for.
/// Some integer type.
pub const INT: u32 = u32::MAX;
/// Some floating-point type (`f32` or `f64`).
pub const FLOAT: u32 = u32::MAX - 1;
/// Nothing known.
pub const ANY: u32 = u32::MAX - 2;
/// Nothing known, and `!` if that stays so.
pub const ANY_NEVER: u32 = u32::MAX - 3;

/// The machine type of each primitive. For `I128`/`U128`, each half is `Ty::U64`.
const TYS: [Ty; PRIMS as usize] = [
    Ty::Unit, Ty::Bool, Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::F64, Ty::I64, Ty::U32, Ty::F32, Ty::U64, Ty::U64,
];
pub fn machine(t: Tv) -> Ty { TYS[t as usize] }
pub fn is_float_ty(t: Tv) -> bool { t == F32 || t == F64 }
pub fn is_128_ty(t: Tv) -> bool { t == I128 || t == U128 }
/// A primitive type that fits in a single IR scalar (`Unit` through `F32`, not `I128`/`U128`).
pub fn is_single(t: Tv) -> bool { t < PRIMS && !is_128_ty(t) }
pub fn bits_of(t: Tv) -> u32 { if is_128_ty(t) { 128 } else { machine(t).bits() } }

pub fn is_var(t: Tv) -> bool { t.wrapping_sub(VAR) < STRUCT - VAR }
pub fn is_param(t: Tv) -> bool { t.wrapping_sub(PARAM) < LEN - PARAM }
#[inline]
pub fn is_number(t: Tv) -> bool { t.wrapping_sub(LEN) < DEF - LEN }
/// Of the integer types themselves, not variables.
pub fn is_int_ty(t: Tv) -> bool { t < PRIMS && 0b1_1001_0111_1111_1100 >> t & 1 != 0 }
/// Largest value of an integer type (up to 64 bits), and whether it is signed.
pub fn limit(t: Tv) -> (u64, bool) {
    if t == I128 { return (u64::MAX, true) }
    if t == U128 { return (u64::MAX, false) }
    let ty = machine(t);
    (u64::MAX >> (64 - ty.bits() + ty.is_signed() as u32), ty.is_signed())
}
/// An integer type without a sign; not an integer of which the type is still open.
pub fn is_unsigned(t: Tv) -> bool { is_int_ty(t) && !limit(t).1 }
/// Largest value of any integer type (including 128-bit), and whether it is signed.
pub fn limit128(t: Tv) -> (u128, bool) {
    if t == I128 { return (i128::MAX as u128, true) }
    if t == U128 { return (u128::MAX, false) }
    let (m, s) = limit(t);
    (m as u128, s)
}
thread_local! {
    /// Something was asked about a type that is not completed, so what was found means nothing.
    static MISSED: Cell<bool> = const { Cell::new(false) };
    /// All types are completed at once.
    static AT_ONCE: Cell<bool> = const { Cell::new(false) };
}
#[cold]
#[inline(never)]
fn miss() { MISSED.set(true) }
pub fn was_missed() -> bool { MISSED.get() }
/// Do something, and say whether something was missed in it.
pub fn missed_in<T>(f: impl FnOnce() -> T) -> (T, bool) {
    let outer = MISSED.replace(false);
    let r = f();
    (r, MISSED.replace(MISSED.get() || outer))
}
/// Do something with types of its own, which are completed as they are needed. If one was not in time, do it again with all of
/// them completed at once.
pub fn as_needed<T>(mut f: impl FnMut() -> T) -> T {
    let outer = (MISSED.replace(false), AT_ONCE.replace(false));
    let mut r = f();
    if MISSED.get() { AT_ONCE.set(true); r = f() }
    MISSED.set(outer.0);
    AT_ONCE.set(outer.1);
    r
}

/// The low bits of `v` that a value of this type has.
pub fn mask(t: Tv, v: u64) -> u64 { match machine(t).bits() { 64 => v, n => v & ((1 << n) - 1) } }

/// What was met in a list, to find what is there twice.
enum Met<T> {
    /// The library has nothing twice; only a compiler with its own checks looks.
    Sure,
    Few,
    /// A table is only worth it for a long list.
    Many(std::collections::HashSet<T>),
}
impl<T: Eq + std::hash::Hash + Copy> Met<T> {
    fn new(of: SymId, count: usize) -> Self { if is_std(of) && !cfg!(debug_assertions) { Met::Sure } else if count > 256 { Met::Many(Default::default()) } else { Met::Few } }
    /// Is number `k` of the list one of those before it?
    fn again(&mut self, k: usize, t: T, of: impl Fn(usize) -> T) -> bool { match self { Met::Sure => false, Met::Few => (0..k).any(|j| of(j) == t), Met::Many(met) => !met.insert(t) } }
}

/// A value of at most this many scalars is passed as those.
pub const BY_SCALARS: u64 = 4;
/// Larger values are refused, so that every offset fits in an i32.
pub const MAX_SIZE: u64 = 1 << 30;
/// A step from a reference to what it leads to, where the others are numbers of parts.
pub const DEREF: u32 = u32::MAX - 1;
/// Steps to parts of a list, as patterns tell them apart: from here on `BACK | least << 14 | k`,
/// element `k` from the end, where the last is 1, of a slice with at least `least` of them. One
/// counted from the front is a step with its number, as all are in an array.
pub const BACK: u32 = 1 << 28;
/// `MIDDLE | front << 14 | back`: a slice without so many elements at both ends.
pub const MIDDLE: u32 = 2 << 28;
/// `SPAN | from << 14 | to`: this part of an array.
pub const SPAN: u32 = 3 << 28;
/// Patterns can only tell this many elements apart.
pub const MOST_ELEMENTS: u32 = 1 << 14;
/// The two numbers in one of these steps.
pub fn ends(step: u32) -> (u32, u32) { (step >> 14 & (MOST_ELEMENTS - 1), step & (MOST_ELEMENTS - 1)) }
/// How many of a list are in a table that finds them by a number made of what they are, and the table. The list may
/// get shorter and others may follow, so what is found must be looked at.
#[derive(Default)]
pub struct Index(usize, HashMap<u64, Vec<u32>, std::hash::BuildHasherDefault<Same>>);
impl Index {
    /// The list has this length now, and `number` gives that of each.
    pub fn grow(&mut self, len: usize, number: impl Fn(usize) -> u64) { for i in self.0..len { self.add(i, number(i)) } self.0 = len }
    pub fn add(&mut self, i: usize, number: u64) { let all = self.1.entry(number).or_default(); if !all.contains(&(i as u32)) { all.push(i as u32) } }
    pub fn cut(&mut self, len: usize) { self.0 = self.0.min(len) }
    pub fn of(&self, number: u64) -> impl Iterator<Item = usize> + '_ { self.1.get(&number).into_iter().flatten().map(|i| *i as usize) }
}
/// Numbers from `number_of` need no other hash.
#[derive(Default)]
struct Same(u64);
impl std::hash::Hasher for Same {
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
    fn write(&mut self, _: &[u8]) {}
    fn write_u64(&mut self, n: u64) { self.0 = n }
}
/// For `Types::index`.
pub fn number_of(sym: SymId, args: &[Tv]) -> u64 { args.iter().fold(sym.0 as u64, |all, a| (all.rotate_left(5) ^ *a as u64).wrapping_mul(0x517C_C1B7_2722_0A95)) }
fn number_for(s: &Struct) -> u64 { number_of(s.sym, &s.args) }
/// How deeply declarations may be built from others.
use crate::MAX_LEVELS;
const MAX_CHAIN: u32 = MAX_LEVELS;
/// How often a type may be met only in a vector or the like of one that was itself met so. A type that has another
/// one of itself in it each time, as in `struct S<T> { v: Vec<S<Vec<T>>> }`, would never end.
const MAX_HOPS: u32 = 256;
/// Of how many types one may be made, and how many of them may stand in each other. All that looks through a type
/// goes that deep, and comes by as often.
const MAX_PARTS: u32 = 1 << 13;
/// How many parts of types may be looked at for one item. Where a variable stood when a type was made there may be
/// a large one later, and so on, so that its size shows only then.
const MAX_STEPS: u32 = 1 << 24;
/// How many declared types, with arguments, one function may have to do with.
const MAX_TYPES: usize = 50_000;

/// The type variables of a function, as a union-find forest, and the implementations found for types
/// with variables in them. The first flag: a type that is not known was looked at, which lowering must
/// never do. The second: a variable became a 128-bit integer. Its operations need more than one block, but
/// what was checked before could not know that.
#[derive(Default, Clone)]
pub struct Vars(pub List<Cell<u32>>, pub Vec<(Trait, Reason)>, pub Cell<bool>, pub Cell<bool>);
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
    pub fn set(&self, t: Tv, to: u32) {
        if is_128_ty(to) { self.3.set(true) }
        self.0[(t - VAR) as usize].set(to)
    }
    #[cold]
    fn lost(&self) -> Tv { self.2.set(true); UNIT }
    /// The type once everything is known: rustc's defaults for what is still open.
    #[inline]
    pub fn settle(&self, t: Tv) -> Tv {
        match self.find(t) {
            t if t < PRIMS || t >= STRUCT => t,
            t if is_var(t) => match self.state(t) { INT => I32, FLOAT => F64, ANY => self.lost(), _ => UNIT },
            NEVER => UNIT,
            _ => self.lost(),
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
/// which `Fault` it is. A length that is not known is `OPEN_LEN` and what stands for it, a variable or
/// parameter; `Types::get` gives the number once there is one.
#[derive(Clone, Copy, Debug)]
pub struct Def { pub kind: Kind, pub bulk: Bulk, pub elem: Tv, pub len: u64 }

/// Of how many types one is made with itself, and how many of them stand in each other. What was open when it was
/// made counts as one.
#[derive(Clone, Copy, Debug)]
pub struct Bulk { levels: u8, parts: [u8; 2] }
/// The same to count with.
#[derive(Clone, Copy)]
pub struct Sum { levels: u32, parts: u32 }
impl Bulk {
    pub const ONE: Bulk = Bulk { levels: 1, parts: [1, 0] };
    #[inline(always)]
    fn sum(self) -> Sum { Sum { levels: self.levels as u32, parts: u16::from_le_bytes(self.parts) as u32 } }
}
impl Sum {
    const ONE: Sum = Sum { levels: 1, parts: 1 };
    #[inline(always)]
    fn with(self, part: Sum) -> Sum { Sum { levels: self.levels.max(part.levels + 1), parts: self.parts.saturating_add(part.parts) } }
    /// None if a type may not be so large.
    #[inline(always)]
    fn fits(self) -> Option<Bulk> { (self.parts <= MAX_PARTS && self.levels <= MAX_LEVELS).then(|| Bulk { levels: self.levels as u8, parts: (self.parts as u16).to_le_bytes() }) }
}

/// What has no end, or none that is worth waiting for. It is an error, never an answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Over {
    /// A type of too many parts.
    Type,
    /// Declarations in declarations.
    Chain,
    /// Too many different types.
    Many,
    /// To know whether a type has a trait, or what an associated type is, needs that of another one, and so on.
    Trait,
    /// A value that has no room, by the types that a declaration or function is for.
    Room,
}
impl Over {
    pub fn code(self) -> &'static str { match self { Over::Room => "unsupported", Over::Many => "too-large", _ => "too-deep" } }
    pub fn message(self) -> &'static str {
        match self {
            Over::Type => "a type here is made of too many others, which stand in each other without an end or nearly so; put what grows in an enum or a `Vec` instead of a type of its own",
            Over::Chain => TOO_DEEP,
            Over::Many => TOO_MANY,
            Over::Room => TOO_BIG,
            Over::Trait => "whether a type here has a trait, or what an associated type stands for, depends on ever more others without an end or nearly so; change the bounds or the associated types that need each other",
        }
    }
}

const OPEN_LEN: u64 = 1 << 63;
/// Stands for the known lengths that look like an open one. It is too much for any element, even for one without a
/// size, as this does not say how many there are.
pub const MOST_LEN: u64 = OPEN_LEN - 1;
pub fn is_open(len: u64) -> bool { len >> 32 == OPEN_LEN >> 32 }
/// A known length, as it stands in a `Def`.
pub fn closed_len(len: u64) -> u64 { if is_open(len) { MOST_LEN } else { len } }

/// Where a type is written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// In the header of a function, or in its body.
    Fn,
    /// The type of a field or of a constant in an `impl`, which must name its lifetimes.
    Field,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Only seen as the element of a vector, whose layout does not depend on it.
    Later,
    Busy, Broken, Done,
}

/// What parameters in written types stand for, and whose names the others are.
#[derive(Clone, Default, Debug)]
pub struct Frame<'s> {
    pub env: Vec<Tv>, pub std: bool, pub bounds: &'s [Bound],
    /// The declaration.
    pub of: Option<SymId>,
}

/// A type of which only its bounds are known.
pub struct Param {
    pub name: String,
    /// The number of the type parameter, or `NO_NUMBER` for a projection.
    pub number: u32,
    /// Bits of `Known`.
    pub known: u16,
    /// For `<T as Trait>::Name`.
    pub of: Option<(Trait, Box<str>)>,
    /// For what the result of a function hides: that, its type parameters, and which one.
    pub hidden: Option<(SymId, Vec<Tv>, u8)>,
    /// And how many lifetimes that function has, with those that its parameters leave out.
    pub lives: u32,
    /// It is a number of this type.
    pub number_type: Option<Prim>,
    /// It may have no size.
    pub loose: bool,
    /// Of the types that it follows from.
    pub bulk: Bulk,
}
pub const NO_NUMBER: u32 = u32::MAX;

/// A copy of a function that has been checked: the plan for it, its number, a hash of its text, and the
/// closures in it as far as they were needed.
pub struct Copying { pub plan: Arc<Plan>, pub within: SymId, pub made: Vec<Tv> }
/// The numbers of closures of the function that is checked go down from the last one.
pub fn own_closure(i: u32) -> SymId { SymId(u32::MAX - i) }
pub(crate) const FEW: u32 = 1 << 20;
/// For what the result of a function hides, its number and that of the bound are in the second, from here on.
pub const BY_RESULT: usize = 1 << 16;
pub type Origin = Rc<(SymId, usize, Vec<Tv>)>;
/// A closure: what it takes, as a tuple, and what it gives.
pub struct Lambda {
    pub params: Tv, pub ret: Tv,
    /// None as long as its body is not looked at.
    pub kind: Option<Calls>,
    /// What those who are given it need.
    pub needed: Calls,
    /// If it is written as an argument: how that is called, by which bound of which declaration, and the types
    /// of its parameters.
    pub wanted: Option<(Calls, Origin)>,
    /// Calling it changes nothing that it keeps, but perhaps what that refers to.
    pub fixed: bool,
    /// For each slot of the parameters and the result: 0, or the number of a lifetime that is a new
    /// one for each call.
    pub binds: Vec<u32>,
    /// It is written where this pointer to a function is wanted, which says what is new for each call.
    pub points: Option<Tv>,
    /// It is this function by its name, with these types: all of those are of one type.
    pub names: Option<(Names, Vec<Tv>)>,
}
/// What a name as a value stands for: a function, a built-in method, or a constructor as it is written.
#[derive(PartialEq)]
pub enum Names { Function(SymId), Method(u8), Path(Box<[u8]>) }

/// What a type of the library is, as far as that is asked again and again: its name would have to be looked up each time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Other,
    /// `Rc`, `Arc` or their `Weak`
    Shared,
    RawConst, RawMut, NonNull,
    /// What is in it stays when it goes away.
    Keeper,
    /// `Path` and `OsStr`, which are only there behind a reference.
    Unsized,
}
impl Role {
    pub fn of(sym: SymId, sigs: &Sigs) -> Role {
        if !is_std(sym) { return Role::Other }
        match sigs.name(sym) {
            "Rc" | "Weak" | "Arc" | "ArcWeak" => Role::Shared,
            "RawConst" => Role::RawConst,
            "RawMut" => Role::RawMut,
            "NonNull" => Role::NonNull,
            "ManuallyDrop" | "MaybeUninit" => Role::Keeper,
            "Path" | "OsStr" => Role::Unsized,
            _ => Role::Other,
        }
    }
}
/// A declared struct or enum, with these arguments.
pub struct Struct {
    pub sym: SymId,
    pub role: Role,
    pub args: Vec<Tv>,
    /// It is a closure, one of `Types::closures`, and its fields are what that keeps.
    pub closure: Option<u32>,
    /// It is a `dyn`: see `object`.
    pub object: bool,
    /// Additional auto traits promised by a trait object.
    pub markers: u8,
    /// Auto traits proved for this concrete type after all its fields were known.
    pub proven: Cell<u8>,
    /// For a closure whose types are all known, what `slots` gives and 1 more. Each one that gives what it keeps has twice as
    /// many as that.
    slots: Cell<usize>,
    /// How many lifetimes it has as parameters.
    pub lives: u32,
    state: State,
    /// Range in `Types::fields`. For an enum, the fields of all variants.
    pub first: u32,
    pub count: u32,
    /// For an enum, the range in `Types::variants`.
    pub variants: Option<(u32, u32)>,
    pub shape: OnceCell<Rc<Shape>>,
    /// The traits that it has, as bits of `Known`, and for each the arguments that must have it too.
    known: u16,
    needs: [u32; Known::NAMES.len()],
    /// Those for which there is an `impl`, instead of a derived one.
    pub custom: u16,
    /// Those of which only the `impl` itself says for which arguments it is.
    pub(crate) special: u16,
    /// Something in it must be freed, and not every value of it has all the scalars. For one without
    /// arguments.
    owns: bool,
    varies: Cell<Option<bool>>,
    /// It has no more bytes than that.
    pub most: u64,
    bulk: Bulk,
}
pub struct Field<'s> {
    pub name: &'s str,
    pub ty: Tv,
    /// If it is not `pub`: the type that it is in, and `FieldSig::open`. See `Types::is_private`.
    pub closed: Option<(SymId, u8)>,
}
pub struct Variant<'s> {
    pub name: &'s str,
    pub form: Form,
    /// Its fields, counted from the first of the enum.
    pub first: u32,
    pub count: u32,
    /// What `as` makes of it, as an isize.
    pub number: u64,
}

impl Struct {
    /// Has it an `impl Drop` in the program? Those of the library say themselves when they are gone.
    pub fn marked(&self) -> bool { self.custom & Known::Drop.bit() != 0 && !instance::is_std(self.sym) }
    /// Are its fields known?
    pub fn is_done(&self) -> bool { self.state == State::Done }
}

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

/// A lifetime or type parameter of a declaration, by number.
#[derive(Clone, Copy, PartialEq)]
enum Parameter { Life(Lt), Type(u8) }

/// What is wrong with the declaration of a struct or enum, and at which field or variant.
pub enum Fault {
    Field(usize, Trouble), Itself(&'static str, String),
    /// The constant that is the number of a variant.
    Number(usize, (Vec<Diag>, Trouble)),
}
pub use crate::layout::{Coding, Layout, Shape};

pub struct Types<'s> {
    pub sigs: &'s Sigs,
    pub params: Vec<Param>,
    pub frame: Frame<'s>,
    /// What is known of parameters and others, by the bounds of the function being checked.
    pub givens: Vec<Trait>,
    /// And of the associated types in them.
    pub equal: Vec<(Trait, Box<str>, Tv)>,
    /// An associated type that cannot be both of these, which `promise` reports.
    pub clash: Option<(Box<str>, Tv, Tv)>,
    /// The implementations found for types without variables.
    pub found: Vec<(Trait, Reason)>,
    /// As `index`, for `found`.
    pub found_index: RefCell<Index>,
    /// Types that the traits in `found` name: where that is, the name, and the type.
    pub named: Vec<(usize, Box<str>, Tv)>,
    pub named_index: RefCell<Index>,
    /// What is still to be shown, and what needs it.
    pub wants: Vec<Want>,
    pub at: (u32, u32),
    pub closures: Vec<Lambda>,
    /// What must have these traits, which depends on what closures keep.
    pub copied: Vec<(Tv, SymId, (u32, u32))>,
    /// This is about a copy, where lifetimes are of no interest any more.
    pub in_copy: bool,
    /// Those of `Box` and `RefCell`.
    box_sym: SymId,
    cell_sym: SymId,
    /// Has a type of the program a `Deref`? See `may_lead`.
    pub leads: OnceCell<bool>,
    /// The text is what the declarations keep of a constant or `const fn`, whose places are not those of the item.
    pub from_text: bool,
    /// The type being resolved does not say its lifetimes.
    no_lives: bool,
    /// Closures that turn into pointers, and pointers that are called.
    pub pointed: Vec<(Tv, (u32, u32))>,
    /// What the result of the function being checked hides.
    pub hiding: Vec<Tv>,
    /// Something is hidden by the result of a function that is called.
    pub hides: bool,
    /// Some type used here has a known trait by an `impl`.
    customs: bool,
    /// Some type of the program has a `Drop`.
    droppers: bool,
    /// First struct that makes each query true. A trial can discard a suffix of structs.
    first_custom_object: Option<usize>,
    first_special: Option<usize>,
    /// The module of the text that is read.
    pub home: u16,
    /// It is a copy, so all that is hidden can be known, and what the closures in it are.
    pub copying: Option<Copying>,
    /// The variables of the function, while a type is resolved.
    pub vars: Vars,
    /// How often a variable has become something.
    pub changes: Cell<u32>,
    /// Some variable has become something without a size.
    pub unsized_vars: Cell<bool>,
    pub defs: Vec<Def>,
    /// The shapes of those of `defs` that are compound, as far as they are known: see `compound_shape`.
    pub shapes: RefCell<Vec<Option<Rc<Shape>>>>,
    numbers: RefCell<Vec<u64>>,
    /// The function that is being checked, or that is copied.
    pub checked: Option<(SymId, Vec<Tv>)>,
    /// The declaration that is being checked itself.
    pub declaring: Option<SymId>,
    /// Of tuples and the like.
    parts: Vec<Tv>,
    pub structs: Vec<Struct>,
    pub plain: Cell<usize>,
    /// Once there are many: how many of `structs` are in the table, and those with the same number made of name and arguments.
    index: RefCell<Index>,
    /// Which of `structs` got fields, in this order.
    filled: Vec<u32>,
    has_cells: bool,
    pub fields: Vec<Field<'s>>,
    variants: Vec<Variant<'s>>,
    /// Constants evaluated so far: type and bits. For text, those are an index into `texts`.
    consts: Vec<(SymId, State, Tv, u64)>,
    pub texts: Vec<String>,
    pub trees: Vec<Arc<consts::Tree>>,
    /// Structs in the state `Later`, which the declaration around them completes.
    pub later: Vec<(usize, u32)>,
    /// They may stay so until they are needed.
    lazy: bool,
    /// Some did.
    pub unmet: bool,
    /// Behind how many vectors and the like the type stands that is declared now.
    behind: u32,
    /// The types of which it is being asked why there is no such type.
    explained: Vec<usize>,
    /// Variables for the parts that the type to resolve next leaves open.
    pub open: Vec<Tv>,
    /// Inside how many vectors the type being resolved is.
    pub in_vec: u32,
    /// Types and constants looked at.
    pub uses: Distinct,
    /// Is what is there only for tests known here?
    pub tests: bool,
    /// Lookups made through shared references, including aliases and supertraits.
    indirect_uses: RefCell<Vec<SymId>>,
    /// Something needed is declared wrongly, and is reported there.
    pub blocked: bool,
    /// Set by the checker when a constant expression mentions the constant that
    /// is being evaluated, for `consts` to pass on.
    pub cycle: Option<SymId>,
    /// How deep the current declaration is inside others.
    chain: u32,
    /// What `chain` is while nothing is being declared: more than 0 in the value of a constant.
    idle: u32,
    too_deep: bool,
    /// How many of `consts` do not count if they are known.
    apart: usize,
    /// How many traits and associated types are looked for because of each other.
    pub nest: u32,
    /// What has been found to have no end, and where. The item is refused then, whatever else is found.
    over: Cell<Option<(Over, (u32, u32))>>,
    /// Something about how large types can be that had variables in them when they were made.
    loose: Cell<u32>,
    /// Counts up to `MAX_STEPS`.
    steps: Cell<u32>,
    /// How many implementations have been tried for what is asked now.
    pub tried: Cell<u32>,
    /// The copy of a generic type for some arguments was too big, which nothing says at its declaration.
    huge: bool,
    /// How many times one of these was made to answer what another one asks.
    pub asked: u32,
    /// Nothing more will be known of the types: a number that is still open is an `i32` or `f64`.
    pub last: bool,
}

impl<'s> Types<'s> {
    pub fn new(sigs: &'s Sigs) -> Self {
        let [box_sym, cell_sym] = instance::often();
        Types {
            sigs, box_sym, cell_sym, params: Vec::new(), frame: Frame::default(), givens: Vec::new(), equal: Vec::new(), clash: None, found: Vec::new(), found_index: RefCell::default(), named: Vec::new(), named_index: RefCell::default(), wants: Vec::new(), at: (0, 0), closures: Vec::new(), copied: Vec::new(), in_copy: false, leads: OnceCell::new(), from_text: false, no_lives: false, pointed: Vec::new(), hiding: Vec::new(), hides: false, customs: false, first_custom_object: None, first_special: None, droppers: false, home: 0, copying: None, checked: None, declaring: None, vars: Vars::default(), changes: Cell::new(0), unsized_vars: Cell::new(false), defs: Vec::new(), shapes: RefCell::default(), numbers: RefCell::default(), parts: Vec::new(), structs: Vec::new(), plain: Cell::new(0), index: RefCell::default(), filled: Vec::new(), has_cells: false, fields: Vec::new(), variants: Vec::new(), consts: Vec::new(), texts: Vec::new(), trees: Vec::new(), uses: Distinct::default(), tests: true, indirect_uses: RefCell::default(), later: Vec::new(), lazy: !AT_ONCE.get(), unmet: false, behind: 0, explained: Vec::new(), open: Vec::new(), in_vec: 0, blocked: false, cycle: None, chain: 0, idle: 0, too_deep: false, apart: 0, nest: 0, over: Cell::new(None), loose: Cell::new(0), steps: Cell::new(0), tried: Cell::new(0), huge: false, asked: 0, last: false,
        }
    }

    pub fn def(&mut self, kind: Kind, elem: Tv, len: u64) -> Tv {
        if elem == STR && kind == Kind::Ref { return REF_STR }
        // Reuse a recent equal one, which keeps comparisons short.
        for (i, d) in self.defs.iter().enumerate().rev().take(4) {
            if d.kind == kind && d.elem == elem && d.len == len { return DEF + i as u32 }
        }
        let Some(bulk) = Sum::ONE.with(self.bulk(elem)).fits() else { return self.too_large() };
        self.defs.push(Def { kind, bulk, elem, len });
        DEF + self.defs.len() as u32 - 1
    }
    /// The first type of this name with these arguments, and with `markers` with those.
    pub fn declared_as(&self, sym: SymId, args: &[Tv], markers: Option<u8>) -> Option<usize> {
        let is = |s: &Struct| s.sym == sym && s.args == args && markers.is_none_or(|m| m == s.markers);
        if self.structs.len() < 64 { return self.structs.iter().position(is) }
        let mut index = self.index.borrow_mut();
        index.grow(self.structs.len(), |i| number_for(&self.structs[i]));
        index.of(number_of(sym, args)).filter(|i| self.structs.get(*i).is_some_and(is)).min()
    }
    /// The name or the arguments of one are others now.
    pub fn renamed(&mut self, i: usize) {
        let index = self.index.get_mut();
        if i < index.0 { index.add(i, number_for(&self.structs[i])) }
    }
    /// How large a type is.
    #[inline]
    fn bulk(&self, t: Tv) -> Sum {
        if t < VAR { return Sum::ONE }
        match if t < STRUCT { self.vars.find(t) } else { t } {
            t @ STRUCT..PARAM => self.structs[(t - STRUCT) as usize].bulk.sum(),
            t @ PARAM..DEF => self.params.get((t - PARAM) as usize).map_or(Sum::ONE, |p| p.bulk.sum()),
            t @ DEF..STR => self.defs[(t - DEF) as usize].bulk.sum(),
            _ => Sum::ONE,
        }
    }
    /// How large one with these parts is, if it may be.
    pub fn bulk_of(&self, parts: &[Tv]) -> Option<Bulk> { parts.iter().fold(Sum::ONE, |b, p| b.with(self.bulk(*p))).fits() }
    /// The same for a closure that keeps these. One that keeps only a reference to another, as those in chains of iterators
    /// do, is one level more, not two.
    fn bulk_of_kept(&self, keeps: &[Tv]) -> Option<Bulk> { keeps.iter().fold(Sum::ONE, |b, p| b.with(self.bulk(self.kept_itself(*p)))).fits() }
    fn kept_itself(&self, t: Tv) -> Tv { match self.get(t) { Some(d) if matches!(d.kind, Kind::Ref | Kind::RefMut) => self.vars.find(d.elem), _ => t } }
    /// Is it at least half of what may be? What an endless function asks for in the end is.
    pub fn is_large(&self, t: Tv) -> bool { let b = self.bulk(t); b.levels > MAX_LEVELS / 2 || b.parts > MAX_PARTS / 2 }
    #[cold]
    fn too_large(&self) -> Tv { self.goes_on(Over::Type); ERR }
    /// Give up on the item, because this has no end.
    #[cold]
    pub fn goes_on(&self, what: Over) { if self.over.get().is_none() { self.over.set(Some((what, self.at))) } }
    /// A variable stands now for a type that has `n` others in it. So may each of those later, and only 64 of the first
    /// kind or 10 of the others in each other can make a type too large.
    pub fn left_open(&self, n: u32) {
        let (was, more) = (self.loose.get(), if n == 1 { 1 } else { 6 * (u32::BITS - (n - 1).leading_zeros()) });
        self.loose.set(was + more);
        // Now and then in between too, because all that looks through types goes as deep as they are.
        if was + more >= 128 && (was + more).ilog2() > was.ilog2() { self.weigh() }
    }
    /// With all known that will be, is a type too large now?
    #[inline]
    pub fn weigh(&self) { if self.loose.get() >= 64 && !self.is_over() { self.weigh_all() } }
    fn weigh_all(&self) {
        let mut known = vec![Sum { levels: 0, parts: 0 }; self.defs.len() + self.structs.len()];
        for t in (0..self.defs.len() as u32).map(|i| DEF + i).chain((0..self.structs.len() as u32).map(|i| STRUCT + i)) {
            if self.weight(t, MAX_LEVELS, &mut known).fits().is_none() { return self.goes_on(Over::Type) }
        }
    }
    fn weight(&self, t: Tv, left: u32, known: &mut [Sum]) -> Sum {
        // What was made for a trial that is over may still have variables that went away with it.
        if is_var(t) && (t - VAR) as usize >= self.vars.0.len() { return Sum::ONE }
        let t = if t >= STRUCT { t } else { self.vars.find(t) };
        let at = match t {
            STRUCT..PARAM => self.defs.len() + (t - STRUCT) as usize,
            DEF..STR => (t - DEF) as usize,
            _ => return self.bulk(t),
        };
        if known[at].levels != 0 { return known[at] }
        if left == 0 { return Sum { levels: MAX_LEVELS + 1, parts: 0 } }
        let mut add = |b: Sum, p: Tv| b.with(self.weight(p, left - 1, known));
        let b = if t < PARAM {
            let s = &self.structs[(t - STRUCT) as usize];
            if s.closure.is_some() && s.args.is_empty() { self.fields_of(s).iter().fold(Sum::ONE, |b, f| add(b, self.kept_itself(f.ty))) } else { s.args.iter().fold(Sum::ONE, |b, p| add(b, *p)) }
        } else {
            let d = self.defs[at];
            if d.kind.is_compound() { self.parts_of(d).iter().fold(Sum::ONE, |b, p| add(b, *p)) } else { add(Sum::ONE, d.elem) }
        };
        known[at] = b;
        b
    }
    /// Whoever looks at all parts of a type counts here, and stops if this is true. Where there is only one, that takes
    /// no longer than the type is deep.
    #[inline(always)]
    pub fn is_many(&self, parts: &[Tv]) -> bool { parts.len() > 1 && self.is_enough(1) }
    #[inline(always)]
    pub fn is_enough(&self, steps: u32) -> bool {
        let n = self.steps.get() + steps;
        self.steps.set(n);
        n > MAX_STEPS && self.too_many(steps)
    }
    #[cold]
    #[inline(never)]
    fn too_many(&self, steps: u32) -> bool {
        self.steps.set(MAX_STEPS);
        self.goes_on(if steps < 1 << 10 { Over::Type } else { Over::Trait });
        true
    }
    #[inline(always)]
    pub fn is_over(&self) -> bool { self.over.get().is_some() }
    /// Was it given up in a text of its own? Then the place in there says nothing here.
    pub fn moved(&self, was: bool) { if !was && let Some((what, _)) = self.over.get() { self.over.set(Some((what, self.at))) } }
    /// What was given up on, if anything. Then nothing else is worth to be said about the item.
    pub fn over(&self) -> Option<(Over, (u32, u32))> { self.over.get() }
    /// How many types there are, to forget those that are made from here on. None while something is
    /// declared.
    pub fn made(&self) -> Option<[usize; 8]> {
        (self.chain == 0).then_some([self.defs.len(), self.parts.len(), self.structs.len(), self.fields.len(), self.variants.len(), self.consts.len(), self.closures.len(), self.filled.len()])
    }
    /// Was `t` there already when that was all?
    pub fn is_older(&self, t: Tv, made: Option<[usize; 8]>, params: usize) -> bool {
        match t { DEF..STR => made.is_none_or(|m| ((t - DEF) as usize) < m[0]), PARAM..DEF => ((t - PARAM) as usize) < params, STRUCT..PARAM => made.is_none_or(|m| ((t - STRUCT) as usize) < m[2]), _ => true }
    }
    pub fn unmake(&mut self, made: Option<[usize; 8]>) {
        let Some([defs, parts, structs, fields, variants, consts, closures, filled]) = made else { return };
        // Constants and closures that were met for the first time need theirs.
        if self.consts.len() != consts || self.closures.len() != closures || self.filled[filled..].iter().any(|i| (*i as usize) < structs) { return }
        self.filled.truncate(filled);
        self.index.get_mut().cut(structs);
        self.defs.truncate(defs);
        self.shapes.get_mut().truncate(defs);
        self.parts.truncate(parts);
        self.structs.truncate(structs);
        self.first_custom_object = self.first_custom_object.filter(|&i| i < structs);
        self.first_special = self.first_special.filter(|&i| i < structs);
        self.plain.set(self.plain.get().min(structs));
        self.fields.truncate(fields);
        self.variants.truncate(variants);
    }
    /// A tuple, `Option` or `Result` of these. `()` is no tuple.
    pub fn compound(&mut self, kind: Kind, parts: &[Tv]) -> Tv {
        if parts.is_empty() { return UNIT }
        for (i, d) in self.defs.iter().enumerate().rev().take(8) {
            if d.kind == kind && self.parts_of(*d) == parts { return DEF + i as u32 }
        }
        let Some(bulk) = self.bulk_of(parts) else { return self.too_large() };
        let elem = self.parts.len() as u32;
        self.parts.extend_from_slice(parts);
        self.defs.push(Def { kind, bulk, elem, len: parts.len() as u64 });
        DEF + self.defs.len() as u32 - 1
    }
    /// The parts of a tuple, `Option` or `Result`. None of others.
    pub fn parts_of(&self, d: Def) -> &[Tv] {
        if d.kind.is_compound() { &self.parts[d.elem as usize..][..d.len as usize] } else { &[] }
    }
    /// The same for a type, if it is of that kind.
    pub fn parts(&self, t: Tv, kind: Kind) -> &[Tv] { self.get(t).filter(|d| d.kind == kind).map_or(&[], |d| self.parts_of(d)) }
    /// Is this true of the type, or of one that it is made of or refers to? A declared one counts as
    /// made of its arguments.
    pub fn any(&self, vars: &Vars, t: Tv, is: &impl Fn(Tv) -> bool) -> bool {
        let mut t = vars.find(t);
        loop {
            if is(t) { return true }
            if t < STRUCT { return false }
            let all = |parts: &[Tv]| self.is_many(parts) || parts.iter().any(|p| self.any(vars, *p, is));
            let Some(d) = self.get(t) else { return self.as_struct(t).is_some_and(|s| all(&s.args)) };
            if d.kind.is_compound() { return all(self.parts_of(d)) }
            if d.kind == Kind::Array && is_open(d.len) && is(d.len as Tv) { return true }
            t = vars.find(d.elem);
        }
    }
    /// The number of lifetimes in it: one for each reference, the parameters of structs, and one for
    /// all that a type parameter may have. They stand in the order in which the type is written.
    pub fn slots(&self, vars: &Vars, t: Tv) -> usize {
        let (mut t, mut n) = (vars.settle(t), 0);
        if t < STRUCT { return 0 }
        let all = |parts: &[Tv]| if self.is_many(parts) { 0 } else { parts.iter().fold(0usize, |n, p| n.saturating_add(self.slots(vars, *p))) };
        while let Some(d) = self.get(t) {
            match d.kind {
                Kind::RefStr => return n + 1,
                Kind::Str | Kind::String | Kind::Fault => return n,
                k if k.is_compound() => return n.saturating_add(all(self.parts_of(d))),
                k => n += (k == Kind::Ref || k == Kind::RefMut) as usize,
            }
            t = vars.settle(d.elem);
        }
        // What a closure keeps comes first, then what it takes and gives.
        let whole = |s: &Struct, i: u32| {
            if s.slots.get() > 0 { return s.slots.get() - 1 }
            let c = &self.closures[i as usize];
            if self.is_enough(1) { return 0 }
            let n = self.fields_of(s).iter().map(|f| f.ty).chain([c.params, c.ret]).fold(0usize, |n, t| n.saturating_add(self.slots(vars, t)));
            if instance::is_made(s.sym) && s.sym.0 <= u32::MAX - FEW { s.slots.set(n.saturating_add(1)) }
            n
        };
        if is_param(t) { return n + self.param_slots(vars, t) }
        n.saturating_add(self.as_struct(t).map_or(0, |s| (s.lives as usize).saturating_add(match s.closure { Some(i) => whole(s, i), None => all(&s.args) })))
    }
    /// What a function hides may have in it all that this is called with: each lifetime that its parameters leave
    /// out, those that it declares, and those in its types. What follows from other types may have those of all of them.
    fn param_slots(&self, vars: &Vars, t: Tv) -> usize {
        let p = self.param(t);
        let all = |list: &[Tv]| if self.is_many(list) { 0 } else { list.iter().map(|t| self.slots(vars, *t)).sum::<usize>() };
        if p.number_type.is_some() { return 0 }
        if let Some((_, env, _)) = &p.hidden { return p.lives as usize + all(env) }
        let Some((is, _)) = &p.of else { return 1 };
        let lives = self.trait_sig(is.of).map_or(0, |s| s.around.gen_.lives.len());
        lives + if self.follows_whole(is.args[0]) { all(&is.args) } else { 1 + all(&is.args[1..]) }
    }
    /// Has what follows from this type all lifetimes that are in it? In `<&'a C as IntoIterator>::IntoIter` that is also the `'a`.
    pub fn follows_whole(&self, t: Tv) -> bool {
        let t = self.vars.settle(t);
        if is_param(t) { self.is_opaque(t) } else { self.slots(&self.vars, t) > 0 }
    }
    /// Does this follow from what the result of a function hides, or from another type with lifetimes of its own?
    pub fn is_opaque(&self, t: Tv) -> bool {
        let t = self.vars.settle(t);
        is_param(t) && self.params.get((t - PARAM) as usize).is_some_and(|p| p.hidden.is_some() || p.of.as_ref().is_some_and(|(is, _)| self.follows_whole(is.args[0])))
    }
    /// How many lifetimes the parameters of a function leave out.
    pub fn left_out(&self, params: &[Type]) -> usize {
        let mut all = vec![];
        for p in params { self.lifetimes(p, &mut all) }
        all.iter().filter(|l| **l == ANON).count()
    }
    /// Has it a lifetime?
    pub fn holds(&self, vars: &Vars, t: Tv) -> bool { t >= STRUCT && self.slots(vars, t) > 0 }
    /// For a resolved type.
    #[inline]
    pub fn get(&self, t: Tv) -> Option<Def> {
        if t < DEF { return None }
        if t < STR { return self.defs.get((t - DEF) as usize).map(|d| if d.kind == Kind::Array && is_open(d.len) { Def { len: self.length(d.len as Tv), ..*d } } else { *d }) }
        if t >= FAULT { return Some(Def { kind: Kind::Fault, bulk: Bulk::ONE, elem: U8, len: (t - FAULT) as u64 }) }
        Some(Def { kind: match t { STR => Kind::Str, REF_STR => Kind::RefStr, _ => Kind::String }, bulk: Bulk::ONE, elem: U8, len: 0 })
    }
    /// What stands for this number in a type.
    pub fn number(&self, n: u64) -> Tv {
        let mut all = self.numbers.borrow_mut();
        LEN + all.iter().position(|x| *x == n).unwrap_or_else(|| { all.push(n); all.len() - 1 }) as Tv
    }
    pub fn number_of(&self, t: Tv) -> Option<u64> { is_number(t).then(|| self.numbers.borrow()[(t - LEN) as usize]) }
    /// As the length of an array: the number, or `OPEN_LEN` and what stands for it.
    pub fn length(&self, t: Tv) -> u64 {
        let t = self.vars.find(t);
        if let Some(n) = self.number_of(t) { return closed_len(n) }
        if is_param(t) || is_var(t) { OPEN_LEN | t as u64 } else { 0 }
    }
    /// What stands for the length of an array.
    pub fn len_type(&self, len: u64) -> Tv { if is_open(len) { len as Tv } else { self.number(len) } }
    #[inline]
    pub fn kind(&self, t: Tv) -> Option<Kind> {
        if t < DEF { return None }
        if t < STR { return self.defs.get((t - DEF) as usize).map(|d| d.kind) }
        self.get(t).map(|d| d.kind)
    }
    pub fn as_struct(&self, t: Tv) -> Option<&Struct> {
        if t >= STRUCT && t < DEF { self.structs.get((t - STRUCT) as usize) } else { None }
    }
    pub fn variants_of(&self, s: &Struct) -> &[Variant<'s>] { self.needs(s); s.variants.map_or(&[], |(from, to)| &self.variants[from as usize..to as usize]) }
    /// The type of the numbers of an enum.
    pub fn numbers_of(&self, s: &Struct) -> Tv { match self.sigs.signature(s.sym) { Some(Sig::Struct(d)) => d.numbers as Tv, _ => ISIZE } }
    /// Can `as` give the number of a value? Not with values in the enum, nor with `A()` or `A {}` if numbers are given to variants.
    pub fn has_numbers(&self, s: &Struct) -> bool {
        s.variants.is_some() && s.count == 0 && (self.variants_of(s).iter().all(|v| v.form == Form::Plain)
            || matches!(self.sigs.signature(s.sym), Some(Sig::Struct(StructSig { variants: Some(v), .. })) if v.iter().all(|v| v.number.is_none())))
    }
    pub fn is_compound(&self, t: Tv) -> bool { self.kind(t).is_some_and(Kind::is_compound) }
    /// A reference to anything but text.
    pub fn is_ref(&self, t: Tv) -> bool { matches!(self.kind(t), Some(Kind::Ref | Kind::RefMut)) }
    /// Without a size, so only something behind a reference.
    pub fn is_unsized(&self, t: Tv) -> bool { if is_param(t) { self.param(t).loose } else { matches!(self.kind(t), Some(Kind::Slice | Kind::Str)) || self.as_struct(t).is_some_and(|s| s.object || s.role == Role::Unsized || matches!(s.args[..], [of] if self.is_ref_cell(s.sym) && self.is_unsized(self.vars.find(of)))) } }
    #[inline]
    pub fn is_box(&self, sym: SymId) -> bool { sym == self.box_sym }
    #[inline]
    fn is_ref_cell(&self, sym: SymId) -> bool { sym == self.cell_sym }
    /// What is in a `RefCell`.
    pub fn in_cell(&self, t: Tv) -> Option<Tv> { self.as_struct(t).filter(|s| self.is_ref_cell(s.sym)).map(|s| self.vars.find(s.args[0])) }
    /// The `dyn` that decides what a table says for this type: this one, or that in a `RefCell`.
    pub fn object_in(&self, t: Tv) -> Option<Tv> { let to = self.in_cell(t).unwrap_or(t); self.is_object(to).then_some(to) }
    /// What a raw pointer leads to, and whether it is a `*mut`.
    pub fn raw_pointer(&self, t: Tv) -> Option<(Tv, bool)> {
        let s = self.as_struct(t)?;
        let mutable = match s.role { Role::RawConst => false, Role::RawMut => true, _ => return None };
        Some((self.vars.find(s.args[0]), mutable))
    }
    /// Is it a raw pointer, or does its name have one in it, as a list of them?
    pub fn has_pointer(&self, vars: &Vars, t: Tv, seen: &mut Vec<Tv>) -> bool {
        let t = vars.settle(t);
        if is_var(t) || t < STRUCT || seen.contains(&t) { return false }
        seen.push(t);
        if let Some(s) = self.as_struct(t) {
            return matches!(s.role, Role::RawConst | Role::RawMut | Role::NonNull) || s.args.iter().any(|a| self.has_pointer(vars, *a, seen));
        }
        self.get(t).is_some_and(|d| if d.kind.is_compound() { self.parts_of(d).iter().any(|p| self.has_pointer(vars, *p, seen)) } else { d.kind != Kind::String && self.has_pointer(vars, d.elem, seen) })
    }
    /// `*const elem`
    pub fn raw_const(&mut self, elem: Tv) -> Tv { crate::instance::std_item("RawConst").and_then(|(sym, _)| self.with(sym, vec![elem]).ok()).unwrap_or(ERR) }
    /// What a `Box` holds. That is the field `BOXED` of it, which is not in the `Box` itself, but at the
    /// address there. Everything else treats it as any other field.
    pub fn boxed(&self, t: Tv) -> Option<Tv> { self.as_struct(t).filter(|s| self.is_box(s.sym)).map(|s| self.vars.find(s.args[0])) }
    /// What such a `Box`, `Rc` or `Weak` leads to, and which of them it is.
    pub fn owner(&self, t: Tv) -> Option<(SymId, Tv)> {
        let s = self.as_struct(t).filter(|s| self.is_box(s.sym) || s.role == Role::Shared)?;
        Some((s.sym, self.vars.find(s.args[0])))
    }
    /// Is it text with an owner, or a reference to text? All of them consist of an address and the length at the end.
    pub fn holds_text(&self, t: Tv) -> bool { matches!(t, STRING | REF_STR) || self.owner(t).is_some_and(|o| o.1 == STR && !matches!(self.sigs.name(o.0), "Weak" | "ArcWeak")) }
    /// The number of the field with this name.
    pub fn field_named(&self, s: &Struct, name: &[u8]) -> Option<usize> {
        self.fields_of(s).iter().position(|f| f.name.as_bytes() == name && !self.is_private(f))
    }
    /// Can this field not be seen from here? The same type may be looked at from several modules.
    pub fn is_private(&self, f: &Field) -> bool { f.closed.is_some_and(|(of, open)| !self.sees_all(of) && !(open > 0 && self.sees_field(of, open))) }
    pub fn fields_of(&self, s: &Struct) -> &[Field<'s>] { self.needs(s); &self.fields[s.first as usize..(s.first + s.count) as usize] }

    /// What this is made of is asked for, so it should be known.
    #[inline(always)]
    fn needs(&self, s: &Struct) { if self.unmet && s.state == State::Later && self.chain == self.idle { miss() } }
    /// Complete the types in this one that are not, as something is done with a value of it.
    #[inline(always)]
    pub fn touch(&mut self, t: Tv) { if self.unmet && self.chain == self.idle { self.touch_all(t) } }
    /// The same for its fields, which are looked at one by one.
    #[inline(always)]
    pub fn touch_parts(&mut self, t: Tv) { if self.unmet && self.chain == self.idle { self.touch_fields(t) } }
    /// Ask something about what a value of type `t` is made of. Only if it is not complete, all in it is completed first:
    /// to do all of the function again would be more work.
    #[inline(always)]
    pub fn sure<T>(&mut self, t: Tv, f: impl Fn(&Self) -> T) -> T {
        if !self.unmet || self.chain != self.idle || was_missed() { return f(self) }
        let r = f(self);
        if !was_missed() { return r }
        MISSED.set(false);
        self.touch_deep(t, &mut vec![]);
        f(self)
    }
    #[cold]
    #[inline(never)]
    fn touch_deep(&mut self, t: Tv, seen: &mut Vec<Tv>) {
        let t = self.vars.find(t);
        if t < STRUCT || seen.contains(&t) { return }
        seen.push(t);
        self.touch_all(t);
        let parts = if let Some(s) = self.as_struct(t) { if s.object { return } s.args.iter().copied().chain(self.fields_of(s).iter().map(|f| f.ty)).collect() }
            else if let Some(d) = self.get(t) { if d.kind.is_compound() { self.parts_of(d).to_vec() } else if t < STR { vec![d.elem] } else { vec![] } } else { vec![] };
        for p in parts { self.touch_deep(p, seen) }
    }
    #[inline(never)]
    fn touch_fields(&mut self, t: Tv) {
        self.touch_all(t);
        let all: Vec<Tv> = self.as_struct(t).map_or(vec![], |s| self.fields_of(s).iter().map(|f| f.ty).collect());
        for t in all { self.touch_all(t) }
    }
    #[inline(never)]
    fn touch_all(&mut self, t: Tv) {
        let t = self.vars.find(t);
        if t < STRUCT { return }
        if let Some(s) = self.as_struct(t) {
            if s.closure.is_some() || s.object { return }
            let args = s.args.clone();
            if s.state == State::Later {
                let in_vec = std::mem::replace(&mut self.in_vec, 0);
                self.blocked |= self.declare_at((t - STRUCT) as usize).is_err();
                self.in_vec = in_vec;
            }
            for a in args { self.touch_all(a) }
        } else if let Some(d) = self.get(t) {
            if d.kind.is_compound() { for p in self.parts_of(d).to_vec() { self.touch_all(p) } } else if t < STR { self.touch_all(d.elem) }
        }
    }

    /// How many items `into_iter` gives: the length of an array, u64::MAX - 1 for one at most, u64::MAX if nobody knows.
    pub fn width_of(&self, t: Tv) -> u64 {
        match self.get(t) {
            Some(d) if matches!(d.kind, Kind::Ref | Kind::RefMut) => self.width_of(d.elem),
            Some(d) if matches!(d.kind, Kind::Option | Kind::Result) => u64::MAX - 1,
            Some(d) if d.kind == Kind::Array => d.len,
            _ => u64::MAX,
        }
    }
    /// Does this iterator give one item at most, by its type? Then it is known how many a `flat_map` of such ones gives at most.
    pub fn gives_one(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t) { return d.kind == Kind::RefMut && self.gives_one(vars, d.elem) }
        self.as_struct(t).filter(|s| is_std(s.sym)).is_some_and(|s| match self.sigs.name(s.sym) {
            "Once" | "OnceWith" | "Empty" | "OptionIter" | "OptionIterMut" | "OptionIntoIter" | "ResultIter" | "ResultIterMut" | "ResultIntoIter" => true,
            "ArrayIter" => self.number_of(vars.settle(s.args[1])).is_some_and(|n| n < 2),
            "Map" | "Filter" | "FilterMap" | "Copied" | "Cloned" => self.gives_one(vars, s.args[0]),
            _ => false,
        })
    }
    /// What Rust's library knows of its own iterators. That decides when `size_hint` is called and what `zip` runs,
    /// which programs can see. 1: `size_hint` is right, so there is room for all from the start. 2: `zip` takes the
    /// items by number, so it knows of the end of one before it takes from the other. 4: the program makes the items.
    /// Of any type, 8: it has no bytes in Rust. 16: `next` lets go of one inner iterator before it makes the next one,
    /// while `try_fold` and all that is made of it do so afterwards, and that can be seen; or how often they ask an
    /// iterator of the program for something. 32: the same for `try_rfold`. 64, for an iterator and its items: a `Vec`
    /// of these has the memory of the one that they come from in Rust, and then `next` is asked until there is no more,
    /// or, 128, as often as `size_hint` says. 128, for a `Zip`: `fold` does the latter.
    /// 256: it can change behind a `&`, so nobody may be given the address of a copy. 512: something happens when it goes
    /// away. The four bits after that: the number type that says which variant of an enum it is. 16384: the program can see
    /// when it goes away. 32768: the program says how its order is. 65536: Rust's library copies it instead of calling `clone`.
    /// 131072: the hasher that a map has if the program chooses none. 262144: it has no size of its own.
    /// 1048576, for an iterator and its items: they come from a list of which it is not known how much room it has in Rust.
    /// 524288, which `fused` tells: a `Fuse` of an iterator that stays at its end by itself.
    pub fn kind_of(&self, vars: &Vars, t: Tv) -> u64 {
        let t = vars.settle(t);
        // The bits from 1024 up encode the integer used by Discriminant::hash.
        // The low bit distinguishes unsigned representations for Debug.
        let repr = match self.as_struct(t).filter(|s| s.variants.is_some()).and_then(|s| self.sigs.signature(s.sym)) {
            Some(Sig::Struct(d)) => match d.numbers {
                Prim::Usize => 1, Prim::I8 => 2, Prim::U8 => 3, Prim::I16 => 4, Prim::U16 => 5,
                Prim::I32 => 6, Prim::U32 => 7, Prim::I64 => 8, Prim::U64 => 9, _ => 0,
            },
            _ => 0,
        };
        let place = if let [of, item] = self.parts(t, Kind::Tuple) { self.in_place(vars, *of, *item) } else { 0 };
        place | self.iterator_kind(t) | if self.is_weightless(vars, t) { 8 } else { 0 } | if self.is_counted(vars, t) { 128 } else { 0 } | if self.tells(vars, t, false) { 16 } else { 0 } | if self.tells(vars, t, true) { 32 } else { 0 } | if self.holds_cell(vars, t) { 256 } else { 0 }
            | if self.needs_drop(vars, t) { 512 } else { 0 } | repr << 10
            | if self.is_loud(vars, t) { 16384 } else { 0 } | if self.custom(vars, t, Known::Ord) { 32768 } else { 0 }
            | if self.is_trivial(vars, t) { 65536 } else { 0 } | if self.is_unsized(t) { 262144 } else { 0 }
            | if self.is_usual_hasher(t) { 131072 } else { 0 }
    }
    /// Is it the hasher of a map for which the program chose none?
    pub fn is_usual_hasher(&self, t: Tv) -> bool { self.as_struct(t).is_some_and(|s| is_std(s.sym) && self.sigs.name(s.sym) == "RandomState") }
    /// The arguments of `t`, a type of the library, if `this` is that type with its `n` parameters in their order, and nothing else.
    /// `slice`: or if it is that of the slice of a list `t`.
    pub fn args_as(&self, this: &Type, n: usize, t: Tv, slice: bool) -> Option<Vec<Tv>> {
        let first = |p: &Type| n == 1 && *p == Type::Param(0);
        match (this, self.get(t)) {
            (Type::Of(o), None) => {
                let s = self.as_struct(t).filter(|s| s.closure.is_none() && !s.object && s.args.len() == n && o.args.len() == n)?;
                (self.sigs.name(s.sym) == &*o.name && o.args.iter().enumerate().all(|(i, a)| *a == Type::Param(i as u8))).then(|| s.args.clone())
            }
            (Type::Option(p), Some(d)) if d.kind == Kind::Option && first(p) => Some(self.parts_of(d).to_vec()),
            (Type::Result(both), Some(d)) if d.kind == Kind::Result && n == 2 && both.0 == Type::Param(0) && both.1 == Type::Param(1) => Some(self.parts_of(d).to_vec()),
            (Type::Vec(p), Some(d)) if d.kind == Kind::Vec && first(p) => Some(vec![d.elem]),
            (Type::Slice(p), Some(d)) if (d.kind == Kind::Slice || slice && matches!(d.kind, Kind::Vec | Kind::Array)) && first(p) => Some(vec![d.elem]),
            _ => None,
        }
    }
    /// The answers to `special::LOUD` and what follows it.
    pub fn answer(&self, vars: &Vars, op: u8, t: Tv) -> bool {
        match op {
            special::LOUD => self.observable_drop(vars, t),
            special::UNWINDS => pon_ir::cleanup(),
            special::CAREFUL => [Known::Clone, Known::PartialEq, Known::PartialOrd, Known::Ord].iter().any(|k| self.custom(vars, t, *k))
                || self.any(vars, t, &|t| self.as_struct(t).is_some_and(|s| is_std(s.sym) && self.sigs.name(s.sym) == "RefCell")),
            _ => {
                let &[from, to] = self.parts(t, Kind::Tuple) else { return false };
                let Some(from) = self.collected_from(from) else { return false };
                let (from, to) = (self.layout(vars, vars.settle(from)), self.layout(vars, vars.settle(to)));
                from.size >= to.size && to.size > 0 && from.align >= to.align
            }
        }
    }
    /// Only what says that a value with a `drop` is still there takes room in it.
    pub fn is_weightless(&self, vars: &Vars, t: Tv) -> bool {
        if self.is_unsized(t) { return false }
        if self.layout(vars, t).size == 0 { return true }
        if let Some(s) = self.as_struct(t) { return !s.object && s.variants.is_none_or(|(from, to)| to - from < 2) && self.fields_of(s).iter().all(|f| self.is_weightless(vars, vars.settle(f.ty))) }
        self.get(t).is_some_and(|d| match d.kind { Kind::Array => self.is_weightless(vars, vars.settle(d.elem)), Kind::Tuple => self.parts_of(d).iter().all(|p| self.is_weightless(vars, vars.settle(*p))), _ => false })
    }
    /// Can the program see how the items are taken, from the front or from the `back`?
    fn tells(&self, vars: &Vars, t: Tv, back: bool) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t).filter(|d| d.kind == Kind::RefMut) { return self.tells(vars, d.elem, back) }
        let Some(s) = self.as_struct(t).filter(|s| crate::is_std(s.sym)) else { return false };
        match self.sigs.name(s.sym) {
            "FlatMap" | "Flatten" if self.is_loud(vars, t) => true,
            "Rev" => self.tells(vars, s.args[0], !back),
            // `fold` knows how many there are and does not ask the first one for an item that the second one has none for, or the second one for one more.
            "Zip" if !back && (self.makes(vars, s.args[0]) || self.lends(vars, s.args[0]) || self.passes_over(vars, s.args[1])) && self.iterator_kind(t) & 2 == 0 && self.is_counted(vars, t) => true,
            // Forwards `take` counts what it got or how often it asked, which is not the same if one goes on after its end.
            "Take" if !back && self.resumes(vars, s.args[0]) => true,
            // `next` lets go of what is left out together with one more, from its first to its last; `fold` takes that one alone. Only from behind that is another order.
            "Skip" if !back && self.reverses(vars, s.args[0]) && self.is_loud(vars, s.args[0]) => true,
            // Backwards they ask for the length, and `take` lets go of the rest.
            "Take" if back && self.is_loud(vars, s.args[0]) => true,
            "Enumerate" | "Take" | "Skip" | "StepBy" | "Peekable" if back && self.asks_program(vars, s.args[0]) => true,
            _ => s.args.iter().any(|a| self.tells(vars, *a, back)),
        }
    }
    fn reverses(&self, vars: &Vars, t: Tv) -> bool {
        self.as_struct(vars.settle(t)).filter(|s| crate::is_std(s.sym)).is_some_and(|s| self.sigs.name(s.sym) == "Rev" || s.args.iter().any(|a| self.reverses(vars, *a)))
    }
    /// Does code of the program run for the items of this iterator of the library?
    fn makes(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t).filter(|d| d.kind == Kind::RefMut) { return self.makes(vars, d.elem) }
        self.as_struct(t).filter(|s| crate::is_std(s.sym)).is_some_and(|s| matches!(self.sigs.name(s.sym), "Map" | "Cloned" | "RepeatWith" | "OnceWith" | "RepeatN" | "Repeat" | "FlatMap" | "Flatten") || s.args.iter().any(|a| self.makes(vars, *a)))
    }
    /// Does it take from an iterator behind `&mut`, of which the program still sees how far it is?
    fn lends(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        self.get(t).is_some_and(|d| d.kind == Kind::RefMut) || self.as_struct(t).filter(|s| crate::is_std(s.sym)).is_some_and(|s| s.args.iter().any(|a| self.lends(vars, *a)))
    }
    /// Can such code run for items that are left out, when it is asked for one that it does not have?
    fn passes_over(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        self.as_struct(t).filter(|s| crate::is_std(s.sym)).is_some_and(|s| matches!(self.sigs.name(s.sym), "Skip" | "StepBy") && self.makes(vars, t) || s.args.iter().any(|a| self.passes_over(vars, *a)))
    }
    fn in_place(&self, vars: &Vars, t: Tv, item: Tv) -> u64 {
        let (mut from, mut counted) = (vars.settle(t), true);
        loop {
            let Some(s) = self.as_struct(from).filter(|s| crate::is_std(s.sym)) else { return 0 };
            let name = self.sigs.name(s.sym);
            match name {
                "IntoIter" | "HeapIntoIter" => {
                    counted &= name == "IntoIter";
                    let here = [s.args[0], item].map(|t| { let l = self.layout(vars, t); (l.size, l.align as u64) });
                    let known = [s.args[0], item].map(|t| self.exact(vars, t).ok().map(|e| (e.size, e.align)));
                    // The first room of a list goes by the size of its elements, too: larger ones have less.
                    let unsure = if known[0].is_none_or(|k| (k.0 > 1024) != (here[0].0 > 1024)) { 1 << 20 } else { 0 };
                    let [has, gives] = [0, 1].map(|i| known[i].unwrap_or(here[i]));
                    let fits = has.1 == gives.1 && has.0 >= gives.0 && gives.0 > 0;
                    return unsure | if !fits { 0 } else if counted && self.has(vars, s.args[0], Known::Copy) { 128 } else { 64 };
                }
                "Zip" => counted &= self.by_number(vars, s.args[1]),
                "Map" | "Enumerate" | "Copied" | "Cloned" | "Skip" => {}
                "Filter" | "FilterMap" | "Inspect" | "Take" | "TakeWhile" | "SkipWhile" | "MapWhile" | "Scan" | "Shunt" => counted = false,
                _ => return 0,
            }
            from = vars.settle(s.args[0]);
        }
    }
    /// Has it a list of which `capacity` can be asked, behind no reference?
    pub fn shows_room(&self, vars: &Vars, t: Tv) -> bool { self.shows_room_in(vars, t, &mut vec![]) }
    fn shows_room_in(&self, vars: &Vars, t: Tv, seen: &mut Vec<Tv>) -> bool {
        let t = vars.settle(t);
        if t < STRUCT || seen.contains(&t) { return false }
        seen.push(t);
        let told = |t: Tv| self.layout(vars, t).size != 1;
        if let Some(s) = self.as_struct(t) {
            if !is_std(s.sym) { return self.fields_of(s).iter().any(|f| self.shows_room_in(vars, f.ty, seen)) }
            return matches!(self.sigs.name(s.sym), "VecDeque" | "BinaryHeap") && told(s.args[0]) || s.args.iter().any(|a| self.shows_room_in(vars, *a, seen))
        }
        let Some(d) = self.get(t) else { return false };
        match d.kind {
            Kind::Vec => told(d.elem) || self.shows_room_in(vars, d.elem, seen),
            Kind::Array => self.shows_room_in(vars, d.elem, seen),
            k => k.is_compound() && self.parts_of(d).iter().any(|p| self.shows_room_in(vars, *p, seen)),
        }
    }
    fn is_counted(&self, vars: &Vars, t: Tv) -> bool { self.as_struct(t).is_some_and(|s| crate::is_std(s.sym) && self.sigs.name(s.sym) == "Zip") && (self.iterator_kind(t) & 1 != 0 || self.by_number(vars, t)) }
    /// Can one iterate in place with it by number? That is more than bit 2 of `kind_of`: lists of what can be copied, too.
    fn by_number(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if self.iterator_kind(t) & 2 != 0 { return true }
        self.as_struct(t).filter(|s| crate::is_std(s.sym)).is_some_and(|s| match self.sigs.name(s.sym) {
            "IntoIter" | "ArrayIter" => self.has(vars, s.args[0], Known::Copy),
            "Zip" => s.args.iter().all(|a| self.by_number(vars, *a)),
            "Map" | "Enumerate" | "Copied" | "Cloned" | "Skip" | "Fuse" => self.by_number(vars, s.args[0]),
            _ => false,
        })
    }
    /// Does this iterator get its items from one of the program?
    fn asks_program(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t).filter(|d| d.kind == Kind::RefMut) { return self.asks_program(vars, d.elem) }
        let Some(s) = self.as_struct(t) else { return false };
        if s.object || !crate::is_std(s.sym) { return true }
        match self.sigs.name(s.sym) {
            "Zip" | "Chain" => s.args.iter().any(|a| self.asks_program(vars, *a)),
            "Map" | "Filter" | "FilterMap" | "Inspect" | "Enumerate" | "Rev" | "Take" | "Skip" | "StepBy" | "TakeWhile" | "SkipWhile" | "FlatMap" | "Flatten"
            | "Peekable" | "Fuse" | "Copied" | "Cloned" | "Cycle" | "Box" => self.asks_program(vars, s.args[0]),
            _ => false,
        }
    }
    /// Is this iterator of a kind that stays at its end, runs nothing there and says then that there are no more? Not all that do so are known here.
    pub fn ends_plainly(&self, vars: &Vars, t: Tv) -> bool {
        self.as_struct(vars.settle(t)).filter(|s| is_std(s.sym)).is_some_and(|s| match self.sigs.name(s.sym) {
            "Range" | "RangeInclusive" | "Iter" | "IterMut" | "IntoIter" | "ArrayIter" | "Chars" | "Bytes" | "Once" | "OptionIter" | "OptionIterMut" | "OptionIntoIter" => true,
            "Map" | "Filter" | "FilterMap" | "Inspect" | "Enumerate" | "Rev" | "Copied" | "Cloned" => self.ends_plainly(vars, s.args[0]),
            _ => false,
        })
    }
    /// Can there be more after `next` has given None once? Most iterators of the library stay at their end.
    fn resumes(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t).filter(|d| d.kind == Kind::RefMut) { return self.resumes(vars, d.elem) }
        let Some(s) = self.as_struct(t) else { return false };
        if s.object || !crate::is_std(s.sym) { return true }
        match self.sigs.name(s.sym) {
            "FromFn" | "MapWhile" | "Scan" => true,
            "Zip" | "Chain" => s.args.iter().any(|a| self.resumes(vars, *a)),
            "Map" | "Filter" | "FilterMap" | "Inspect" | "Enumerate" | "Rev" | "Take" | "TakeWhile" | "Skip" | "StepBy" | "SkipWhile" | "Peekable" | "Copied" | "Cloned" | "Cycle" | "Box" => self.resumes(vars, s.args[0]),
            _ => false,
        }
    }
    fn iterator_kind(&self, t: Tv) -> u64 {
        let Some(s) = self.as_struct(t).filter(|s| crate::is_std(s.sym)) else {
            return self.get(t).filter(|d| d.kind == Kind::RefMut).map_or(0, |d| self.iterator_kind(d.elem) & 1);
        };
        let of = |i: usize| self.iterator_kind(s.args[i]);
        match self.sigs.name(s.sym) {
            "Iter" | "IterMut" | "Windows" | "ArrayWindows" | "Chunks" | "ChunksMut" | "ChunksExact" | "ChunksExactMut" | "RChunks" | "RChunksMut" | "RChunksExact" | "RChunksExactMut"
            | "Bytes" | "DequeIter" | "DequeIterMut" | "ToUppercase" | "ToLowercase" => 3,
            "Range" => if matches!(s.args[0], CHAR | I128 | U128) { 1 } else { 3 },
            "Map" | "Cloned" => of(0) | 4,
            "Copied" | "Enumerate" | "Fuse" => of(0),
            "Skip" => if of(0) & 2 != 0 { of(0) } else { 0 },
            "StepBy" => (of(0) & 2) >> 1,
            "Zip" => of(0) & of(1) & 3 | (of(0) | of(1)) & 4,
            "Chain" => of(0) & of(1) & 1,
            "Rev" | "Take" | "Peekable" => of(0) & 1,
            "FlatMap" if self.width_of(s.args[1]) < u64::MAX - 1 => of(0) & 1,
            "Flatten" if let Some(i) = self.as_struct(s.args[0]) && matches!(self.sigs.name(i.sym), "Iter" | "IterMut" | "IntoIter" | "ArrayIter") && self.width_of(i.args[0]) < u64::MAX - 1 => 1,
            "RangeInclusive" | "RangeFrom" | "Once" | "OptionIter" | "OptionIterMut" | "OptionIntoIter" | "ResultIter" | "ResultIterMut" | "ResultIntoIter" | "OnceWith" | "RepeatN" | "Repeat" | "RepeatWith" | "Empty" | "IntoIter" | "ArrayIter" | "Drain"
            | "BoxedArrayIter" | "DequeIntoIter" | "BTreeIter" | "BTreeIterMut" | "BTreeIntoIter" | "BTreeKeys" | "BTreeValues" | "BTreeValuesMut" | "BTreeSetIter"
            | "BTreeSetIntoIter" | "BTreeIntoKeys" | "BTreeIntoValues" | "LinkedIter" | "LinkedIterMut" | "LinkedIntoIter" => 1,
            _ => 0,
        }
    }

    /// The type of the elements of the vector in whose memory Rust puts what this iterator gives, if it is one.
    pub fn collected_from(&self, t: Tv) -> Option<Tv> {
        let Some(s) = self.as_struct(t).filter(|s| crate::is_std(s.sym)) else {
            return self.get(t).filter(|d| d.kind == Kind::RefMut).and_then(|d| self.collected_from(d.elem));
        };
        match self.sigs.name(s.sym) {
            "IntoIter" => Some(s.args[0]),
            "Map" | "Filter" | "FilterMap" | "Enumerate" | "Inspect" | "Skip" | "SkipWhile" | "Take" | "TakeWhile" | "MapWhile" | "Scan" | "Zip" => self.collected_from(s.args[0]),
            // The first argument is the lifetime of what failed or the iterator.
            "Shunt" => s.args.iter().find_map(|a| self.collected_from(*a)),
            _ => None,
        }
    }

    /// Has it this trait? Lists take most of them over from their elements, and `&` from what it
    /// leads to. Open types count as numbers.
    pub fn has(&self, vars: &Vars, t: Tv, k: Known) -> bool {
        let (owners, behind) = (k != Known::Copy, !matches!(k, Known::Copy | Known::Clone));
        let mut t = vars.find(t);
        if k == Known::Default && self.get(t).is_some() { return self.is_default(vars, t) }
        if k == Known::Display {
            while self.is_ref(t) {
                if self.sigs.has_ref_impl(k, self.tests) && self.written(vars, t, k) { return true }
                t = self.get(t).map_or(t, |d| vars.find(d.elem));
            }
        }
        while let Some(d) = self.get(t) {
            match d.kind {
                Kind::Vec | Kind::Array | Kind::Slice | Kind::Tuple | Kind::Option | Kind::Result if k == Known::Display => return false,
                Kind::Vec if !owners => return false,
                Kind::Slice | Kind::Str if !behind => return false,
                Kind::Array | Kind::Vec | Kind::Slice => t = vars.find(d.elem),
                Kind::String => return owners,
                Kind::Fault => return owners && !matches!(k, Known::PartialOrd | Known::Ord | Known::Hash),
                Kind::Ref | Kind::RefMut if behind => {
                    if self.sigs.has_ref_impl(k, self.tests) && self.written(vars, t, k) { return true }
                    t = vars.find(d.elem);
                }
                Kind::Ref | Kind::RefStr | Kind::Str => return true,
                Kind::RefMut => return false,
                Kind::Tuple | Kind::Option | Kind::Result => { let parts = self.parts_of(d); return !self.is_many(parts) && parts.iter().all(|p| self.has(vars, *p, k)) }
            }
        }
        if let Some(s) = self.as_struct(t) {
            if s.closure.is_some() && !s.object {
                if self.is_enough(1) { return false }
                if s.known & k.bit() != 0 { return true }
                return matches!(k, Known::Clone | Known::Copy) && self.fields_of(s).iter().all(|f| self.has(vars, f.ty, k));
            }
            if s.special & k.bit() != 0 { return self.written(vars, t, k) }
            return s.known & k.bit() != 0 && !self.is_many(&s.args) && s.args.iter().enumerate().all(|(i, a)| s.needs[k as usize] >> i & 1 == 0 || self.has(vars, *a, k));
        }
        if is_param(t) { return self.param(t).known & k.bit() != 0 }
        !(k == Known::Display && t == UNIT || matches!(k, Known::Eq | Known::Ord | Known::Hash) && (is_float_ty(t) || is_var(t) && vars.state(t) == FLOAT))
    }
    /// Is there a type of which only its `impl` can say whether it has some trait?
    pub fn has_special(&self) -> bool { self.structs.iter().any(|s| s.special != 0 && !is_std(s.sym)) }
    pub fn param(&self, t: Tv) -> &Param { &self.params[(t - PARAM) as usize] }
    /// Is it copied when used?
    pub fn is_copy(&self, vars: &Vars, t: Tv) -> bool { t < PRIMS || self.has(vars, t, Known::Copy) }
    pub fn is_clone(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, Known::Clone) }
    pub fn is_eq(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, Known::PartialEq) }
    pub fn is_debug(&self, vars: &Vars, t: Tv) -> bool { self.has(vars, t, Known::Debug) }
    /// Can `{}` write it?
    /// Is there a value of it that `default()` gives?
    pub fn is_default(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.find(t);
        let Some(d) = self.get(t) else { return self.has(vars, t, Known::Default) };
        match d.kind {
            Kind::Vec | Kind::String | Kind::RefStr | Kind::Option => true,
            Kind::Array => d.len <= 32 && self.is_default(vars, d.elem),
            Kind::Tuple => !self.is_enough(1) && self.parts_of(d).iter().all(|p| self.is_default(vars, *p)),
            Kind::Ref | Kind::RefMut => matches!(self.kind(vars.find(d.elem)), Some(Kind::Slice | Kind::Str)),
            _ => false,
        }
    }
    /// Must something be freed when a value of this type goes away?
    pub fn owns(&self, vars: &Vars, t: Tv) -> bool {
        let mut t = vars.settle(t);
        while let Some(d) = self.get(t) {
            match d.kind {
                Kind::Vec | Kind::String => return true,
                Kind::Array if d.len > 0 => t = vars.settle(d.elem),
                _ => { let parts = self.parts_of(d); return self.is_many(parts) || parts.iter().any(|p| self.owns(vars, *p)) }
            }
        }
        self.as_struct(t).map_or_else(|| is_param(t) && !self.is_copy(vars, t), |s| !self.never_drops(s) && ({ self.needs(s); s.owns } || s.custom & Known::Drop.bit() != 0 || (s.closure.is_some() || !s.args.is_empty()) && { let all = self.fields_of(s); all.len() > 1 && self.is_enough(1) || all.iter().any(|f| self.owns(vars, f.ty)) }))
    }
    /// Matches `std::mem::needs_drop::<T>()`, including unsized slices and trait objects.
    pub fn needs_drop(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if let Some(d) = self.get(t) {
            return match d.kind {
                Kind::Slice => self.needs_drop(vars, d.elem),
                _ => self.owns(vars, t),
            };
        }
        if let Some(s) = self.as_struct(t) && (s.object || is_std(s.sym) && matches!(self.sigs.name(s.sym), "ArrayIter" | "BoxedArrayIter" | "Args" | "ArgsOs")) { return true }
        self.owns(vars, t)
    }

    /// Is there a type with an `impl Drop` of the program?
    pub fn has_droppers(&self) -> bool { self.droppers || self.unmet && self.sigs.has_droppers(self.tests) }
    /// Is there something in it, by value, that has an `impl Drop` in the program and is there in any case? Nothing in
    /// the value says then that it was moved away.
    pub fn is_silent(&self, vars: &Vars, t: Tv) -> bool {
        self.has_droppers() && self.is_mute(vars, t)
    }
    /// The number that says that nothing is in such a value any more, and the variant for that, if it is one: it owns
    /// nothing, or what it has can say so too. None if there is neither: all numbers are taken, or there is none.
    pub(crate) fn says_gone(&self, vars: &Vars, shape: &Shape) -> Option<(u64, Option<u32>)> {
        let parts = |w: u32| { let (first, count) = shape.ways[w as usize]; shape.parts[first as usize..(first + count) as usize].iter() };
        let as_way = |w: u32| Some((shape.number(w).unwrap_or(0), Some(w)));
        let says = |w: &u32| !parts(*w).any(|p| self.is_mute(vars, p.ty));
        if let Coding::One(way) = shape.coding { return if shape.parts.iter().any(|p| self.is_mute(vars, p.ty)) { None } else { as_way(way) } }
        let ways = 0..shape.ways.len() as u32;
        if let Some(w) = ways.clone().find(|w| !parts(*w).any(|p| self.owns(vars, p.ty))) { return as_way(w) }
        match shape.coding {
            Coding::Tag { gone: Some(n) } | Coding::Niche { gone: Some(n), .. } => Some((n, None)),
            Coding::Niche { data, .. } if says(&data) => as_way(data),
            _ => ways.into_iter().find(says).and_then(as_way),
        }
    }
    /// The same, whatever is known of the program so far.
    pub(crate) fn is_mute(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        // Of several variants one can say it, or a number that is none of them.
        let silent = |s: &Shape| self.says_gone(vars, s).is_none();
        if let Some(s) = self.as_struct(t) {
            if s.object || self.never_drops(s) { return false }
            if s.custom & Known::Drop.bit() != 0 { return !is_std(s.sym) }
            return !self.is_box(s.sym) && self.fields_of(s).iter().any(|f| self.is_mute(vars, f.ty)) && (s.variants.is_none() || silent(&self.shape_of(vars, s)));
        }
        self.get(t).is_some_and(|d| match d.kind {
            Kind::Array => d.len > 0 && self.is_mute(vars, d.elem),
            Kind::Tuple => self.parts_of(d).iter().any(|p| self.is_mute(vars, *p)),
            Kind::Result => self.parts_of(d).iter().any(|p| self.is_mute(vars, *p)) && self.compound_shape(vars, t, d).is_some_and(|s| silent(&s)),
            _ => false,
        })
    }
    /// If it gives the elements of a vector or array one after another, and these do not say whether they are still
    /// there: their type.
    pub fn taken_from(&self, vars: &Vars, t: Tv) -> Option<Tv> {
        if !self.has_droppers() { return None }
        let s = self.as_struct(t).filter(|s| is_std(s.sym) && matches!(self.sigs.name(s.sym), "IntoIter" | "ArrayIter"))?;
        Some(vars.settle(s.args[0])).filter(|t| self.is_silent(vars, *t))
    }

    /// Does what is in it stay when it goes away?
    pub fn never_drops(&self, s: &Struct) -> bool { s.role == Role::Keeper }
    /// Can it be seen when a value of this type goes away? There is a `drop` of the program in it, or there may be, or
    /// something of the library that others count or wait for.
    pub fn is_loud(&self, vars: &Vars, t: Tv) -> bool { (self.customs || self.unmet) && self.loud_in(vars, t, &mut vec![]) }
    /// During unwinding, other destructors can still observe shared counts,
    /// dynamic borrows, or effects of a buffered writer.
    pub fn observable_drop(&self, vars: &Vars, t: Tv) -> bool {
        self.loud_in(vars, t, &mut vec![])
    }
    fn loud_in(&self, vars: &Vars, t: Tv, seen: &mut Vec<Tv>) -> bool {
        let t = vars.settle(t);
        if t < STRUCT || seen.contains(&t) { return false }
        seen.push(t);
        if let Some(s) = self.as_struct(t) {
            if self.never_drops(s) { return false }
            if s.state == State::Later {
                let bits = self.sigs.leads_to(s.sym, self.tests);
                if bits & instance::OPEN != 0 { self.needs(s) }
                return bits & instance::LOUD != 0 || s.args.iter().any(|a| self.loud_in(vars, *a, seen));
            }
            return s.object || s.marked() || is_std(s.sym) && instance::is_loud_name(self.sigs.name(s.sym)) || s.args.iter().any(|a| self.loud_in(vars, *a, seen)) || self.fields_of(s).iter().any(|f| self.loud_in(vars, f.ty, seen));
        }
        let Some(d) = self.get(t).filter(|_| !self.is_ref(t)) else { return false };
        if d.kind.is_compound() { self.parts_of(d).iter().any(|p| self.loud_in(vars, *p, seen)) } else { self.loud_in(vars, d.elem, seen) }
    }

    /// Does what derives this trait, or implements it, need it of the argument `i`?
    pub fn needs_of(&self, s: &Struct, i: usize, k: Known) -> bool { s.needs[k as usize] >> i.min(31) & 1 != 0 }
    /// Does an `impl` say how a value of this type, or something in it, does this? Or may it, because something in it is not looked at?
    pub fn custom(&self, vars: &Vars, t: Tv, k: Known) -> bool { t >= STRUCT && (self.customs || self.unmet || self.sigs.has_ref_impl(k, self.tests)) && self.custom_in(vars, t, k, &mut vec![]) }
    /// Does an `impl` of the program say for a `dyn`, or something in a `Box`, how it does something?
    pub fn custom_object(&self) -> bool { self.unmet && self.sigs.written_for_some(self.tests) || self.customs && self.first_custom_object.is_some() }
    /// Or may one be only for some lifetimes?
    pub fn custom_for_some(&self) -> bool { self.unmet && self.sigs.written_for_some(self.tests) || self.customs && (self.first_custom_object.is_some() || self.first_special.is_some()) }
    fn note_custom(&mut self, i: usize) {
        let s = &self.structs[i];
        let mask = !Known::Drop.bit();
        if self.first_custom_object.is_none() && self.by_program(s, mask) { self.first_custom_object = Some(i) }
        if s.special & mask != 0 && !is_std(s.sym) { self.first_special.get_or_insert(i); }
    }
    /// The same for this one, and one of these traits.
    fn by_program(&self, s: &Struct, these: u16) -> bool {
        s.custom & these != 0 && (s.object || self.is_box(s.sym)) && self.sigs.written_by_program(s.sym, self.tests) & these != 0
    }
    fn custom_in(&self, vars: &Vars, t: Tv, k: Known, seen: &mut Vec<Tv>) -> bool {
        let t = vars.settle(t);
        if self.is_ref(t) && self.sigs.has_ref_impl(k, self.tests) && self.written(vars, t, k) { return true }
        if let Some(s) = self.as_struct(t) {
            if s.custom & k.bit() != 0 { return true }
            if k == Known::Clone && self.clone_copies(s) { return false }
            if seen.contains(&t) { return false }
            seen.push(t);
            if s.state == State::Later { return self.sigs.has_ref_impl(k, self.tests) || self.sigs.leads_to(s.sym, self.tests) & k.bit() as u32 != 0 || s.args.iter().any(|a| self.custom_in(vars, *a, k, seen)) }
            return self.fields_of(s).iter().any(|f| self.custom_in(vars, f.ty, k, seen));
        }
        match self.get(t) {
            Some(d) if d.kind.is_compound() => { let parts = self.parts_of(d); self.is_many(parts) || parts.iter().any(|p| self.custom_in(vars, *p, k, seen)) }
            Some(d) if d.elem >= PRIMS => !(k == Known::Clone && d.kind == Kind::Ref) && self.custom_in(vars, d.elem, k, seen),
            _ => false,
        }
    }

    fn clone_copies(&self, s: &Struct) -> bool { !is_std(s.sym) && matches!(self.sigs.signature(s.sym), Some(Sig::Struct(d)) if d.derives & crate::CLONE_COPIES != 0) }
    /// Is it surely enough to copy its bytes, where Rust's library may do so instead of calling `clone`?
    fn is_trivial(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if t < PRIMS { return true }
        if !self.is_copy(vars, t) { return false }
        if let Some(s) = self.as_struct(t) {
            if s.closure.is_some() { return self.fields_of(s).iter().all(|f| self.is_trivial(vars, f.ty)) }
            if !is_std(s.sym) { return self.clone_copies(s) }
            return s.args.is_empty() || !matches!(self.sigs.name(s.sym), "Wrapping" | "Saturating" | "Reverse" | "Discriminant" | "Poll");
        }
        match self.get(t) {
            Some(d) if d.kind == Kind::Result => false,
            Some(d) if d.kind.is_compound() => { let parts = self.parts_of(d); !self.is_many(parts) && parts.iter().all(|p| self.is_trivial(vars, *p)) }
            Some(d) if d.kind == Kind::Array => self.is_trivial(vars, d.elem),
            _ => true,
        }
    }

    /// Can a part of it change behind a `&`, because a `Cell` or `RefCell` is in it, not only what an address in it leads to?
    /// The type has been laid out, so all structs in it are known.
    pub fn holds_cell(&self, vars: &Vars, t: Tv) -> bool { self.has_cells && self.cell_in(vars, t, false, &mut vec![]) }
    /// The same, or could there be one because a type in it is not known yet?
    pub fn may_hold_cell(&self, vars: &Vars, t: Tv) -> bool { self.cell_in(vars, t, true, &mut vec![]) }
    fn cell_in(&self, vars: &Vars, t: Tv, open: bool, seen: &mut Vec<Tv>) -> bool {
        let t = vars.settle(t);
        if open && is_param(t) { return true }
        if let Some(s) = self.as_struct(t) {
            if instance::is_cell(s.sym, self.sigs) { return true }
            if self.is_box(s.sym) || seen.contains(&t) { return false }
            seen.push(t);
            return self.fields_of(s).iter().any(|f| self.cell_in(vars, f.ty, open, seen));
        }
        match self.get(t) {
            Some(d) if d.kind.is_compound() => { let parts = self.parts_of(d); self.is_many(parts) || parts.iter().any(|p| self.cell_in(vars, *p, open, seen)) }
            Some(d) if matches!(d.kind, Kind::Array | Kind::Slice) => self.cell_in(vars, d.elem, open, seen),
            _ => false,
        }
    }

    /// Has it only scalars that `==` compares, all of them always there, and no text or lists?
    pub fn is_flat(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if t >= STRUCT && self.is_enough(1) { return false }
        if let Some(s) = self.as_struct(t) { if self.is_box(s.sym) { return false } let s = self.shape_of(vars, s); return !s.varies() && !s.mark && s.parts.iter().all(|p| self.is_flat(vars, p.ty)) }
        let Some(d) = self.get(t) else { return !is_param(t) };
        match d.kind {
            Kind::Fault => true,
            Kind::Array => self.is_flat(vars, d.elem),
            _ => d.kind.is_compound() && !self.varies(vars, t) && self.parts_of(d).iter().all(|p| self.is_flat(vars, *p)),
        }
    }

    /// May some of its scalars be unset, because a variant does not have them?
    pub fn varies(&self, vars: &Vars, t: Tv) -> bool {
        let t = vars.settle(t);
        if t >= STRUCT && self.is_enough(1) { return false }
        if let Some(s) = self.as_struct(t) {
            if self.is_box(s.sym) { return false }
            let one = s.args.is_empty() && s.closure.is_none();
            if one && let Some(v) = s.varies.get() { return v }
            let v = s.variants.is_some() && self.shape_of(vars, s).varies() || self.fields_of(s).iter().any(|f| self.varies(vars, f.ty));
            // While something is being declared, what is in it may not be known yet, and nobody is told so.
            if one && s.is_done() && self.chain == 0 { s.varies.set(Some(v)) }
            return v;
        }
        let Some(d) = self.get(t) else { return false };
        match d.kind {
            Kind::Array => self.varies(vars, d.elem),
            Kind::Option | Kind::Result => self.layout(vars, t).scalars > 1,
            _ => self.parts_of(d).iter().any(|p| self.varies(vars, *p)),
        }
    }

    pub fn show(&self, vars: &Vars, t: Tv) -> String {
        let t = vars.find(t);
        if t < PRIMS { return prim_name(t).into() }
        if let Some((elem, mutable)) = self.raw_pointer(t) {
            return format!("*{} {}", if mutable { "mut" } else { "const" }, self.show(vars, elem));
        }
        if self.is_enough(16) { return "..".into() }
        if let Some(s) = self.as_struct(t) {
            if s.closure.is_some() && !s.args.is_empty() {
                let list: Vec<String> = self.parts(vars.find(s.args[0]), Kind::Tuple).iter().map(|p| self.show(vars, *p)).collect();
                let ret = vars.find(s.args[1]);
                let before = if s.object { format!("dyn {}", self.sigs.name(s.sym)) } else { "fn".into() };
                return format!("{before}({}){}{}", list.join(", "), if ret == UNIT { String::new() } else { format!(" -> {}", self.show(vars, ret)) }, marker_names(s.markers));
            }
            if s.closure.is_some() { return "closure".into() }
            let name = self.sigs.name(s.sym);
            // The program may have a type with the name of one of the library.
            let name = if !instance::is_std(s.sym) { name.into() } else if self.sigs.lookup(name).is_some_and(|f| f.0 != s.sym && !matches!(f.1, Sig::Use(_))) { crate::names::whole(name) } else { crate::names::shown(name) };
            if s.object {
                let sig = self.trait_sig(s.sym);
                let from = sig.map_or(0, |t| t.around.gen_.types.len() - 1);
                let name_of = |i: usize| sig.filter(|_| i >= from).and_then(|t| t.assoc.get(i - from)).map_or(String::new(), |a| format!("{} = ", a.name));
                let args: Vec<String> = s.args.iter().enumerate().map(|(i, a)| format!("{}{}", name_of(i), self.show(vars, *a))).collect();
                return format!("dyn {name}{}{}", if args.is_empty() { String::new() } else { format!("<{}>", args.join(", ")) }, marker_names(s.markers));
            }
            if s.args.is_empty() { return name.into() }
            // As in Rust, a map does not say that its hasher is the usual one.
            let usual = is_std(s.sym) && s.args.len() > 1 && s.args.last().is_some_and(|a| self.is_usual_hasher(vars.find(*a)));
            return format!("{name}<{}>", s.args[..s.args.len() - usual as usize].iter().map(|a| self.show(vars, *a)).collect::<Vec<_>>().join(", "));
        }
        if is_param(t) { return self.param(t).name.clone() }
        if let Some(n) = self.number_of(t) { return n.to_string() }
        if let Some(d) = self.get(t) {
            if d.kind.is_compound() {
                let parts: Vec<String> = self.parts_of(d).iter().map(|p| self.show(vars, *p)).collect();
                let one = if d.len == 1 && d.kind == Kind::Tuple { "," } else { "" };
                let parts = parts.join(", ");
                return match d.kind { Kind::Option => format!("Option<{parts}>"), Kind::Result => format!("Result<{parts}>"), _ => format!("({parts}{one})") };
            }
            let e = self.show(vars, d.elem);
            return match d.kind {
                Kind::Array if is_open(d.len) && !is_param(d.len as Tv) => format!("[{e}; _]"),
                Kind::Array => format!("[{e}; {}]", self.show(vars, self.len_type(d.len))),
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

    pub fn used(&mut self, sym: SymId) { if !instance::is_std(sym) { self.uses.add(sym); } }
    /// The same for all that something else uses.
    pub fn used_too(&mut self, all: &[SymId]) {
        if all.iter().any(|s| is_std(*s)) { for u in all { self.used(*u) } } else { self.uses.add_all(all) }
    }

    pub(crate) fn used_indirectly(&self, sym: SymId) {
        if !is_std(sym) { self.indirect_uses.borrow_mut().push(sym) }
    }

    pub fn indirectly_used(&self, is: impl FnMut(&SymId) -> bool) -> bool { self.indirect_uses.borrow().iter().any(is) }
    pub fn all_uses(&self) -> Vec<SymId> {
        let mut all = self.uses.clone();
        for a in self.indirect_uses.borrow().iter() { all.add(*a); }
        all.all
    }
    /// A path as it would be without `use`.
    pub fn real<'n>(&self, name: &'n str) -> std::borrow::Cow<'n, str> {
        if self.frame.std { return name.into() }
        self.sigs.real(name, |sym| self.used_indirectly(sym))
    }

    /// The modules, and the one that the text stands in.
    pub fn modules(&self) -> Option<(&'s crate::modules::Modules, u16)> { if self.frame.std { None } else { self.sigs.modules().map(|m| (m, self.home)) } }
    /// Can this item be named here by its own name alone?
    pub fn is_near(&self, name: &str) -> bool { self.modules().is_none_or(|(m, home)| crate::modules::SPACES.into_iter().any(|s| m.real(home, name, s) == name)) }
    /// Is this a function or constant of an `impl` that only another module can see?
    pub fn is_hidden(&self, sym: SymId) -> bool { self.modules().is_some_and(|(m, home)| m.hides(home, self.sigs.name(sym))) }
    /// Can all fields of this struct be seen here, even those without `pub`?
    pub fn sees_all(&self, sym: SymId) -> bool {
        if is_std(sym) { return self.frame.std }
        self.sigs.modules().is_none_or(|m| m.sees(self.home, m.home_of(self.sigs.name(sym))))
    }

    /// Can one of its fields be seen here that says so with `open`? See `FieldSig`.
    pub fn sees_field(&self, sym: SymId, open: u8) -> bool {
        if is_std(sym) || open == crate::OPEN { return open == crate::OPEN || self.frame.std }
        self.sigs.modules().is_none_or(|m| m.sees(self.home, m.further_out(m.home_of(self.sigs.name(sym)), open)))
    }

    /// Does a `use` of a file without modules bring in something of which `is` holds for the path?
    pub fn uses_of(&self, is: impl Fn(&str) -> bool) -> bool {
        let found = self.sigs.uses().find(|u| is(u.1));
        found.inspect(|u| self.used_indirectly(u.0)).is_some()
    }

    // -------------------------------------------- Written types

    /// `owner` is the type whose `impl` block the text stands in, or "". Types stand in each other and declarations too, so
    /// whatever needs much of the stack is apart from this and the others that lead to each other.
    pub fn resolve(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        match t {
            Type::Prim(p) => Ok(*p as Tv),
            Type::Named(_) | Type::Of(_) | Type::Param(_) | Type::Assoc(_) => {
                let t = self.any_size(t, owner, at)?;
                let is = self.vars.find(t);
                if is >= STRUCT && self.is_unsized(is) { return Err(self.no_fixed_size(is)) }
                Ok(t)
            }
            Type::String => Ok(STRING),
            Type::Fault(i) => Ok(FAULT + *i as Tv),
            Type::Ref(_, inner) if **inner == Type::Str => Ok(REF_STR),
            Type::Vec(e) => {
                self.in_vec += 1;
                let elem = self.resolve(e, owner, at);
                self.in_vec -= 1;
                Ok(self.def(Kind::Vec, elem?, 0))
            }
            Type::Array(a) => { let elem = self.resolve(&a.0, owner, at)?; self.array_of(elem, a, owner) }
            Type::Tuple(_) | Type::Option(_) | Type::Result(_) => self.resolve_parts(t, owner, at),
            Type::Ref(_, inner) | Type::RefMut(_, inner) => {
                // How a reference lies in memory does not depend on what it leads to.
                self.in_vec += 1;
                let to = self.any_size(inner, owner, at);
                self.in_vec -= 1;
                let to = to?;
                if let Type::Ref(..) = t { return Ok(self.def(Kind::Ref, to, 0)) }
                Ok(self.def(Kind::RefMut, to, 0))
            }
            _ => self.resolve_other(t, owner, at),
        }
    }
    #[cold]
    fn no_fixed_size(&self, t: Tv) -> Trouble { Report("unsized-value", format!("`{}` may have no fixed size, so it can only stand behind a reference here", self.show(&self.vars, t)), None) }
    #[cfg_attr(debug_assertions, inline(never))]
    fn array_of(&mut self, elem: Tv, a: &(Type, Len), owner: &str) -> Result<Tv, Trouble> {
        let len = match &a.1 { Len::Value(n) => closed_len(*n), other => { let t = self.numbered(other, USIZE, owner)?; self.length(t) } };
        let known = a.0.open() == 0;
        let t = self.def(Kind::Array, elem, len);
        if known && self.is_too_big(&self.vars, t) { return Err(Report("unsupported", TOO_BIG.into(), None)) }
        Ok(t)
    }
    #[cfg_attr(debug_assertions, inline(never))]
    fn resolve_parts(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        match t {
            Type::Tuple(parts) => {
                let mut list = Vec::with_capacity(parts.len());
                for p in parts {
                    let last = !list.is_empty() && list.len() + 1 == parts.len();
                    list.push(self.resolve(p, owner, at).map_err(|e| match e { Report("unsized-value", m, n) if last => Report("unsupported", m, n), e => e })?);
                }
                self.sized(Kind::Tuple, &list, t.open() == 0)
            }
            Type::Option(part) => { let part = self.resolve(part, owner, at)?; self.sized(Kind::Option, &[part], t.open() == 0) }
            Type::Result(both) => { let list = [self.resolve(&both.0, owner, at)?, self.resolve(&both.1, owner, at)?]; self.sized(Kind::Result, &list, t.open() == 0) }
            _ => Err(Trouble::Blocked),
        }
    }
    #[inline(never)]
    fn resolve_other(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        let unsupported = |m: &str| Err(Report("unsupported", m.into(), None));
        match t {
            Type::Closure(i) => Ok(self.closure_type(*i)),
            Type::Pointer(of) => {
                let all = self.signature_args(of, owner, At::Fn)?;
                Ok(self.pointer(all))
            }
            Type::Dyn(of) => Err(Report("unsized-value", format!("`dyn {0}` has no fixed size, so it can only stand behind a reference or in a `Box`, as in `&dyn {0}` or `Box<dyn {0}>`", crate::written::last(&of.0.name)), None)),
            Type::Number(_) => unsupported("a number stands here where a type is needed"),
            Type::Opaque(i) => {
                let (Some(of), env) = (self.frame.of, self.frame.env.clone()) else { return Err(Trouble::Blocked) };
                self.hidden(of, env, *i)
            }
            Type::Hidden(h) => {
                // The types of a call that was checked, so a `T: ?Sized` among them may be `str`.
                let env = h.1.iter().map(|t| if let Type::Number(n) = t { self.numbered(n, USIZE, owner) } else { self.any_size(t, owner, at) }).collect::<Result<_, _>>()?;
                self.hidden(h.0, env, h.2)
            }
            Type::Open => Ok(self.open.pop().unwrap_or(ERR)),
            Type::Str => unsupported("`str` is only supported behind a reference, as in `&str`, or as `String`"),
            Type::Slice(_) => unsupported("a slice is only supported behind a reference, as in `&[i32]`"),
            // The others are looked at in `resolve`.
            _ => Err(Trouble::Blocked),
        }
    }

    /// An argument for a type parameter, or for one that is a number of type `number`.
    pub fn argument(&mut self, t: &Type, number: Option<Prim>, owner: &str, at: At) -> Result<Tv, Trouble> {
        // A trait or type can be about something without a size.
        let Some(ty) = number else { return self.resolve(t, owner, at) };
        match t {
            Type::Number(n) => self.numbered(n, ty as Tv, owner),
            Type::Named(name) if let Some((sym, Sig::Const(_))) = self.look(name) => {
                let (is, n) = self.constant(sym)?;
                if is == ty as Tv { return Ok(self.number(n)) }
                Err(Report("type-mismatch", format!("`{name}` is of type `{}`, but the parameter is a `{}`", self.show(&self.vars, is), prim_name(ty as Tv)), None))
            }
            Type::Open => Ok(self.open.pop().unwrap_or(ERR)),
            _ => Err(Report("wrong-argument", format!("a type stands here where a number of type `{}` is needed", prim_name(ty as Tv)), None)),
        }
    }
    /// The same where it may have no size.
    pub fn loose_argument(&mut self, t: &Type, number: Option<Prim>, owner: &str, at: At) -> Result<Tv, Trouble> { if number.is_none() { self.any_size(t, owner, at) } else { self.argument(t, number, owner, at) } }
    fn numbered(&mut self, n: &Len, ty: Tv, owner: &str) -> Result<Tv, Trouble> {
        Ok(match n {
            Len::Value(n) => self.number(*n),
            Len::Param(i) => {
                let t = self.frame.env.get(*i as usize).copied().unwrap_or(ERR);
                if is_param(t) && let p = self.param(t) && let Some(is) = p.number_type && is as Tv != ty {
                    return Err(Report("type-mismatch", format!("`{}` is of type `{}`, but here a `{}` is needed", p.name, prim_name(is as Tv), prim_name(ty)), None));
                }
                t
            }
            Len::Open => self.open.pop().unwrap_or(ERR),
            Len::Text(s) => { let n = consts::length(self, s, ty, owner)?; self.number(n) }
        })
    }

    #[cold]
    fn miscounted(name: &str, [types, count, lives, given]: [usize; 4]) -> Trouble {
        if count != types {
            let m = if types == 0 { format!("`{name}` has no type parameters") } else { format!("`{name}` has {types} type parameter{}, but this gives {count}", if types == 1 { "" } else { "s" }) };
            return Report(if count < types { "missing-type" } else { "wrong-count" }, m, None);
        }
        let m = format!("`{name}` has {lives} lifetime parameter{}, but this gives {given}", if lives == 1 { "" } else { "s" });
        Report(if given == 0 { "missing-lifetime" } else { "wrong-count" }, m, None)
    }
    #[cold]
    fn loose_in(&self, sym: SymId, t: Tv) -> Trouble {
        let name = self.sigs.name(sym);
        if instance::is_std(sym) && matches!(name, "Cell" | "RefCell" | "Ref" | "RefMut" | "OnceCell" | "LazyCell") { return Report("unsupported", format!("`{name}` with something in it that has no fixed size is not supported; put that in a `Box`"), None) }
        self.no_size(t)
    }
    /// A declared type with the arguments that are written after its name.
    fn declared(&mut self, name: &str, of: Option<&Of>, at: At) -> Result<Tv, Trouble> {
        let (sym, sig) = self.type_named(name)?;
        let (lives, types) = match sig { Sig::Struct(StructSig { generics, .. }) | Sig::Alias(AliasSig { generics, .. }) => generics.as_ref().map_or((0, 0), |g| (g.lives.len(), g.types.len())), _ => (0, 0) };
        let (given, count) = of.map_or((0, 0), |o| (o.lives.len(), o.args.len()));
        let std_name = if instance::is_std(sym) { self.sigs.name(sym) } else { "" };
        let default_unit = count == 1 && types == 2 && std_name == "ControlFlow";
        let default_fn = count == 1 && types == 2 && matches!(std_name, "LazyCell" | "LazyLock");
        let default_hasher = count + 1 == types && matches!((std_name, count), ("HashMap", 2) | ("HashSet", 1));
        if (count != types && !default_unit && !default_fn && !default_hasher) || given != lives && !(given == 0 && at == At::Fn) {
            return Err(Self::miscounted(name, [types, count, lives, given]));
        }
        let mut args = Vec::with_capacity(types);
        // Where it is a parameter, it may stand behind a reference or in a list.
        self.in_vec += 1;
        let numbers = match sig { Sig::Struct(StructSig { generics: Some(g), .. }) | Sig::Alias(AliasSig { generics: Some(g), .. }) => &g.numbers[..], _ => &[] };
        for (i, a) in of.iter().flat_map(|o| &o.args).enumerate() { match self.loose_argument(a, numbers.iter().find(|n| n.0 as usize == i).map(|n| n.1), "", at) { Ok(t) => args.push(t), Err(e) => { self.in_vec -= 1; return Err(e) } } }
        if default_unit { args.push(UNIT) }
        if default_hasher && let Some((of, _)) = instance::std_item("RandomState") { let t = self.with(of, vec![])?; args.push(t) }
        if default_fn { let f = self.pointer(vec![UNIT, args[0], self.number(0)]); args.push(f); }
        self.in_vec -= 1;
        if let Some(t) = self.generics_of(sym).and_then(|g| self.too_loose(g, &args)) { return Err(self.loose_in(sym, t)) }
        // Only what has a table.
        if self.is_ref_cell(sym) && let [t] = args[..] && self.is_unsized(t) && !is_param(t) && !self.is_object(t) { return Err(self.loose_in(sym, t)) }
        self.with(sym, args)
    }
    /// The type that is declared as `sym`, with these arguments.
    pub fn with(&mut self, sym: SymId, args: Vec<Tv>) -> Result<Tv, Trouble> {
        if sym == instance::pointer_sym() { return Ok(self.pointer(args)) }
        if let Some(Sig::Trait(_)) = self.sigs.signature(sym) { return Ok(self.object_of(sym, args, 0)) }
        let Some(Sig::Alias(a)) = self.sigs.signature(sym) else { return self.structure(sym, args) };
        self.used(sym);
        if self.is_over() { return Err(Trouble::Blocked) }
        let idle = self.idle;
        // The name in a function declares nothing.
        if self.chain == idle { self.idle += 1 }
        self.chain += 1;
        if self.deep(self.chain) { (self.chain, self.idle) = (self.chain - 1, idle); return Err(if self.is_itself(sym) { Trouble::Cycle(sym) } else { self.goes_on(Over::Chain); Trouble::Blocked }) }
        let t = self.inside(sym, args, |tt| tt.resolve_unsized(&a.ty));
        (self.chain, self.idle) = (self.chain - 1, idle);
        match self.complete() { None => t, Some(why) => t.and(Err(why)) }
    }
    /// Does the alias stand for something with itself in it, without a declared type between? Then it has no meaning.
    #[cold]
    pub fn is_itself(&self, sym: SymId) -> bool {
        let (mut all, mut i, mut found) = (vec![sym], 0, false);
        while let Some(s) = all.get(i).copied() {
            i += 1;
            let Some(Sig::Alias(a)) = self.sigs.signature(s) else { continue };
            a.ty.walk(&mut |t| if let Type::Named(n) = t { found |= self.leads_to(n, sym, is_std(s), &mut all) } else if let Type::Of(o) = t { found |= self.leads_to(&o.name, sym, is_std(s), &mut all) });
            if found { return true }
            if i > 2 * MAX_CHAIN as usize { break }
        }
        false
    }
    pub fn is_alias(&self, sym: SymId) -> bool { matches!(self.sigs.signature(sym), Some(Sig::Alias(_))) }
    fn leads_to(&self, name: &str, sym: SymId, std: bool, all: &mut Vec<SymId>) -> bool {
        let Some((s, Sig::Alias(_))) = self.sigs.look(&if std { name.into() } else { self.real(name) }, std) else { return false };
        if s != sym && !all.contains(&s) { all.push(s) }
        s == sym
    }
    /// Resolve something in the declaration `sym`, whose parameters stand for these.
    pub fn inside<R>(&mut self, sym: SymId, env: Vec<Tv>, f: impl FnOnce(&mut Self) -> R) -> R {
        let frame = Frame { env, std: is_std(sym), bounds: self.bounds_of(sym), of: Some(sym) };
        let outer = std::mem::replace(&mut self.frame, frame);
        let r = f(self);
        self.frame = outer;
        r
    }

    /// What a declaration leaves open.
    pub fn generics_of(&self, sym: SymId) -> Option<&'s Generics> {
        match self.sigs.signature(sym)? {
            Sig::Fn(FnSig { generics, .. }) | Sig::Struct(StructSig { generics, .. }) | Sig::Alias(AliasSig { generics, .. }) => generics.as_deref(),
            Sig::Trait(t) => Some(&t.around.gen_),
            Sig::Impl(i) => Some(&i.around.gen_),
            Sig::Const(_) | Sig::Use(_) | Sig::Modules(_) => None,
        }
    }
    pub fn bounds_of(&self, sym: SymId) -> &'s [Bound] { self.generics_of(sym).map_or(&[], |g| &g.bounds) }

    /// The lifetimes in a written type, in the order of `slots`. Those that are not written are
    /// `ANON`.
    pub fn lifetimes(&self, t: &Type, out: &mut Vec<Lt>) {
        match t {
            Type::Ref(l, t) | Type::RefMut(l, t) => { out.push(*l); self.lifetimes(t, out) }
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.lifetimes(t, out),
            Type::Array(a) => self.lifetimes(&a.0, out),
            Type::Tuple(parts) => for p in parts { self.lifetimes(p, out) },
            // Those that it declares itself are nobody else's.
            Type::Pointer(_) => out.extend(t.lifetimes()),
            Type::Dyn(of) if of.0.is_call() => out.extend(t.lifetimes()),
            Type::Dyn(of) => { if of.1 != LINK { out.push(of.1) } out.extend(self.lives_of_trait(&of.0)); for p in of.0.parts() { self.lifetimes(p, out) } }
            Type::Result(both) => { self.lifetimes(&both.0, out); self.lifetimes(&both.1, out) }
            Type::Named(name) => out.extend((0..self.lives_of(name)).map(|_| ANON)),
            Type::Of(of) => {
                if of.lives.is_empty() { out.extend((0..self.lives_of(&of.name)).map(|_| ANON)) } else { out.extend(&of.lives) }
                for a in &of.args { self.lifetimes(a, out) }
            }
            Type::Assoc(a) => {
                self.lifetimes(&a.0, out);
                let Some(of) = &a.1 else { return };
                if of.lives.is_empty() && let Some((_, Sig::Trait(t))) = self.look(&of.name) { out.extend(t.around.gen_.lives.iter().map(|_| ANON)) } else { out.extend(&of.lives) }
                for a in &of.args { self.lifetimes(a, out) }
            }
            _ => {}
        }
    }
    /// Does a type that is written in a body name lifetimes, or an alias that does, or demand something of a type parameter?
    pub fn says(&self, t: &Type) -> bool { t.lifetimes().iter().any(|l| *l != ANON) || self.names_static(t, 8) || !self.params.is_empty() && self.demands_ever(t) }
    fn names_static(&self, t: &Type, depth: u32) -> bool {
        let mut any = t.has_static();
        let alias = |name: &str| matches!(self.look(name), Some((_, Sig::Alias(a))) if self.names_static(&a.ty, depth - 1));
        t.walk(&mut |t| any |= depth > 0 && !any && match t {
            Type::Named(name) => alias(name),
            Type::Of(of) => alias(&of.name),
            // Only the `impl` says it.
            Type::Assoc(_) => true,
            _ => false,
        });
        any
    }
    /// How many lifetimes the declaration of a type has as parameters.
    pub fn lives_of(&self, name: &str) -> usize {
        match self.look(name) { Some((_, Sig::Struct(StructSig { generics: Some(g), .. }) | Sig::Alias(AliasSig { generics: Some(g), .. }))) => g.lives.len(), _ => 0 }
    }
    /// The same, also of a trait, whose lifetimes a `dyn` may leave out.
    fn may_leave_out(&self, name: &str) -> usize {
        match self.look(name) { Some((_, Sig::Trait(t))) => t.around.gen_.lives.len(), _ => self.lives_of(name) }
    }
    /// The lifetimes that a `dyn` gives its trait, which are `ANON` if they are not written.
    pub fn lives_of_trait(&self, of: &crate::TraitRef) -> Vec<Lt> { if of.lives.is_empty() { vec![ANON; self.leaves_out(of).unwrap_or(0)] } else { of.lives.clone() } }
    /// What it leaves out: the lifetimes of a trait, as in `<S as Tr>::A`, and if `names` also those of a declared type. What
    /// `Fn(..)` and the like take and give has rules of its own.
    pub fn leaves(&self, t: &Type, names: bool) -> Option<Trouble> { self.leaves_in(t, names, false) }
    /// `anon`: also those that are written as `'_`, which say nothing in the result of a function.
    fn leaves_in(&self, t: &Type, names: bool, anon: bool) -> Option<Trouble> {
        let mut out = None;
        t.walk_if(&mut |t| {
            if out.is_some() { return false }
            out = match t {
                Type::Prim(_) | Type::Param(_) => None,
                Type::Assoc(a) => a.1.as_ref().and_then(|of| self.unsaid(of, anon)),
                Type::Named(name) if names => Some(self.lives_of(name)).filter(|n| *n > 0).map(|n| Self::miscounted(name, [0, 0, n, 0])),
                Type::Of(of) if names && of.lives.is_empty() => Some(self.lives_of(&of.name)).filter(|n| *n > 0).map(|n| Self::miscounted(&of.name, [0, 0, n, 0])),
                Type::Pointer(_) => return false,
                Type::Dyn(of) if of.0.is_call() => return false,
                Type::Dyn(of) if names => self.unsaid(&of.0, anon),
                _ => None,
            };
            true
        });
        out
    }
    /// The same for the result of a function, where one can be that of a parameter.
    pub fn result_leaves(&self, f: &FnSig) -> Option<Trouble> {
        let hidden = || f.generics.iter().flat_map(|g| g.opaque.iter().flatten()).filter(|of| !of.is_call());
        let out = hidden().find_map(|of| self.unsaid(of, true)).or_else(|| hidden().flat_map(|of| of.parts()).chain([&f.ret]).find_map(|t| self.leaves_in(t, false, true)))?;
        self.elided(f).is_err().then_some(out)
    }
    fn unsaid(&self, of: &crate::TraitRef, anon: bool) -> Option<Trouble> {
        let n = if anon { of.lives.iter().filter(|l| **l == ANON).count() } else { 0 };
        Some(crate::traits::unwritten(of, if n > 0 { n } else { self.leaves_out(of)? }))
    }
    /// Where the lifetimes come from that the result of a function leaves out: a parameter, and
    /// the lifetime there. Or else how many there are to choose from.
    pub fn elided(&self, f: &FnSig) -> Result<(usize, Lt), usize> {
        if f.has_self && let Type::Ref(l, _) | Type::RefMut(l, _) = f.params[0] { return Ok((0, l)) }
        let (mut found, mut count) = ((0, ANON), 0);
        for (i, p) in f.params.iter().enumerate() {
            let mut all = vec![];
            self.lifetimes(p, &mut all);
            if i == 0 && f.typed { continue }
            p.only_said(&mut all);
            // Only what is written counts, and nobody sees those in `Self`.
            if !all.is_empty() && f.generics.as_ref().and_then(|g| g.around.as_ref()).is_some_and(|a| a.this == *p) {
                if i == 0 && f.has_self { continue }
                return Err(0);
            }
            let n = crate::written::sources(&all);
            if n > 0 { found = (i, all[0]) }
            count += n;
        }
        if count == 1 { Ok(found) } else { Err(count) }
    }
    /// The parameters that references may be kept to after a call, in its result or in what
    /// another parameter leads to, as bits.
    pub fn kept_by(&mut self, f: &FnSig) -> u8 {
        if f.is_plain() { return 0 }
        let mut all = vec![];
        self.lifetimes(&f.ret, &mut all);
        // Types that a parameter stands for may have any.
        if f.generics.as_ref().is_some_and(|g| !g.types.is_empty()) { return u8::MAX }
        // An associated type does not show whether it has any.
        let mut parts = vec![];
        for t in f.params.iter().chain([&f.ret]) { t.walk(&mut |t| if let Type::Assoc(_) = t { parts.push(t.clone()) }) }
        if parts.iter().any(|t| self.resolve_unsized(t).map_or(true, |t| self.holds(&self.vars, t))) { return u8::MAX }
        let gives = !all.is_empty();
        let (mut bits, mut takes) = (0, false);
        for (i, p) in f.params.iter().enumerate() {
            all.clear();
            self.lifetimes(p, &mut all);
            if !all.is_empty() { bits |= 1 << i }
            takes |= all.len() > 1;
        }
        if gives || takes && f.generics.is_some() { bits } else { 0 }
    }

    /// `known`: no part of it is left open, so it has a size.
    fn sized(&mut self, kind: Kind, parts: &[Tv], known: bool) -> Result<Tv, Trouble> {
        let t = self.compound(kind, parts);
        if known { self.touch(t) }
        if known && self.is_too_big(&self.vars, t) { return Err(Report("unsupported", TOO_BIG.into(), None)) }
        Ok(t)
    }

    /// A type in the header of the function being lowered, which reports what is
    /// wrong with it.
    pub fn in_header(&mut self, t: &Type, owner: &str, at: (u32, u32), src: &[u8], diags: &mut Vec<Diag>) -> Tv {
        if let Type::Prim(p) = t { return *p as Tv }
        self.resolve(t, owner, At::Fn).unwrap_or_else(|e| { self.report(e, at, src, diags); ERR })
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
            // An alias that stands for itself says so where it is declared.
            Trouble::Cycle(sym) => { self.blocked = true; if !self.is_alias(sym) { self.cycle = Some(sym) } }
            Trouble::Blocked if self.huge && diags.is_empty() => { self.blocked = true; diags.push(diag("unsupported", at.0, at.1, TOO_BIG.into())) }
            Trouble::Blocked => self.blocked = true,
        }
    }

    /// What a name in a written type stands for.
    pub fn look(&self, name: &str) -> Option<(SymId, &'s Sig)> { self.sigs.look(&self.real(name), self.frame.std) }
    /// What an alias is another name of in the end. None if there is no end.
    pub fn behind(&self, mut of: (SymId, &'s Sig)) -> Option<(SymId, &'s Sig)> {
        for _ in 0..=MAX_CHAIN { let Sig::Alias(a) = of.1 else { return Some(of) }; of = self.look(crate::modules::name_in(&a.ty)?)? }
        None
    }
    /// The declaration of a type.
    fn type_named(&self, name: &str) -> Result<(SymId, &'s Sig), Trouble> {
        match self.look(name) {
            Some((sym, sig @ (Sig::Struct(_) | Sig::Alias(_)))) => Ok((sym, sig)),
            Some((_, sig)) => {
                let what = match sig { Sig::Fn(_) => "a function", Sig::Trait(_) => "a trait", _ => "a constant" };
                Err(Report("unknown-type", format!("`{name}` is {what}, not a type"), None))
            }
            None if !self.frame.std && name != "Result" && let Some(path) = crate::names::item_of(name) => {
                Err(Report("unknown-type", format!("`{name}` is in the library; write `use {path};` at the beginning of the file, or the whole path here"), Some((name.into(), path))))
            }
            None if !self.frame.std && name != "string" && let Some(path) = crate::names::module_of(name) => {
                Err(Report("unknown-type", format!("`{name}` is a module of the library; write `use {path};` at the beginning of the file, or the whole path here"), Some((name.into(), path.into()))))
            }
            None if name == "Result" => Err(Report("missing-type", "`Result` needs the types of its value and its error, as in `Result<i32, String>`".into(), None)),
            None if let Some(m) = crate::rust_names::lacking(&self.real(name)) => Err(Report("unsupported", m.into(), None)),
            None => {
                let near = suggest(name.as_bytes(), self.sigs.names(|s| matches!(s, Sig::Struct(_) | Sig::Alias(_))));
                let near = near.or_else(|| if name == "string" { Some("String".into()) } else { None });
                Err(Report("unknown-type", format!("there is no type `{name}`"), near.map(|n| (name.to_string(), n))))
            }
        }
    }
    /// A declared type by name, whose arguments are left open.
    pub fn named(&mut self, name: &str) -> Result<Tv, Trouble> {
        if let Some(p) = crate::item::prim(name.as_bytes()) { return Ok(p as Tv) }
        let real = self.real(name);
        let name = if real.contains("::") { name } else { &*real };
        let kind = match name { "String" => return Ok(STRING), "str" => return Ok(STR), "Vec" => Kind::Vec, "Option" => Kind::Option, "Result" => Kind::Result, _ => Kind::Str };
        if kind == Kind::Vec { let e = self.new_var(); return Ok(self.def(kind, e, 0)) }
        if kind != Kind::Str {
            let parts: Vec<Tv> = (0..if kind == Kind::Option { 1 } else { 2 }).map(|_| self.new_var()).collect();
            return Ok(self.compound(kind, &parts));
        }
        let (sym, sig) = self.type_named(name)?;
        let count = match sig { Sig::Struct(StructSig { generics: Some(g), .. }) | Sig::Alias(AliasSig { generics: Some(g), .. }) => g.types.len(), _ => 0 };
        let args = (0..count).map(|_| self.new_var()).collect();
        self.with(sym, args)
    }
    pub fn new_var(&mut self) -> Tv {
        self.vars.0.push(Cell::new(ANY));
        VAR + self.vars.0.len() as u32 - 1
    }

    /// `Fn(A) -> B` with the lifetimes that the names of declared types leave out: in a parameter each is a
    /// new one for each call, and in the result it is the only one of those.
    pub fn filled<'t>(&self, of: &'t crate::TraitRef) -> Result<Cow<'t, crate::TraitRef>, Trouble> {
        let mut all = vec![];
        for p in &of.args { self.lifetimes(p, &mut all) }
        // How many a parameter has is counted for each one, also if they are the same: `fn(&'a A, &'a B) -> &C` says too little.
        let from = |of: &crate::TraitRef| {
            let (mut count, mut one) = (0, ANON);
            for p in match &of.args[..] { [Type::Tuple(all)] => &all[..], all => all } {
                let mut all = vec![];
                self.lifetimes(p, &mut all);
                p.only_said(&mut all);
                let n = crate::written::sources(&all);
                if n > 0 { one = all[0] }
                count += n;
            }
            (count, one)
        };
        if from(of).0 != 1 && let Some(t) = of.assoc.iter().find_map(|a| self.leaves_in(&a.1, false, true)) { return Err(t) }
        for a in &of.assoc { self.lifetimes(&a.1, &mut all) }
        // One that is new for each call must be certain by what is given: not only in what an associated type follows from.
        let certain = |of: &crate::TraitRef| {
            let (mut given, mut types, mut own) = (vec![], vec![], vec![]);
            for a in &of.assoc { self.lifetimes(&a.1, &mut own) }
            own.retain(|l| *l >= crate::written::BOUND);
            if !own.is_empty() { for p in &of.args { crate::instance::components(self.sigs, self.frame.std, p, &mut given, &mut types) } }
            if own.iter().all(|l| given.contains(l)) { Ok(()) } else { Err(Report("unknown-lifetime", "a lifetime in the result that is new for each call must be in one of the parameters, and not only in what an associated type follows from; if this lasts for ever, write `'static`".into(), None)) }
        };
        if !all.contains(&ANON) { certain(of)?; return Ok(Cow::Borrowed(of)) }
        let mut of = of.clone();
        let mut next = Lt::MAX;
        let count = |name: &str| self.may_leave_out(name);
        for a in &mut of.args { each_life(a, &count, &mut |l| if *l == ANON { *l = next; next = next.saturating_sub(1) }) }
        let (sources, one) = from(&of);
        let mut missing = false;
        for a in &mut of.assoc { each_life(&mut a.1, &count, &mut |l| if *l == ANON { if sources == 1 { *l = one } else { missing = true } }) }
        if missing { return Err(Report("missing-lifetime", format!("the result of `{0}(..)` has a lifetime, and nothing says which one; name it, as in `for<'a> {0}(&'a str, &str) -> &'a str`", of.name), None)) }
        certain(&of)?;
        Ok(Cow::Owned(of))
    }
    /// The lifetimes that are new ones for each call of `fn(A) -> B`, as a number: for each slot of the
    /// parameters and the result 4 bits, which are 0 or say which one it is, by the order in which they come.
    pub fn new_lives(&self, of: &crate::TraitRef) -> Result<u64, Trouble> {
        // Copies are not checked again, and there every type stands for all of these.
        if self.in_copy { return Ok(0) }
        let of = self.filled(of)?;
        let mut all = vec![];
        // Those of a type that a parameter stands for do not change.
        let types: Vec<Vec<Lt>> = self.frame.env.iter().map(|t| vec![crate::written::STATIC; self.slots(&self.vars, *t)]).collect();
        let mut clear = of.args.iter().fold(true, |c, p| self.lives_in(p, &types, &mut all) && c);
        clear &= of.assoc.iter().fold(true, |c, a| self.lives_in(&a.1, &types, &mut all) && c);
        Self::bound_lives(&all, clear)
    }
    /// The same for the lifetime of each slot. `clear`: all of them could be told.
    fn bound_lives(all: &[Lt], clear: bool) -> Result<u64, Trouble> {
        let mut met: Vec<Lt> = vec![];
        let mut bits = 0;
        for (i, l) in all.iter().enumerate().filter(|l| *l.1 >= crate::written::BOUND) {
            let n = met.iter().position(|m| m == l).unwrap_or_else(|| { met.push(*l); met.len() - 1 });
            if !clear || i > 14 || n > 14 { return Err(Report("unsupported", "the lifetimes in this function pointer are too involved".into(), None)) }
            bits |= (n as u64 + 1) << (4 * i);
        }
        Ok(bits)
    }
    /// The same for a function or closure whose type nothing says, of which it is a value: what its declaration binds.
    /// `made`: what the body of a function's name calls, if that depends on types.
    pub fn own_lives(&mut self, p: &Parser, i: &crate::check::Inner, made: Option<(SymId, Vec<Tv>)>) -> Result<u64, Trouble> {
        if self.in_copy { return Ok(0) }
        let count = |tt: &Self, t: Tv| tt.slots(&tt.vars, t);
        let Some((params, ret)) = self.called_as(i.ty) else { return Ok(0) };
        let params = self.parts(self.vars.settle(params), Kind::Tuple).to_vec();
        let mut next = Lt::MAX;
        let mut fresh = || { next -= 1; next + 1 };
        let n = p.nodes[i.body as usize];
        if !i.named || n.kind == K::Method && n.op < crate::builtin::BY_VALUE {
            let types: Vec<Vec<Lt>> = self.frame.env.iter().map(|t| vec![STATIC; count(self, *t)]).collect();
            let (mut all, mut clear) = (vec![], true);
            for (q, t) in params.iter().enumerate() {
                let (at, from, here) = (i.params as usize + q * crate::parse::CLOSED_PARAM, all.len(), count(self, *t));
                if i.named {
                    // What a built-in method borrows can be any reference to its type.
                    let m = &crate::builtin::METHODS[n.op as usize];
                    use crate::builtin::{Arg, Takes};
                    let by_ref = if q == 0 { m.takes != Takes::Value } else { m.args.get(q - 1).is_some_and(|a| matches!(a, Arg::ElemRef | Arg::Text | Arg::Slice | Arg::Vec)) };
                    if by_ref && here > 0 { all.push(fresh()) }
                } else if p.extra[at + 3] == crate::parse::BIG_TY as u32 {
                    let mut t = p.types[p.extra[at + 4] as usize].0.clone();
                    each_life(&mut t, &|name| self.may_leave_out(name), &mut |l| *l = if *l == ANON { fresh() } else { STATIC });
                    clear &= self.lives_in(&t, &types, &mut all) && all.len() == from + here;
                }
                all.resize(from + here, STATIC);
            }
            if i.named {
                // It gives a value, or a part of what is borrowed.
                use crate::builtin::{Gives as G, Takes};
                let m = &crate::builtin::METHODS[n.op as usize];
                let part = matches!(m.gives, G::Text | G::Slice | G::Bytes | G::ElemMut | G::SomePart | G::SomePartMut | G::SomeText);
                if part && m.takes != Takes::Value && !all.is_empty() { let from = all.len(); all.push(all[0]); all.resize(from + count(self, ret), STATIC) } else { clear &= count(self, ret) == 0 }
            }
            return Self::bound_lives(&all, clear);
        }
        // Those of a variant or a tuple struct are of its type.
        if n.kind != K::Call { return Ok(0) }
        let (sym, env) = self.of_trait(made.unwrap_or((SymId(n.a), vec![])));
        let Some(f) = self.sigs.function(sym) else { return Ok(0) };
        // What an associated type is does not depend on the call.
        let mut whole = f.params.clone();
        whole.push(f.ret.clone());
        let env = self.inside(sym, env, |tt| { for t in &mut whole { tt.without_assoc(t) } std::mem::take(&mut tt.frame.env) });
        let gives = whole.pop().unwrap_or_default();
        let mut written = vec![];
        for p in &f.params { self.lifetimes(p, &mut written) }
        let settled = |l: Lt| f.ret.lifetimes().contains(&l) && !f.params.iter().any(|t| t.lifetimes_in(false).contains(&l));
        let late = |l: Lt| if !(FIRST..crate::written::BOUND).contains(&l) { l } else if settled(l) || f.generics.as_ref().is_some_and(|g| g.is_early((l - FIRST) as usize)) || !written.contains(&l) { STATIC } else { crate::written::BOUND + (l - FIRST) };
        let this = f.generics.as_ref().and_then(|g| g.around.as_ref()).map(|a| &a.this);
        let (mut all, mut first) = (whole, vec![STATIC; f.params.len()]);
        for (p, first) in all.iter_mut().zip(&mut first) {
            let mut name = |l: &mut Lt| if *l == ANON { *l = fresh(); if *first == STATIC { *first = *l } } else { *l = late(*l) };
            // Nobody sees those that are left out in `Self`.
            let own = if let Type::Ref(l, t) | Type::RefMut(l, t) = &mut *p && Some(&**t) == this { name(l); Some(&mut **t) } else if Some(&*p) == this { Some(&mut *p) } else { None };
            match own {
                Some(t) => each_life(t, &|name| self.may_leave_out(name), &mut |l| *l = if *l == ANON { STATIC } else { late(*l) }),
                None => each_life(p, &|name| self.may_leave_out(name), &mut name),
            }
        }
        let link = match self.elided(f) { Ok((i, ANON)) => first[i], Ok((_, l)) => late(l), Err(_) => STATIC };
        let mut gives = gives;
        each_life(&mut gives, &|name| self.may_leave_out(name), &mut |l| *l = if *l == ANON { link } else { late(*l) });
        let of = crate::TraitRef { name: "Fn".into(), lives: vec![], args: vec![Type::Tuple(all.into())], assoc: vec![("Output".into(), gives)] };
        self.inside(sym, env, |tt| tt.new_lives(&of))
    }
    /// Associated types without a lifetime become further parameters.
    fn without_assoc(&mut self, t: &mut Type) {
        match t {
            Type::Ref(_, t) | Type::RefMut(_, t) | Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.without_assoc(t),
            Type::Array(a) => self.without_assoc(&mut a.0),
            Type::Tuple(parts) => for p in parts { self.without_assoc(p) },
            Type::Result(both) => { self.without_assoc(&mut both.0); self.without_assoc(&mut both.1) }
            Type::Of(of) => for p in &mut of.args { self.without_assoc(p) },
            Type::Assoc(_) if t.lifetimes().is_empty() && self.frame.env.len() < 255 => if let Ok(is) = self.resolve_unsized(t) {
                self.frame.env.push(is);
                *t = Type::Param(self.frame.env.len() as u8 - 1);
            },
            _ => {}
        }
    }
    /// If a function stands in the `impl` of a trait: that of the trait itself, with its types, because
    /// that is what its name means.
    pub fn of_trait(&mut self, (sym, env): (SymId, Vec<Tv>)) -> (SymId, Vec<Tv>) {
        let (sigs, std) = (self.sigs, is_std(sym));
        let name = sigs.name(sym);
        let Some(i) = name.rfind("::").filter(|_| name.starts_with('<')) else { return (sym, env) };
        let Some((by, sig)) = sigs.look(&name[..i], std).and_then(|f| Some((f.0, self.impl_sig(f.0)?))) else { return (sym, env) };
        let own = env[sig.around.gen_.types.len().min(env.len())..].to_vec();
        let is = self.inside(by, env.clone(), |tt| { let this = tt.resolve_unsized(&sig.around.this).unwrap_or(ERR); tt.trait_ref(this, &sig.of) });
        let Ok((is, _)) = is else { return (sym, env) };
        let Some((f, _)) = sigs.look(&format!("{}{}", sigs.name(is.of), &name[i..]), is_std(is.of)) else { return (sym, env) };
        (f, is.args.into_iter().chain(own).collect())
    }
    /// The lifetimes in a written type for each of its slots, if `types` has those of its parameters. False
    /// if it has some that cannot be told.
    fn lives_in(&self, t: &Type, types: &[Vec<Lt>], out: &mut Vec<Lt>) -> bool {
        let of = |name: &str, given: &[Lt], args: &[Type], out: &mut Vec<Lt>| {
            let (mut fine, mut all) = (true, vec![]);
            for a in args { let mut l = vec![]; fine &= self.lives_in(a, types, &mut l); all.push(l) }
            let Some((_, Sig::Alias(a))) = self.look(name).filter(|(s, _)| !self.is_itself(*s)) else {
                if given.is_empty() { out.extend((0..self.lives_of(name)).map(|_| ANON)) } else { out.extend(given) }
                out.extend(all.concat());
                return fine;
            };
            // Its own lifetimes are those that are given.
            let from = out.len();
            fine &= !a.ty.lifetimes().iter().any(|l| *l >= FIRST) || !given.is_empty();
            fine &= all.iter().flatten().all(|l| *l < FIRST || given.is_empty());
            fine &= self.lives_in(&a.ty, &all, out);
            if !given.is_empty() { for l in &mut out[from..] { if (FIRST..crate::written::BOUND).contains(l) { *l = given.get((*l - FIRST) as usize).copied().unwrap_or(ANON) } } }
            fine
        };
        match t {
            Type::Ref(l, t) | Type::RefMut(l, t) => {
                let i = out.len();
                out.push(*l);
                let fine = **t == Type::Str || self.lives_in(t, types, out);
                if let Type::Dyn(of) = &**t && of.1 == LINK { out[i + 1] = *l }
                fine
            }
            Type::Dyn(of) => {
                out.push(if of.1 == LINK { crate::written::STATIC } else { of.1 });
                out.extend(self.lives_of_trait(&of.0));
                let i = out.len();
                // Which of them are new for each call of this one is not told apart from those of the call around it.
                of.0.parts().fold(true, |c, p| self.lives_in(p, types, out) && c) && !(of.0.is_call() && out[i..].iter().any(|l| *l != STATIC))
            }
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.lives_in(t, types, out),
            Type::Array(a) => self.lives_in(&a.0, types, out),
            Type::Tuple(parts) => parts.iter().fold(true, |c, p| self.lives_in(p, types, out) && c),
            Type::Result(both) => { let c = self.lives_in(&both.0, types, out); self.lives_in(&both.1, types, out) && c }
            Type::Named(name) => of(name, &[], &[], out),
            Type::Of(o) => of(&o.name, &o.lives, &o.args, out),
            Type::Param(i) => { out.extend(types.get(*i as usize).into_iter().flatten()); true }
            Type::Prim(_) | Type::String | Type::Str | Type::Fault(_) | Type::Number(_) => true,
            _ => false,
        }
    }
    /// The parameters or the result of a type such as `fn(A) -> B`. It says nothing of their sizes.
    fn taken(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        match t {
            Type::Param(_) | Type::Assoc(_) => self.any_size(t, owner, at),
            Type::Tuple(parts) => {
                let list = parts.iter().map(|p| if let Type::Param(_) | Type::Assoc(_) = p { self.any_size(p, owner, at) } else { self.resolve(p, owner, at) }).collect::<Result<Vec<_>, _>>()?;
                self.sized(Kind::Tuple, &list, t.open() == 0)
            }
            _ => self.resolve(t, owner, at),
        }
    }
    /// What is written in `fn(A) -> B`, as arguments of that type.
    pub fn signature_args(&mut self, of: &crate::TraitRef, owner: &str, at: At) -> Result<Vec<Tv>, Trouble> {
        // Like a reference, it does not depend on what it is about.
        self.in_vec += 1;
        let all: Result<Vec<Tv>, Trouble> = of.parts().map(|p| self.taken(p, owner, at)).collect();
        self.in_vec -= 1;
        let mut all = all?;
        let binds = match self.new_lives(of) { Err(_) if self.no_lives => 0, n => n? };
        all.push(self.number(binds));
        Ok(all)
    }
    /// The type `fn(A) -> B`: the parameters as a tuple, the result, and what `new_lives` gives. It is a
    /// closure that everyone can make, and its only field is the address of its function.
    pub fn pointer(&mut self, mut args: Vec<Tv>) -> Tv {
        if self.in_copy { args[2] = self.number(0) }
        let sym = instance::pointer_sym();
        let Some(bulk) = self.bulk_of(&args) else { return self.too_large() };
        if let Some(i) = self.declared_as(sym, &args, None) { return STRUCT + i as u32 }
        self.used(sym);
        self.lambda(&args, Calls::Shared);
        let t = self.closure(sym, &[USIZE]);
        let (mut known, mut needs) = (0, [0; Known::NAMES.len()]);
        let custom = self.written_traits(sym, &mut known, &mut needs).0;
        self.customs |= custom != 0;
        let s = &mut self.structs[(t - STRUCT) as usize];
        (s.args, s.bulk, s.known, s.custom) = (args, bulk, known, custom);
        self.renamed((t - STRUCT) as usize);
        t
    }
    pub fn is_pointer(&self, t: Tv) -> bool { self.as_struct(t).is_some_and(|s| self.is_function_pointer(s)) }
    pub fn is_function_pointer(&self, s: &Struct) -> bool { s.closure.is_some() && !s.args.is_empty() && !s.object }
    /// The next of `closures`, which has these arguments of a pointer to a function.
    fn lambda(&mut self, args: &[Tv], kind: Calls) {
        let mut bits = self.number_of(self.vars.find(args[2])).unwrap_or(0);
        let mut binds = vec![];
        while bits != 0 { binds.push(bits as u32 & 15); bits >>= 4 }
        self.closures.push(Lambda { params: args[0], ret: args[1], kind: Some(kind), needed: kind, wanted: None, fixed: kind == Calls::Shared, binds, points: None, names: None });
    }
    /// The type of a `dyn` of the trait `sym`, which was not met before. `calls`: it is `Fn` or the like.
    pub fn new_object(&mut self, sym: SymId, mut args: Vec<Tv>, calls: Option<Calls>, known: u16, special: u16, markers: u8) -> Tv {
        if calls.is_some() && self.in_copy {
            args[2] = self.number(0);
            if let Some(i) = self.declared_as(sym, &args, Some(markers)) { return STRUCT + i as u32 }
        }
        let Some(bulk) = self.bulk_of(&args) else { return self.too_large() };
        if let Some(kind) = calls { self.lambda(&args, kind) }
        self.customs |= known != 0;
        let lives = 1 + self.trait_sig(sym).map_or(0, |s| s.around.gen_.lives.len()) as u32;
        self.structs.push(Struct {
            sym, role: Role::Other, args, closure: calls.map(|_| self.closures.len() as u32 - 1), object: true, markers, proven: Cell::new(0), slots: Cell::new(0), lives, state: State::Done, first: 0, count: 0, variants: None,
            shape: OnceCell::new(), known, needs: [0; Known::NAMES.len()], custom: known, special, owns: false, varies: Cell::new(None), most: u64::MAX, bulk,
        });
        self.note_custom(self.structs.len() - 1);
        STRUCT + self.structs.len() as u32 - 1
    }
    /// The type of a closure that another function made.
    fn closure_type(&mut self, number: u32) -> Tv {
        let sym = SymId(number);
        if number > u32::MAX - FEW { return self.own_closure(u32::MAX - number) }
        if let Some(i) = self.declared_as(sym, &[], None) { return STRUCT + i as u32 }
        let Some(made) = self.sigs.made_from(sym) else { return ERR };
        let Made::Closure(c) = &*made else { return ERR };
        let params: Vec<Tv> = c.params.iter().map(|t| self.known(t)).collect();
        let fields: Vec<Tv> = c.fields.iter().map(|t| self.known(t)).collect();
        let (params, ret) = (self.compound(Kind::Tuple, &params), self.known(&c.ret));
        self.closures.push(Lambda { params, ret, kind: Some(c.kind), needed: c.kind, wanted: None, fixed: c.fixed, binds: vec![], points: None, names: None });
        self.closure(sym, &fields)
    }
    /// The type of a closure of the function that is copied, as the plan says it.
    fn own_closure(&mut self, i: u32) -> Tv {
        let known = self.copying.as_ref().and_then(|c| c.made.get(i as usize).copied()).filter(|t| *t != ERR);
        let Some(c) = self.copying.as_ref().filter(|_| known.is_none()) else { return known.unwrap_or(ERR) };
        let (plan, within) = (c.plan.clone(), c.within);
        let Some(c) = plan.closures.get(i as usize) else { return ERR };
        let (vars, wants) = (std::mem::take(&mut self.vars), std::mem::take(&mut self.wants));
        let fields: Vec<Tv> = c.keeps.iter().map(|k| { let t = self.known(&plan.decls[k.root as usize]); self.kept(&vars, t, &k.steps, k.how).0 }).collect();
        let params: Vec<Tv> = c.params.iter().map(|t| self.known(t)).collect();
        let ret = self.known(&c.ret);
        let list = |t: &[Tv]| t.iter().map(|t| self.write(*t)).collect();
        let made = instance::Closure { within, number: i, params: list(&params), ret: self.write(ret), fields: list(&fields), kind: c.kind, fixed: c.fixed };
        let sym = self.sigs.make(Made::Closure(made));
        (self.vars, self.wants) = (vars, wants);
        let params = self.compound(Kind::Tuple, &params);
        self.closures.push(Lambda { params, ret, kind: Some(c.kind), needed: c.kind, wanted: None, fixed: c.fixed, binds: vec![], points: None, names: None });
        let t = self.closure(sym, &fields);
        if let Some(c) = &mut self.copying { c.made.resize(plan.closures.len(), ERR); c.made[i as usize] = t }
        t
    }
    /// The type that a place has after these steps from something of type `t`, and those on the way.
    pub fn types_at(&self, vars: &Vars, t: Tv, steps: &[u32]) -> Vec<Tv> {
        let mut all = vec![vars.settle(t)];
        for &s in steps {
            let t = all[all.len() - 1];
            let next = if s == DEREF { if t == REF_STR { STR } else { self.get(t).map_or(ERR, |d| d.elem) } } else if let Some(d) = self.as_struct(t) { self.fields_of(d).get(s as usize).map_or(ERR, |f| f.ty) } else {
                self.get(t).filter(|d| d.kind.is_compound()).and_then(|d| self.parts_of(d).get(s as usize).copied()).unwrap_or(ERR)
            };
            all.push(vars.settle(next));
        }
        all
    }
    /// The type of what a closure has if it keeps such a place. If the flag is set, that is the reference that
    /// leads there, because a copy of a `&` is as good.
    pub fn kept(&mut self, vars: &Vars, t: Tv, steps: &[u32], how: Hold) -> (Tv, bool) {
        let types = self.types_at(vars, t, steps);
        let whole = types[types.len() - 1];
        if how == Hold::Value { return (whole, false) }
        if steps.last() == Some(&DEREF) && how == Hold::Ref && self.kind(types[types.len() - 2]) != Some(Kind::RefMut) { return (types[types.len() - 2], true) }
        (self.def(if how == Hold::Mut { Kind::RefMut } else { Kind::Ref }, whole, 0), false)
    }
    /// What the result of the function `of`, with these for its type parameters, hides as number `i`. Those
    /// who call it know only what the bounds say, but a copy may know all.
    fn hidden(&mut self, of: SymId, env: Vec<Tv>, i: u8) -> Result<Tv, Trouble> {
        // With other types than its own it is another function.
        if let Some((this, own)) = &self.checked && *this == of && env.iter().zip(own).all(|(a, b)| self.same(*a, *b)) {
            return self.hiding.get(i as usize).map(|t| self.vars.find(*t)).ok_or(Trouble::Blocked);
        }
        self.used(of);
        if self.copying.is_some() {
            // What an `impl` gives stands for what the trait hides.
            if let Some((f, around)) = self.direct(of, &env) {
                let Some(Sig::Fn(sig)) = self.sigs.signature(f) else { return Err(Trouble::Blocked) };
                return self.inside(f, around, |tt| tt.resolve(&sig.ret, "", At::Fn));
            }
            let args: Vec<Type> = env.iter().map(|t| self.write(*t)).collect();
            let Some(r) = self.sigs.revealed(of, args.clone()) else {
                if crate::instance::was_cycle() { return Err(Report("unknown-type", crate::instance::endless(self.sigs.name(of)), None)) }
                // If it is wrong for any types, that is reported where it stands.
                let Some((_, why)) = crate::instance::why_unmade(self.sigs.make(crate::instance::Made::Copy { of, args })) else { return Err(Trouble::Blocked) };
                return Err(Report("unsupported", format!("what the result of `{}` hides is not found here: {why}", self.sigs.name(of)), None));
            };
            return Ok(self.known(&r[i as usize]));
        }
        self.hides = true;
        let old = self.params.iter().position(|p| p.hidden.as_ref().is_some_and(|h| h.0 == of && h.2 == i && h.1.iter().zip(&env).all(|(a, b)| self.same(*a, *b))));
        if let Some(i) = old { return Ok(PARAM + i as u32) }
        let list = self.generics_of(of).and_then(|g| g.opaque.get(i as usize)).map_or(&[][..], |l| l);
        let name = format!("impl {}", list.iter().map(|b| crate::written::last(&b.name)).collect::<Vec<_>>().join(" + "));
        let Some(bulk) = self.bulk_of(&env) else { return Ok(self.too_large()) };
        let lives = match self.sigs.signature(of) {
            Some(Sig::Fn(f)) => self.inside(of, env.clone(), |tt| tt.left_out(&f.params)) + f.generics.as_ref().map_or(0, |g| g.lives.len()),
            _ => 0,
        };
        self.params.push(Param { name, number: NO_NUMBER, known: 0, of: None, hidden: Some((of, env.clone(), i)), lives: lives as u32, number_type: None, loose: false, bulk });
        let t = PARAM + self.params.len() as u32 - 1;
        self.inside(of, env, |tt| {
            for b in list {
                let (is, assoc) = tt.trait_ref(t, b)?;
                tt.promise(is, assoc)?;
            }
            Ok(t)
        })
    }
    /// The bound that something is because of.
    pub fn bound_at(&self, by: &Origin) -> Option<&'s crate::TraitRef> {
        if let Some(t) = self.trait_sig(by.0) { return t.supers.get(by.1) }
        let g = self.generics_of(by.0)?;
        if by.1 >= BY_RESULT { g.opaque.get((by.1 - BY_RESULT) >> 8)?.get(by.1 & 255) } else { g.bounds.get(by.1).map(|b| &b.of) }
    }
    fn has_variant(&self, t: Tv, name: &str) -> bool {
        self.as_struct(t).is_some_and(|s| matches!(self.sigs.signature(s.sym), Some(Sig::Struct(StructSig { variants: Some(v), .. })) if v.iter().any(|v| *v.name == *name)))
    }
    /// The same, or a slice or `str`, which something can be declared for.
    pub fn resolve_unsized(&mut self, t: &Type) -> Result<Tv, Trouble> { self.any_size(t, "", At::Fn) }
    fn any_size(&mut self, t: &Type, owner: &str, at: At) -> Result<Tv, Trouble> {
        match t {
            Type::Named(name) => self.declared(name, None, at),
            Type::Of(of) => self.declared(&of.name, Some(of), at),
            Type::Str => Ok(STR),
            Type::Slice(e) => { let e = self.resolve(e, owner, at)?; Ok(self.def(Kind::Slice, e, 0)) }
            Type::Dyn(of) => self.dyn_type(of, owner, at),
            Type::Param(i) => { let t = self.frame.env.get(*i as usize).copied().unwrap_or(ERR); self.embedded(t) }
            Type::Assoc(a) => {
                let base = self.any_size(&a.0, owner, at)?;
                if at == At::Field && !self.frame.std && let Some(of) = &a.1 { self.gives_lives(of, true)? }
                if let (Some(of), Type::Named(_) | Type::Of(_)) = (&a.1, &a.0) && of.assoc.last().is_some_and(|a| a.0.is_empty()) && self.has_variant(base, &a.2) {
                    return Err(Report("ambiguous-type", format!("`Self::{0}` could be the variant `{0}` or the type that the trait calls so; write `<Self as Trait>::{0}` with the name of the trait, or the type itself", a.2), None));
                }
                let t = self.associated(base, &a.0, a.1.as_ref(), &a.2)?;
                self.embedded(t)
            }
            t => self.resolve(t, owner, at),
        }
    }
    #[cfg_attr(debug_assertions, inline(never))]
    fn dyn_type(&mut self, of: &(crate::TraitRef, Lt, Vec<Box<str>>, crate::written::Unsaid), owner: &str, at: At) -> Result<Tv, Trouble> {
        // In `dyn Fn(A)`, one that is not written is a new one for each call.
        let at = if of.0.is_call() { At::Fn } else { at };
        if at == At::Field { self.gives_lives(&of.0, true)? }
        self.in_vec += 1;
        let t = match self.marker_bits(&of.2, self.frame.std) {
            Some(markers) => self.object(&of.0, owner, at, markers),
            None => Err(Report("wrong-count", "only auto traits such as Send and Sync can be added to a trait object".into(), None)),
        };
        self.in_vec -= 1;
        t
    }
    /// The first of these arguments that has no size, though the parameter that it is for must have one.
    pub fn too_loose(&self, g: &Generics, args: &[Tv]) -> Option<Tv> {
        args.iter().enumerate().map(|(i, t)| (i, self.vars.find(*t))).find(|(i, t)| *t >= STRUCT && self.is_unsized(*t) && !g.is_loose(*i)).map(|f| f.1)
    }
    pub fn no_size(&self, t: Tv) -> Trouble { Report("unsized-value", format!("a type with a fixed size is needed here, and `{}` has none; it can stand behind a reference, or the parameter can be `T: ?Sized`", self.show(&self.vars, t)), None) }
    /// A type that `write` gave: without anything open or wrong, but also without its lifetimes.
    pub fn known(&mut self, t: &Type) -> Tv {
        // Names of the library are marked in it, so the others are those of the file.
        let outer = (std::mem::replace(&mut self.frame.std, false), std::mem::replace(&mut self.no_lives, true));
        let found = if let Type::Number(n) = t { self.numbered(n, USIZE, "") } else { self.resolve_unsized(t) };
        (self.frame.std, self.no_lives) = outer;
        let t = found.unwrap_or_else(|why| {
            // What is wrong with a declaration is reported there.
            self.blocked = true;
            if let Report(_, m, _) = &why && m == TOO_BIG { self.goes_on(Over::Room) }
            if let Report(_, m, _) = why && !self.is_over() { self.sigs.lose(format!("the type `{}` is not known: {m}", { let mut s = String::new(); t.write(&mut s); s })) }
            ERR
        });
        self.frozen(t).unwrap_or(t)
    }
    /// The type of the last of `closures`, which keeps these.
    pub fn closure(&mut self, sym: SymId, keeps: &[Tv]) -> Tv {
        let bulk = self.bulk_of_kept(keeps).unwrap_or_else(|| { self.too_large(); Bulk::ONE });
        let first = self.fields.len() as u32;
        self.fields.extend(keeps.iter().map(|ty| Field { name: "", ty: *ty, closed: None }));
        self.structs.push(Struct {
            sym, role: Role::Other, args: vec![], closure: Some(self.closures.len() as u32 - 1), object: false, markers: 0, proven: Cell::new(0), slots: Cell::new(0), lives: 0, state: State::Done, first, count: keeps.len() as u32, variants: None,
            shape: OnceCell::new(), known: 0, needs: [0; Known::NAMES.len()], custom: 0, special: 0, owns: false, varies: Cell::new(None), most: u64::MAX, bulk,
        });
        STRUCT + self.structs.len() as u32 - 1
    }

    /// The closure `t` keeps values of these types.
    pub fn keeps(&mut self, t: Tv, fields: &[Tv]) {
        if fields.is_empty() && self.structs[(t - STRUCT) as usize].count == 0 { return }
        let first = self.fields.len() as u32;
        self.fields.extend(fields.iter().map(|ty| Field { name: "", ty: *ty, closed: None }));
        let bulk = self.bulk_of_kept(fields).unwrap_or_else(|| { self.too_large(); Bulk::ONE });
        let s = &mut self.structs[(t - STRUCT) as usize];
        (s.first, s.count, s.bulk) = (first, fields.len() as u32, bulk);
        self.filled.push(t - STRUCT);
        // Whatever has it in it looks different now.
        for s in &mut self.structs { if s.closure.is_some() || !s.args.is_empty() { s.shape = OnceCell::new() } }
        self.shapes.get_mut().clear();
    }
    /// How a closure is given to the function that is its body, and whether that owns it then. It gets the
    /// address only if it must, because values are faster. A `Cell` it owns must be the same one at every call.
    pub fn handed(&mut self, vars: &Vars, t: Tv) -> (Tv, bool) {
        if let Some(kind) = self.object_calls(t) { return (self.def(if kind == Calls::Shared { Kind::Ref } else { Kind::RefMut }, t, 0), false) }
        let Some(l) = self.as_struct(t).and_then(|s| s.closure).map(|i| &self.closures[i as usize]) else { return (t, true) };
        let (kind, fixed) = (l.kind, l.fixed);
        if kind.is_none_or(|k| k == Calls::Once) { return (t, true) }
        if fixed && self.layout(vars, t).scalars <= BY_SCALARS && !self.holds_cell(vars, t) { return (t, false) }
        (self.def(if fixed { Kind::Ref } else { Kind::RefMut }, t, 0), false)
    }
    /// How something of this type is called, which it can be.
    pub fn calls_as(&self, t: Tv) -> Calls {
        if let Some(i) = self.as_struct(t).and_then(|s| s.closure) { return self.closures[i as usize].kind.unwrap_or(Calls::Once) }
        self.givens.iter().filter(|g| self.same(g.args[0], t)).filter_map(|g| instance::calls(g.of)).min().unwrap_or(Calls::Once)
    }

    fn structure(&mut self, sym: SymId, args: Vec<Tv>) -> Result<Tv, Trouble> {
        let i = if let Some(i) = self.declared_as(sym, &args, None) {
            match self.structs[i].state {
                State::Broken => return Err(self.why_broken(i)),
                State::Done => return Ok(STRUCT + i as u32),
                State::Busy | State::Later if self.in_vec > 0 => return Ok(STRUCT + i as u32),
                State::Busy => return Err(Trouble::Cycle(sym)),
                State::Later => i,
            }
        } else if self.is_over() || self.bulk_of(&args).is_none() {
            self.goes_on(Over::Type);
            return Err(Trouble::Blocked);
        } else if self.in_vec > 0 && self.chain > self.idle {
            // It may contain what is being declared.
            let i = self.entry(sym, args);
            self.later.push((i, self.behind + 1));
            return Ok(STRUCT + i as u32);
        } else { self.entry(sym, args) };
        match self.declare_at(i) {
            Ok(t) => Ok(t),
            Err(Fault::Field(_, Trouble::Cycle(at))) if at != sym => Err(Trouble::Cycle(at)),
            Err(_) => Err(self.why_broken(i)),
        }
    }
    /// Why there is no such type. What is wrong with its declaration is reported there, but not if these arguments are
    /// not what that asks for.
    #[cold]
    fn why_broken(&mut self, i: usize) -> Trouble {
        let (sym, args) = (self.structs[i].sym, self.structs[i].args.clone());
        // What is asked for can name the same type.
        if args.is_empty() || self.is_over() || self.explained.contains(&i) { return Trouble::Blocked }
        self.explained.push(i);
        let why = self.unmet(sym, self.bounds_of(sym), &args).map_or(Trouble::Blocked, |m| Report("missing-trait", m, None));
        self.explained.pop();
        why
    }

    /// A type that is met as an argument or the like, and may now be needed with its size: whatever of it
    /// was only seen in a vector, or as an argument, is completed.
    fn embedded(&mut self, t: Tv) -> Result<Tv, Trouble> {
        if self.in_vec > 0 || self.chain == self.idle && self.later.is_empty() && !self.unmet { return Ok(t) }
        let t = self.vars.find(t);
        if let Some(s) = self.as_struct(t) {
            if matches!(s.state, State::Later | State::Busy) { let (sym, args) = (s.sym, s.args.clone()); return self.structure(sym, args) }
        } else if let Some(d) = self.get(t) {
            if d.kind.is_compound() {
                for i in 0..self.parts_of(d).len() { self.embedded(self.parts_of(d)[i])?; }
            } else if d.kind == Kind::Array { self.embedded(d.elem)?; }
        }
        Ok(t)
    }

    /// A struct of which only what traits it has is known.
    fn entry(&mut self, sym: SymId, args: Vec<Tv>) -> usize {
        self.used(sym);
        let bulk = self.bulk_of(&args).unwrap_or_else(|| { self.too_large(); Bulk::ONE });
        let (mut known, mut needs, mut custom, mut special, mut lives, mut variants) = (0, [u32::MAX; Known::NAMES.len()], 0, 0, 0, None);
        if let Some(Sig::Struct(s)) = self.sigs.signature(sym) {
            // That it is an enum shows before it is completed.
            if self.lazy && s.variants.is_some() { variants = Some((0, 0)) }
            (known, lives) = (s.derives & !(crate::NOTHING_DERIVED | crate::CLONE_COPIES), s.generics.as_ref().map_or(0, |g| g.lives.len() as u32));
            if self.sigs.has_impls() || is_std(sym) { (custom, special) = self.written_traits(sym, &mut known, &mut needs) }
            // Its `drop` is for the order of the entries, which nobody can know with the usual hasher: then the fields say it all, if a panic
            // ends the program.
            if custom & Known::Drop.bit() != 0 && args.len() == 3 && is_std(sym) && self.sigs.name(sym) == "HashMap" && !pon_ir::cleanup() && self.is_usual_hasher(args[2]) { custom &= !Known::Drop.bit() }
            self.customs |= custom != 0;
            self.droppers |= custom & Known::Drop.bit() != 0 && !is_std(sym);
        }
        self.has_cells |= instance::is_cell(sym, self.sigs);
        self.structs.push(Struct { sym, role: Role::of(sym, self.sigs), args, closure: None, object: false, markers: 0, proven: Cell::new(0), slots: Cell::new(0), lives, state: State::Later, first: 0, count: 0, variants, shape: OnceCell::new(), known, needs, custom, special, owns: false, varies: Cell::new(None), most: u64::MAX, bulk });
        let i = self.structs.len() - 1;
        if custom != 0 || special != 0 { self.note_custom(i) }
        i
    }

    /// The type of a field, which stays when the variables are gone that were used to find it.
    fn lasting(&mut self, t: Tv) -> Tv {
        if t < STRUCT { return self.frozen(t).unwrap_or(t) }
        // `any` looks through those that stand for something.
        let has = self.vars.0.len() > 0 && self.mentions_var(t);
        if !has { return t }
        self.in_vec += 1;
        let known = self.frozen(t);
        self.in_vec -= 1;
        known.unwrap_or(t)
    }
    /// Does it name a variable, also one that stands for something or is gone already? So nobody may look it up.
    pub fn mentions_var(&self, t: Tv) -> bool {
        if is_var(t) { return true }
        if t < STRUCT { return false }
        let all = |parts: &[Tv]| self.is_many(parts) || parts.iter().any(|p| self.mentions_var(*p));
        if let Some(s) = self.as_struct(t) { return all(&s.args) }
        (DEF..STR).contains(&t) && self.defs.get((t - DEF) as usize).is_some_and(|d| if d.kind.is_compound() { all(self.parts_of(*d)) } else { d.kind == Kind::Array && is_open(d.len) && is_var(d.len as Tv) || self.mentions_var(d.elem) })
    }

    /// Look at a struct's declaration, for the first time.
    pub fn declare(&mut self, sym: SymId, args: Vec<Tv>) -> Result<Tv, Fault> {
        let i = self.declared_as(sym, &args, None).unwrap_or_else(|| self.entry(sym, args));
        self.declare_at(i)
    }
    fn declare_at(&mut self, i: usize) -> Result<Tv, Fault> {
        let sym = self.structs[i].sym;
        self.structs[i].state = State::Busy;
        self.chain += 1;
        let in_vec = std::mem::replace(&mut self.in_vec, 0);
        let many = i > MAX_TYPES;
        let mut r = if self.deep(self.chain) || many { self.too_deep = true; self.goes_on(if many { Over::Many } else { Over::Chain }); Err(Fault::Field(0, Trouble::Blocked)) } else {
            let args = self.structs[i].args.clone();
            self.inside(sym, args, |tt| tt.fill(i, sym))
        };
        self.huge |= !self.structs[i].args.is_empty() && matches!(&r, Err(Fault::Field(_, Report(_, m, _))) if *m == TOO_BIG);
        self.in_vec = in_vec;
        self.chain -= 1;
        self.structs[i].state = if r.is_ok() { State::Done } else { State::Broken };
        // For other types than these it may have room, so its own declaration says nothing.
        if let Err(Fault::Field(_, Report(_, m, _)) | Fault::Itself(_, m)) = &r && m == TOO_BIG && (self.declaring != Some(sym) || self.chain > 0) && !self.structs[i].args.is_empty() { self.goes_on(Over::Room) }
        if let Some(why) = self.complete() && r.is_ok() { r = Err(Fault::Field(0, why)) }
        r.map(|()| STRUCT + i as u32)
    }
    /// The text of a constant has been checked while something else is being declared. The types that it met since
    /// there were so many in `later` have variables that are gone now, if they have any.
    pub fn forget_open(&mut self, since: usize) {
        if self.chain == 0 || self.later.len() <= since { return }
        let mut met = self.later.split_off(since);
        met.retain(|j| !self.structs[j.0].args.iter().any(|a| self.mentions_var(*a)));
        self.later.append(&mut met);
    }
    /// Once nothing is being declared, look at the types that were only met in vectors and the like.
    /// What is wrong with the first of them that has no meaning.
    #[inline]
    fn complete(&mut self) -> Option<Trouble> { if self.chain > self.idle || self.later.is_empty() { None } else { self.complete_these(0, !self.lazy).err() } }
    /// Only those that were met since there were so many, but also while something else is being declared: who uses a
    /// constant looks into its value.
    fn complete_since(&mut self, since: usize) -> Result<(), Trouble> { self.complete_these(since, true) }
    /// Not `all`: only what no other declaration looks at, which is a type of the program with arguments in a declaration. The
    /// others wait until they are needed.
    fn complete_these(&mut self, since: usize, all: bool) -> Result<(), Trouble> {
        let (mut wrong, mut next, outer) = (None, since, self.behind);
        // The nearest come first, so that only what is far by every way is too deep.
        while let Some(&(j, behind)) = self.later.get(next) {
            next += 1;
            if self.structs[j].state != State::Later { continue }
            if !all && (self.declaring.is_none() || self.structs[j].args.is_empty() || is_std(self.structs[j].sym)) { self.unmet = true; continue }
            if behind > MAX_HOPS { self.too_deep = true; self.goes_on(Over::Chain); wrong = Some(Trouble::Blocked); break }
            // What that one adds to `later` is also left to this loop.
            self.behind = behind;
            self.chain += 1;
            if self.declare_at(j).is_err() && wrong.is_none() { wrong = Some(self.why_broken(j)) }
            self.chain -= 1;
        }
        self.later.truncate(since);
        self.behind = outer;
        wrong.map_or(Ok(()), Err)
    }

    /// Is `chain` too much? Then the declaration at the start of the chain says so.
    fn deep(&mut self, chain: u32) -> bool {
        let deep = chain > MAX_CHAIN || instance::is_full();
        self.too_deep |= deep;
        deep
    }
    pub fn deep_code(&self) -> &'static str { if self.structs.len() > MAX_TYPES { "too-large" } else { "too-deep" } }
    pub fn why_deep(&self) -> &'static str { if self.structs.len() > MAX_TYPES { TOO_MANY } else { TOO_DEEP } }
    /// Did a chain get too long that starts here?
    pub fn starts_too_deep(&self) -> bool { self.too_deep && self.chain == 0 }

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
                // Rust knows the numbers of an enum before all of them are.
                if let (Trouble::Cycle(_), Some(at)) = (&t, at.get(i)) { return Some(diag("unsupported", at.ty.0, at.ty.1, "a number that depends on the enum itself is not supported; write the numeric value directly or use a separate `const`".into())) }
                (i, t)
            }
        };
        let mut diags = vec![];
        let ty = at.get(i).map_or(name, |f| f.ty);
        match t {
            Report("duplicate-name", ..) => self.report(t, at.get(i).map_or(name, |f| f.name), src, &mut diags),
            Trouble::Cycle(sym) if self.is_alias(sym) => self.blocked = true,
            Trouble::Cycle(_) => {
                diags.push(diag("recursive-type", ty.0, ty.1, "a type cannot contain itself, because it would have no finite size; put it in a `Vec`, which may be empty".into()));
            }
            Trouble::Blocked if self.too_deep => diags.push(diag(self.deep_code(), ty.0, ty.1, self.why_deep().into())),
            _ => self.report(t, ty, src, &mut diags),
        }
        diags.pop()
    }

    fn fill(&mut self, i: usize, sym: SymId) -> Result<(), Fault> {
        let Some(Sig::Struct(s)) = self.sigs.signature(sym) else { return Err(Fault::Itself("unknown-type", "this is not a type".into())) };
        let mut fields = Vec::with_capacity(s.fields.len());
        let mut variants: Vec<Variant> = vec![];
        // The number of what is looked at, as in the list of places that `item` makes.
        let mut n = 0;
        // What a `Box` holds may contain the same type again.
        self.in_vec += self.is_box(sym) as u32;
        self.fill_list(i, s, &s.fields, &mut n, &mut fields)?;
        let mut number = 0i128;
        let all = s.variants.as_deref().unwrap_or_default();
        let (mut names, mut numbers) = (Met::new(sym, all.len()), Met::new(sym, all.len()));
        for (k, v) in all.iter().enumerate() {
            let again = names.again(k, v.name.as_bytes(), |j| all[j].name.as_bytes());
            number = self.variant_number(sym, s, variants.is_empty(), v, number, n, again)?;
            if numbers.again(k, number as u64, |j| variants[j].number) && let Some(o) = variants.iter().find(|o| o.number == number as u64) {
                return Err(Fault::Field(n, Report("duplicate-name", format!("this variant has the same number as `{}`, which is {number}", o.name), None)));
            }
            n += 1;
            variants.push(Variant { name: &v.name, form: v.form, first: fields.len() as u32, count: v.fields.len() as u32, number: number as u64 });
            self.fill_list(i, s, &v.fields, &mut n, &mut fields)?;
        }
        self.in_vec -= self.is_box(sym) as u32;
        self.filled_in(i, s, fields, variants)
    }
    /// The fields of a struct or variant. Here one declaration leads to the next.
    fn fill_list(&mut self, i: usize, s: &'s StructSig, list: &'s [FieldSig], n: &mut usize, fields: &mut Vec<Field<'s>>) -> Result<(), Fault> {
        let sym = self.structs[i].sym;
        let mut met = Met::new(sym, list.len());
        let any_size = self.is_box(sym) || self.is_ref_cell(sym);
        for (k, f) in list.iter().enumerate() {
            let resolved = if any_size { self.resolve_unsized(&f.ty) } else { self.resolve(&f.ty, self.sigs.name(sym), At::Field) };
            let ty = match resolved {
                Ok(t) => t,
                // Report at the declaration. Keep the other fields available
                // for checking, but never lower a value with a missing field.
                // A specialization can have errors absent from its declaration.
                Err(Report(..)) if self.declaring != Some(sym) && self.structs[i].args.is_empty() => {
                    self.blocked = true;
                    ERR
                }
                Err(t) => return Err(Fault::Field(*n, t)),
            };
            let ty = self.lasting(ty);
            if let Err((code, m)) = self.field_fits(i, s, f, met.again(k, f.name.as_bytes(), |j| list[j].name.as_bytes()), ty) { return Err(Fault::Field(*n, Report(code, m, None))) }
            fields.push(Field { name: &f.name, ty, closed: (s.variants.is_none() && f.open < crate::OPEN).then_some((sym, f.open)) });
            *n += 1;
        }
        Ok(())
    }
    /// Can this one of the fields be of this type, with what is derived? `again`: one before it has its name.
    #[cfg_attr(debug_assertions, inline(never))]
    fn field_fits(&mut self, i: usize, s: &StructSig, f: &FieldSig, again: bool, ty: Tv) -> Result<(), (&'static str, String)> {
        let tt = self;
        let own = tt.is_own(i);
        let vars = Vars::default();
        let fault = |code, m: String| Err((code, m));
        if again {
            return fault("duplicate-name", format!("field `{}` is declared twice", f.name));
        }
        for (k, trait_) in Known::NAMES.into_iter().enumerate().filter(|(k, _)| own && s.derives >> k & 1 != 0) {
            if k == Known::Default as usize && s.variants.is_some() { continue }
            let known = Known::ALL[k];
            // What rustc makes of it compares with `==`, for which see `Checker::comparison`.
            if known == Known::PartialEq && s.variants.is_none() && tt.boxed(ty).is_some_and(|t| tt.is_object(t)) {
                return fault("bad-derive", format!("`PartialEq` cannot be derived for a field of type `{}`; write an `impl` that compares `*self.{1} == *other.{1}`", tt.show(&vars, ty), f.name));
            }
            if tt.custom_object() && tt.any(&vars, ty, &|t| tt.as_struct(t).is_some_and(|s| tt.by_program(s, known.bit()) && (s.object || s.args.iter().any(|a| tt.is_object(*a))))) && f.ty.lifetimes().iter().any(|l| *l != crate::written::STATIC) && tt.sigs.only_for_ever(known, tt.tests) {
                return fault("bad-derive", format!("`{trait_}` cannot be derived for a `dyn` with this lifetime; write an `impl` for the type instead"));
            }
            if known == Known::Default && (tt.is_default(&vars, ty) || tt.finds(ty, Known::Default)) || known != Known::Default && (tt.has(&vars, ty, known) || tt.finds(ty, known)) { continue }
            let why = if matches!(known, Known::Eq | Known::Ord | Known::Hash) && tt.any(&vars, ty, &is_float_ty) { "a float can be NaN, which is not equal to itself".into() } else {
                format!("`{}` does not have it", tt.show(&vars, ty))
            };
            // It may be that only Pon's library has no such `impl`.
            let not_yet = |s: &Struct| is_std(s.sym) && !s.object && s.known & known.bit() == 0 && !match crate::instance::std_name(s.sym) {
                "HashMap" | "HashSet" => matches!(known, Known::PartialOrd | Known::Ord | Known::Hash),
                "RandomState" => !matches!(known, Known::Clone | Known::Default | Known::Debug),
                "BuildHasherDefault" => matches!(known, Known::Copy | Known::PartialOrd | Known::Ord | Known::Hash),
                "Cell" | "RefCell" => known == Known::Hash,
                "OnceCell" | "OnceLock" => matches!(known, Known::Copy | Known::PartialOrd | Known::Ord | Known::Hash),
                "LazyCell" | "LazyLock" => matches!(known, Known::Clone | Known::Copy | Known::PartialEq | Known::Eq | Known::PartialOrd | Known::Ord | Known::Hash),
                "Permissions" => matches!(known, Known::Copy | Known::Default | Known::PartialOrd | Known::Ord | Known::Hash),
                "DirBuilder" | "JoinPathsError" | "TcpStream" | "TcpListener" | "UdpSocket" | "Incoming" => matches!(known, Known::Clone | Known::Copy | Known::Default | Known::PartialEq | Known::Eq | Known::PartialOrd | Known::Ord | Known::Hash),
                "Shutdown" => matches!(known, Known::Default | Known::PartialOrd | Known::Ord | Known::Hash),
                "AddrParseError" => matches!(known, Known::Copy | Known::Default | Known::PartialOrd | Known::Ord | Known::Hash),
                "IpAddr" | "Ipv4Addr" | "Ipv6Addr" | "SocketAddr" | "SocketAddrV4" | "SocketAddrV6" => known == Known::Default,
                "BinaryHeap" => matches!(known, Known::PartialEq | Known::Eq | Known::PartialOrd | Known::Ord | Known::Hash),
                _ => false,
            };
            let code = if tt.any(&vars, ty, &|t| tt.as_struct(t).is_some_and(not_yet)) { "unsupported" } else { "bad-derive" };
            return fault(code, format!("`{trait_}` cannot be derived here, because {why}"));
        }
        if own && tt.is_too_big(&vars, ty) { return fault("unsupported", TOO_BIG.into()) }
        Ok(())
    }
    /// With other arguments than parameters, only what is in it has to be known.
    fn is_own(&self, i: usize) -> bool { self.structs[i].args.is_empty() || self.declaring == Some(self.structs[i].sym) }
    /// The number of a variant, where the one before has the number `before`. `again`: another has its name.
    #[cfg_attr(debug_assertions, inline(never))]
    fn variant_number(&mut self, sym: SymId, s: &StructSig, first: bool, v: &crate::VariantSig, before: i128, n: usize, again: bool) -> Result<i128, Fault> {
        let mut number = before;
        let fault = |code, m: String| Err(Fault::Field(n, Report(code, m, None)));
        if again { return fault("duplicate-name", format!("variant `{}` is declared twice", v.name)) }
        if let Some(text) = &v.number {
            let bits = match text {
                ConstValue::Bits(b) => *b,
                ConstValue::Text(t) => consts::value(self, t, s.numbers as Tv, (self.sigs.name(sym), instance::NOBODY)).map_err(|e| Fault::Number(n, e))?,
            };
            number = consts::wide(machine(s.numbers as Tv), bits);
        } else if !first {
            if number == limit(s.numbers as Tv).0 as i128 { return fault("literal-out-of-range", "the number of this variant would be too large".into()) }
            number += 1;
        }
        Ok(number)
    }
    /// All fields are known: is the rest right, and how does it lie in memory?
    #[cfg_attr(debug_assertions, inline(never))]
    fn filled_in(&mut self, i: usize, s: &'s StructSig, fields: Vec<Field<'s>>, variants: Vec<Variant<'s>>) -> Result<(), Fault> {
        let (sigs, sym, own, vars) = (self.sigs, self.structs[i].sym, self.is_own(i), Vars::default());
        // Those of the library are right.
        if !is_std(sym) && let Some(g) = &s.generics && let Some(name) = self.idle(sigs.name(sym), g) {
            let how = if name.starts_with('\'') { "a reference with it" } else { "a value of it" };
            return Err(Fault::Itself("unused-parameter", format!("`{name}` is not used in this type; leave it out, or keep {how} in a field")));
        }
        // What rustc derives is an `impl` that names this type, where a type parameter hides it. A number hides only the function
        // that makes a value, which `Default` calls, and `Clone` unless it copies all at once.
        if s.derives & !crate::NOTHING_DERIVED != 0 && let Some(g) = &s.generics && let Some(at) = g.types.iter().position(|t| **t == *crate::modules::short(sigs.name(sym))) {
            let copies = s.derives & Known::Copy.bit() != 0 && g.numbers.len() == g.types.len();
            let makes = s.derives & Known::Default.bit() != 0 || s.derives & Known::Clone.bit() != 0 && !copies;
            if !g.numbers.iter().any(|n| n.0 as usize == at) || s.variants.is_none() && s.form != crate::Form::Named && makes {
                return Err(Fault::Itself("wrong-count", format!("the parameter `{}` has the name of the type itself, for which this cannot be derived then; rename one of them", g.types[at])));
            }
        }
        if s.derives & Known::Default.bit() != 0 && s.variants.as_ref().is_some_and(|v| !v.iter().any(|v| v.usual)) {
            return Err(Fault::Itself("bad-derive", "to derive `Default`, write `#[default]` before one of the variants".into()));
        }
        let known = self.structs[i].known;
        for (a, b) in [(Known::Copy, Known::Clone), (Known::Eq, Known::PartialEq), (Known::PartialOrd, Known::PartialEq), (Known::Ord, Known::Eq), (Known::Ord, Known::PartialOrd)] {
            if s.derives & a.bit() != 0 && known & b.bit() == 0 {
                return Err(Fault::Itself("bad-derive", format!("`{}` can only be derived together with `{}`", Known::NAMES[a as usize], Known::NAMES[b as usize])));
            }
        }
        let types: Vec<Tv> = if self.is_box(sym) { vec![USIZE] } else { fields.iter().map(|f| f.ty).collect() };
        let most = self.most_of(&types);
        if own && most > MAX_SIZE && self.shape_with(&vars, &self.structs[i], &types, s.variants.is_some().then_some(&variants[..])).is_none() {
            return Err(Fault::Itself("unsupported", TOO_BIG.into()));
        }
        let owns = own && types.iter().any(|t| self.owns(&vars, *t));
        let (first, from) = (self.fields.len() as u32, self.variants.len() as u32);
        let count = fields.len() as u32;
        self.fields.extend(fields);
        self.variants.extend(variants);
        let to = self.variants.len() as u32;
        self.filled.push(i as u32);
        let st = &mut self.structs[i];
        (st.first, st.count, st.shape, st.owns, st.varies, st.most) = (first, count, OnceCell::new(), owns, Cell::new(None), most);
        st.variants = s.variants.is_some().then_some((from, to));
        Ok(())
    }

    /// A parameter of a declared type that says nothing about what is in it.
    fn idle<'g>(&self, name: &str, g: &'g crate::Generics) -> Option<&'g str> {
        let lives = g.lives.iter().enumerate().map(|(i, l)| (l, Parameter::Life(FIRST + i as Lt)));
        let types = g.types.iter().enumerate().map(|(i, t)| (t, Parameter::Type(i as u8)));
        let idle: Vec<_> = lives.chain(types).filter(|p| !matches!(p.1, Parameter::Type(i) if g.is_number(i as usize)) && !self.shows(name, p.1, &mut vec![])).collect();
        if idle.is_empty() || g.bounds.is_empty() { return idle.first().map(|p| &**p.0) }
        // `I: Iterator<Item = T>` says what `T` is, which is enough.
        let bit = |i: usize| 1u64 << i.min(63);
        let is_idle = |p: Parameter, types: u64, lives: u64| match p { Parameter::Type(i) => types & bit(i as usize) == 0, Parameter::Life(l) => lives & bit((l - FIRST) as usize) == 0 };
        let (mut types, mut lives) = (!0, !0);
        for p in &idle { match p.1 { Parameter::Type(i) => types &= !bit(i as usize), Parameter::Life(l) => lives &= !bit((l - FIRST) as usize) } }
        crate::written::follow(g, &mut types, &mut lives);
        idle.into_iter().find(|p| is_idle(p.1, types, lives)).map(|p| &**p.0)
    }
    /// Is it used in the declaration of the type `name`? If only as the argument of a type where it
    /// is not used, that does not count.
    fn shows(&self, name: &str, p: Parameter, seen: &mut Vec<(String, Parameter, bool)>) -> bool {
        let Some((sym, Sig::Struct(s))) = self.look(name) else { return true };
        if crate::is_std(sym) && self.sigs.name(sym) == "PhantomData" { return true }
        if let Some(x) = seen.iter().find(|x| x.0 == name && x.1 == p) { return x.2 }
        let at = seen.len();
        seen.push((name.into(), p, false));
        seen[at].2 = s.fields.iter().chain(s.variants.iter().flatten().flat_map(|v| &v.fields)).any(|f| self.mentions(&f.ty, p, seen));
        seen[at].2
    }
    fn mentions(&self, t: &Type, p: Parameter, seen: &mut Vec<(String, Parameter, bool)>) -> bool {
        match t {
            Type::Param(i) => p == Parameter::Type(*i),
            Type::Number(n) => matches!(**n, Len::Param(i) if p == Parameter::Type(i)),
            Type::Ref(l, t) | Type::RefMut(l, t) => p == Parameter::Life(*l) || self.mentions(t, p, seen),
            Type::Slice(t) | Type::Vec(t) | Type::Option(t) => self.mentions(t, p, seen),
            Type::Array(a) => self.mentions(&a.0, p, seen) || matches!(a.1, Len::Param(i) if p == Parameter::Type(i)),
            Type::Tuple(parts) => parts.iter().any(|t| self.mentions(t, p, seen)),
            Type::Result(both) => self.mentions(&both.0, p, seen) || self.mentions(&both.1, p, seen),
            Type::Pointer(of) => of.parts().any(|t| self.mentions(t, p, seen)),
            Type::Dyn(of) => of.0.lives.iter().chain([&of.1]).any(|l| p == Parameter::Life(*l)) || of.0.parts().any(|t| self.mentions(t, p, seen)),
            Type::Assoc(a) => self.mentions(&a.0, p, seen) || a.1.iter().any(|t| matches!(p, Parameter::Life(l) if t.lives.contains(&l)) || t.args.iter().any(|t| self.mentions(t, p, seen))),
            Type::Of(of) => {
                of.lives.iter().enumerate().any(|(i, l)| p == Parameter::Life(*l) && self.shows(&of.name, Parameter::Life(FIRST + i as Lt), seen))
                    || of.args.iter().enumerate().any(|(i, t)| self.mentions(t, p, seen) && self.shows(&of.name, Parameter::Type(i as u8), seen))
            }
            _ => false,
        }
    }

    // -------------------------------------------- Constants

    /// Type and bits of a constant.
    pub fn constant(&mut self, sym: SymId) -> Result<(Tv, u64), Trouble> {
        if let Some((_, c)) = self.consts.iter().enumerate().find(|(i, c)| c.0 == sym && (*i >= self.apart || c.1 != State::Done)) {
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
    /// What this gives, and everything that it uses, also what was used before.
    pub fn apart<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Vec<SymId>) {
        // A constant that is known already would not say again what it depends on.
        let count = self.consts.len();
        let apart = std::mem::replace(&mut self.apart, count);
        let outer = (std::mem::take(&mut self.uses), self.indirect_uses.take());
        let r = f(self);
        let uses = self.all_uses();
        self.consts.truncate(count);
        (self.uses, self.apart) = (outer.0, apart);
        self.indirect_uses.replace(outer.1);
        (r, uses)
    }
    fn evaluate(&mut self, sym: SymId) -> Result<(Tv, u64), Trouble> {
        let sigs = self.sigs;
        let Some(Sig::Const(c)) = sigs.signature(sym) else { return Err(Trouble::Blocked) };
        let since = self.later.len();
        let t = match constant_type(&c.ty) { Some(t) => t, None => self.resolve(&c.ty, "", At::Fn)? };
        self.complete_since(since)?;
        match &c.value {
            ConstValue::Bits(b) => Ok((t, *b)),
            // It is known afterwards, or this goes on to say what is wrong.
            ConstValue::Text(_) if self.chain as usize >= crate::instance::MANY_VALUES && sigs.beyond(sym).is_none() => Err(Trouble::Blocked),
            ConstValue::Text(s) => consts::value(self, s, t, (crate::owner(sigs.name(sym)), sym)).map(|v| (t, v)).map_err(|e| e.1),
        }
    }

    /// Type and bits, as for `constant`, of a constant of a trait or `impl`, whose type parameters stand for these.
    pub fn value_of(&mut self, of: SymId, env: &[Tv]) -> Result<(Tv, u64), Trouble> {
        self.used(of);
        let Some((f, env)) = self.choice(of, env) else { return Err(Trouble::Blocked) };
        // Those of its `impl` are links to what they stand for, and who finds the value does not know the links.
        let env: Vec<Tv> = env.into_iter().map(|t| self.vars.find(t)).collect();
        let Some(Sig::Fn(sig)) = self.sigs.signature(f) else { return Err(Trouble::Blocked) };
        // Its `impl` lacks it.
        if !sig.fixed.as_ref().is_some_and(|f| f.text.contains('=')) { return Err(Trouble::Blocked) }
        self.used(f);
        let since = self.later.len();
        let t = self.inside(f, env.clone(), |tt| tt.resolve(&sig.ret, "", At::Fn))?;
        self.complete_since(since)?;
        let Some(sym) = self.made_for(f, &env) else { self.goes_on(Over::Trait); return Err(Trouble::Blocked) };
        let found = self.sigs.worth(sym, |m| m.value_of(sym, self, t)).map_err(|why| {
            let Stop::Cycle = why else { return why.trouble() };
            let (code, m) = consts::needs_own_value(sig.fixed.as_ref().map_or("", |f| &f.text));
            Trouble::Report(code, m.into(), None)
        })?;
        self.used_too(&found.uses);
        Ok((t, self.keep_tree(t, &found.is)))
    }
    /// What stands for a constant of this type: its bits, or an index into `texts` or `trees`.
    pub fn keep_tree(&mut self, t: Tv, tree: &Arc<Tree>) -> u64 {
        if is_single(t) { return if let Tree::Bits(b) = **tree { b } else { 0 } }
        if t == REF_STR && let Tree::Text(s) = &**tree.behind() { self.texts.push(s.clone()); return self.texts.len() as u64 - 1 }
        self.trees.push(tree.clone());
        self.trees.len() as u64 - 1
    }

    /// Do something with a constant expression whose syntax tree is `depth` high,
    /// one level further from where it all started. The stack must suffice for
    /// all levels together.
    pub fn deeper<T>(&mut self, depth: u8, f: impl FnOnce(&mut Self) -> T) -> Result<T, Trouble> {
        let (cost, idle) = (1 + depth as u32 / 4, self.idle);
        // The value of a constant is looked at like a function, unless a declaration waits for it.
        if self.chain == idle { self.idle += cost }
        self.chain += cost;
        let r = if self.deep(self.chain) { Err(Trouble::Blocked) } else { Ok(f(self)) };
        self.chain -= cost;
        self.idle = idle;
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
                // One of a type must name its lifetimes, and one that stands alone need not.
                let of_type = matches!(self.look(crate::owner(self.sigs.name(sym))), Some((_, Sig::Struct(_))));
                // Its type cannot need its value.
                let i = self.consts.len();
                self.consts.push((sym, State::Busy, ERR, 0));
                let t = self.resolve(&c.ty, "", if of_type { At::Field } else { At::Fn });
                self.consts.remove(i);
                match t {
                    Ok(t) if c.place && !matches!(self.auto_answer(t, SYNC), crate::traits::Answer::Yes(_)) => {
                        let m = format!("a `static` may be used by several threads at once, which `{}` does not allow", self.show(&self.vars, t));
                        diags.push(diag("missing-trait", at.ty.0, at.ty.1, m));
                    }
                    Ok(t) => return self.check_const(sym, t, at, src),
                    Err(e) => self.report(e, at.ty, src.as_bytes(), &mut diags),
                }
                if diags.is_empty() && self.cycle.take().is_some() { diags.push(needs_itself(at.ty)) }
                return diags;
            }
        };
        if let ConstValue::Bits(_) = c.value { return diags }
        self.check_const(sym, t, at, src)
    }
    fn check_const(&mut self, sym: SymId, t: Tv, at: &ConstAt, src: &str) -> Vec<Diag> {
        let mut diags = vec![];
        self.consts.push((sym, State::Busy, ERR, 0));
        let expr = &src[at.expr.0 as usize..at.expr.1 as usize];
        if let Err((found, why)) = consts::value(self, expr, t, (crate::owner(self.sigs.name(sym)), sym)) {
            diags = found;
            for d in &mut diags {
                d.start += at.expr.0;
                d.end += at.expr.0;
                if let Some(f) = &mut d.fix { f.start += at.expr.0; f.end += at.expr.0 }
            }
            let whole = |code, m: &str| diag(code, at.expr.0, at.expr.1, m.into());
            match why {
                Trouble::Cycle(_) => { let (code, m) = consts::needs_own_value(expr); diags.push(whole(code, m)) }
                Trouble::Blocked if diags.is_empty() && self.too_deep => diags.push(whole(self.deep_code(), self.why_deep())),
                Trouble::Blocked if diags.is_empty() && self.huge => diags.push(whole("unsupported", TOO_BIG)),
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
        Type::Ref(_, inner) if **inner == Type::Str => Some(REF_STR),
        _ => None,
    }
}

pub fn needs_itself(at: (u32, u32)) -> Diag { diag("recursive-constant", at.0, at.1, "the value of this constant depends on itself".into()) }
const TOO_MANY: &str = "this function has to do with too many different types; make several functions of it";
pub const TOO_DEEP: &str = "this is built from too many levels of other declarations";
pub const TOO_BIG: &str = "values of more than 1 GB are not supported; allocate large buffers on the heap with `Vec` instead";

pub const SEND: u8 = 1;
pub const SYNC: u8 = 2;
pub const UNWIND: u8 = 4;
pub const REF_UNWIND: u8 = 8;
pub fn marker_names(bits: u8) -> &'static str {
    match bits { SEND => " + Send", SYNC => " + Sync", 3 => " + Send + Sync", _ => "" }
}

impl Types<'_> {
    pub fn marker_bits(&self, names: &[Box<str>], std: bool) -> Option<u8> {
        let mut bits = 0;
        for name in names.iter().filter(|n| ***n != *crate::written::NEW_LIFE) {
            let bit = self.auto_trait(self.look_trait(&self.real(name), std)?);
            if bit == 0 { return None }
            bits |= bit;
        }
        Some(bits)
    }
    pub fn auto_trait(&self, of: SymId) -> u8 {
        if !is_std(of) { return 0 }
        match self.sigs.name(of) { "Send" => SEND, "Sync" => SYNC, "UnwindSafe" => UNWIND, "RefUnwindSafe" => REF_UNWIND, _ => 0 }
    }

    /// Every reachable field must qualify. A recursive edge adds no obligation
    /// the second time. Publish successes only after the entire graph passes.
    pub fn auto_answer(&self, root: Tv, marker: u8) -> crate::traits::Answer {
        use crate::traits::Answer::*;
        let mut pending = vec![(root, marker)];
        let mut seen = std::collections::HashSet::new();
        let mut stable = true;
        while let Some((raw, need)) = pending.pop() {
            let t = self.find(raw);
            if is_var(raw) { stable = false }
            if t < PRIMS || t == NEVER || t == ERR || !seen.insert((t, need)) { continue }
            if is_var(t) {
                if self.vars.state(t) <= ANY { return Wait }
                continue;
            }
            if self.givens.iter().any(|g| self.auto_trait(g.of) == need && self.same(g.args[0], t)) {
                stable = false;
                continue;
            }
            if let Some(d) = self.get(t) {
                match d.kind {
                    Kind::Tuple | Kind::Option | Kind::Result => pending.extend(self.parts_of(d).iter().map(|p| (*p, need))),
                    Kind::Ref | Kind::RefMut if need == REF_UNWIND => pending.push((d.elem, REF_UNWIND)),
                    Kind::Ref if need == UNWIND => pending.push((d.elem, REF_UNWIND)),
                    Kind::RefMut if need == UNWIND => return No,
                    Kind::Ref => pending.push((d.elem, SYNC)),
                    Kind::Array | Kind::Vec | Kind::Slice | Kind::RefMut => pending.push((d.elem, need)),
                    Kind::Str | Kind::RefStr | Kind::String | Kind::Fault => {}
                }
                continue;
            }
            // Auto traits alone can be inferred from an opaque result. Resolve a
            // concrete instantiation in its own type context so its private fields
            // do not become available for other obligations in the caller.
            if is_param(t) && let Some((of, env, i)) = &self.param(t).hidden {
                if self.checked.as_ref().is_some_and(|(this, _)| this == of) { return Wait }
                if env.iter().any(|&a| self.any(&self.vars, a, &|v| is_var(v) || is_param(v)) || self.has_new_closure(a)) { return No }
                // Of what a trait hides everybody knows only what that says.
                if self.trait_of(*of, env).is_some() { return No }
                self.used_indirectly(*of);
                let args = env.iter().map(|&a| self.write(a)).collect();
                let Some(h) = self.sigs.revealed(*of, args) else { return No };
                let mut inner = Types::new(self.sigs);
                let actual = inner.known(&h[*i as usize]);
                if actual == ERR || inner.blocked || !matches!(inner.auto_answer(actual, need), Yes(_)) { return No }
                for sym in inner.all_uses() { self.used_indirectly(sym) }
                continue;
            }
            let Some(s) = self.as_struct(t) else { return No };
            if s.proven.get() & need != 0 { continue }
            if s.object {
                if s.markers & need == 0 && !self.asked_for(s.sym).iter().any(|&of| self.auto_trait(of) == need) { return No }
                continue;
            }
            if s.state != State::Done { self.needs(s); return Wait }
            // Once there is an `impl` for a type, what is in it does not matter.
            if s.closure.is_none() && let Some(found) = self.marked(t, need) {
                let Some(more) = found else { return No };
                pending.extend(more);
                continue;
            }
            if let Some(i) = s.closure {
                // Rechecked by flow after recording the actual captures.
                if self.closures[i as usize].kind.is_none() { stable = false }
            } else if is_std(s.sym) {
                match self.sigs.name(s.sym) {
                    "AssertUnwindSafe" | "Mutex" | "RwLock" | "SyncOnce" | "Condvar" | "Barrier" if need >= UNWIND => continue,
                    "AssertUnwindSafe" => { pending.push((s.args[0], need)); continue }
                    "Arc" | "Rc" | "ArcWeak" | "Weak" if need >= UNWIND => { pending.push((s.args[0], REF_UNWIND)); continue }
                    "Cell" | "RefCell" | "UnsafeCell" | "OnceCell" | "LazyCell" if need == UNWIND => { pending.extend(s.args.iter().map(|t| (*t, need))); continue }
                    "OnceLock" | "LazyLock" if need >= UNWIND => { pending.extend(s.args.iter().map(|t| (*t, need))); pending.push((s.args[0], REF_UNWIND)); continue }
                    "Sender" | "Receiver" | "SyncSender" if need >= UNWIND => continue,
                    "JoinHandle" | "ScopedJoinHandle" | "Scope" if need >= UNWIND => return No,
                    "Empty" | "AtomicPtr" | "JoinHandle" | "Scope" | "ScopedJoinHandle" | "Thread" | "LocalKey" => continue,
                    // More than one thread gets to what is in these.
                    "Arc" | "ArcWeak" => { pending.extend([(s.args[0], SEND), (s.args[0], SYNC)]); continue }
                    "RwLock" | "OnceLock" | "LazyLock" if need == SYNC => { pending.extend([(s.args[0], SEND), (s.args[0], SYNC)]); pending.extend(s.args.get(1).map(|f| (*f, SEND))); continue }
                    // One at a time, whichever that is.
                    "Mutex" | "Sender" | "SyncSender" => { pending.push((s.args[0], SEND)); continue }
                    "Receiver" | "RwLock" | "OnceLock" | "LazyLock" if need == SEND => { pending.extend(s.args.iter().map(|t| (*t, SEND))); continue }
                    // Whoever has locked it is who lets go of it.
                    "MutexGuard" | "RwLockReadGuard" | "RwLockWriteGuard" | "MappedGuard" if need == SYNC => { pending.push((s.args[0], SYNC)); continue }
                    "StdinLock" if need == SYNC => continue,
                    // These handles own their descriptors or wrap owned data.
                    // Args and Vars deliberately remain non-Send and non-Sync.
                    "OffsetError" | "ErrorKind" | "BufReader" | "Cursor" | "IntoInnerError" | "IoBytes" |
                    "IoChain" | "IoEmpty" | "IoRepeat" | "IoSplit" | "IoTake" | "Sink" | "Stderr" |
                    "DirBuilder" | "DirEntry" | "File" | "FileType" | "JoinPathsError" | "Metadata" | "OpenOptions" | "OsStr" |
                    "Path" | "PathBuf" | "PathDisplay" | "Permissions" | "ReadDir" | "SplitPaths" | "Duration" | "SystemTime" |
                    "SystemTimeError" | "Instant" | "TryFromFloatSecsError" | "FloatSecsKind" |
                    "Command" | "Child" | "ChildStdin" | "ChildStdout" | "ChildStderr" |
                    "ExitCode" | "ExitStatus" | "Stdio" | "Output" => {}
                    "ManuallyDrop" | "MaybeUninit" | "SeekFrom" | "FnPointer" | "PrefixComponent" | "Component" | "Components" | "PathIter" | "StripPrefixError" | "Ancestors"
                    | "HashIterMut" | "HashIntoIter" => {}
                    "Cell" | "RefCell" | "UnsafeCell" | "OnceCell" | "LazyCell" if need == SEND => {}
                    "TypeId" | "ThreadId" | "Builder" | "Condvar" | "SyncOnce" | "OnceState" | "Barrier" | "BarrierWaitResult" | "WaitTimeoutResult" | "PoisonError" | "TryLockError" | "AccessError"
                    | "SendError" | "TrySendError" | "RecvError" | "TryRecvError" | "RecvTimeoutError" | "ChannelIter" | "ChannelTryIter" | "ChannelIntoIter" => {}
                    "AddrKind" | "AddrParseError" | "Incoming" | "OneSocketAddr" | "IpAddr" | "Ipv4Addr" | "Ipv6Addr" |
                    "Shutdown" | "SocketAddr" | "SocketAddrV4" | "SocketAddrV6" |
                    "TcpListener" | "TcpStream" | "UdpSocket" => {}
                    "PhantomData" | "Box" => { pending.push((s.args[0], need)); continue }
                    "Discriminant" => continue,
                    // Library storage often uses integers in place of Rust's
                    // pointers. Only audited types may inherit from their fields.
                    "Alignment" | "Ancestors" | "ArrayIter" | "BoxedArrayIter" | "AtomicBool" | "AtomicI16" | "AtomicI32" | "AtomicI64" | "AtomicI8" |
                    "AtomicIsize" | "AtomicOrdering" | "AtomicU16" | "AtomicU32" | "AtomicU64" | "AtomicU8" |
                    "AtomicUsize" | "BTreeDifference" | "BTreeEntry" | "BTreeExtractIf" | "BTreeSetExtractIf" | "BuildHasherDefault" | "BTreeIntersection" | "BTreeIntoIter" |
                    "BTreeIter" | "BTreeIterMut" | "BTreeMap" | "BTreeOccupied" | "BTreeRange" | "BTreeRangeMut" |
                    "BTreeSet" | "BTreeSetRange" | "BTreeSymmetricDifference" | "BTreeUnion" | "BTreeVacant" | "Beside"
                    | "BinaryHeap" | "BorrowError" | "BorrowMutError" | "Bound" | "BufWriter" | "Bytes" | "Chain" |
                    "CharEscapeDebug" | "CharEscapeDefault" | "CharEscapeUnicode" |
                    "CharIndices" | "CharTryFromError" | "Chars" | "ArrayWindows" | "ChunkBy" | "ChunkByMut" | "TryReserveError" | "TryReserveErrorKind" | "Component" | "BTreeKeys" | "BTreeValues" | "BTreeValuesMut" | "BTreeIntoKeys" | "BTreeIntoValues" | "BTreeSetIter" | "BTreeSetIntoIter" | "HashIterMut" | "HashIntoIter" | "HashKeys" | "HashValues" | "HashValuesMut" | "HashIntoKeys" | "HashIntoValues" | "HashSetIter" | "HashSetIntoIter" | "Components" | "PathIter" | "PathPrefix" | "PrefixComponent" | "StripPrefixError" | "SeekFrom" | "GetDisjointMutError" | "Chunks" | "ChunksExact" | "ChunksExactMut" | "ChunksMut" | "Cloned" | "ControlFlow" |
                    "Copied" | "Cow" | "Cycle" | "DefaultHasher" | "DequeDrain" | "DequeIntoIter" | "DequeIter" |
                    "DequeIterMut" | "Drain" | "DrainText" | "Enumerate" | "EscapeAscii" | "ExtractIf" | "Filter" | "FilterMap" | "FlatMap" |
                    "Flatten" | "FmtError" | "FpCategory" | "FromFn" | "FromUtf8Error" | "FromUtf16Error" | "FromUtf16ErrorKind" | "DecodeUtf16" | "DecodeUtf16Error" | "EncodeUtf16" | "EscapeByte" | "Fuse" | "HashDifference" | "HashDrain" |
                    "HashEntry" | "HashExtractIf" | "HashIndex" | "HashIter" | "HashSetExtractIf" | "RandomState" | "HashIntersection" | "HashMap" | "HashOccupied" | "HashSet" |
                    "HashSetDrain" | "HashSymmetricDifference" | "HashUnion" | "HashVacant" | "HeapIntoIter" | "HeapIter" | "HeapDrain" | "Infallible" | "Inspect" | "IntErrorKind" |
                    "IntoIter" | "LinkedList" | "LinkedIter" | "LinkedIterMut" | "LinkedIntoIter" | "IoError" | "IoLines" | "Iter" | "IterMut" | "LazyState" | "LineWriter" | "Lines" | "Map" | "MapWhile" |
                    "MatchIndices" | "Matches" | "NonZero" |
                    "Once" | "OptionIter" | "OptionIterMut" | "OptionIntoIter" | "ResultIter" | "ResultIterMut" | "ResultIntoIter" | "OnceWith" | "Ordering" | "OsString" | "Overflow" | "PeekMut"
                    | "Peekable" | "RChunks" | "RChunksExact" | "RChunksExactMut" | "RChunksMut" | "RMatchIndices" | "RMatches" | "RSplit" | "RSplitN" | "RSplitTerminator" | "Range" | "RangeFrom" | "RangeFull" |
                    "RangeInclusive" | "RangeTo" | "RangeToInclusive" | "Repeat" | "RepeatN" | "RepeatWith" | "Rev" |
                    "Reverse" | "Saturating" | "Scan" | "Skip" | "SkipWhile" | "SliceRSplit" | "SliceRSplitMut" | "SliceRSplitN" | "SliceRSplitNMut" | "SliceSplit" | "SliceSplitInclusive" | "SliceSplitInclusiveMut" | "SliceSplitMut" | "SliceSplitN" | "SliceSplitNMut" | "Splice" | "Split" | "SplitTerminator" | "SplitInclusive" | "SplitAsciiWhitespace" | "SplitN" | "SplitWhitespace" | "Stdin" |
                    "Stdout" | "StepBy" | "StrEscapeDebug" | "StrEscapeDefault" | "StrEscapeUnicode" | "Successors" | "Take" | "TakeWhile" | "TextError" | "ToLowercase" |
                    "ToUppercase" | "TryFromCharError" | "TypeId" | "TryFromIntError" | "TryFromSliceError" | "Utf8Error" |
                    "Utf8Chunk" | "Utf8Chunks" | "VarError" | "VecDeque" | "Walk" | "Windows" | "Wrapping" | "Zip" => {}
                    _ => return No,
                }
            }
            pending.extend(self.fields_of(s).iter().map(|f| (f.ty, need)));
        }
        if stable {
            for (t, bit) in seen {
                if let Some(s) = self.as_struct(t) { s.proven.set(s.proven.get() | bit) }
            }
        }
        Yes(Reason::Built)
    }
}
