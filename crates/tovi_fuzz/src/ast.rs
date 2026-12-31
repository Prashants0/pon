//! The program tree the tools generate, edit and shrink, and its printer.
//!
//! Functions, structs, fields and constants are known by number everywhere, and only the
//! printer looks up names. So renaming one is a change in one place.
use crate::util::Rng;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Ty {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    I128,
    U128,
    Isize,
    Usize,
    F32,
    F64,
    Bool,
    Unit,
    /// Number of a `Struct`, which may be an enum.
    S(u32),
    /// Element type and length, made by `arr`.
    A(&'static (Ty, usize)),
    Char,
    /// `&'static str`
    Text,
    /// `String`
    Str,
    /// `Vec`, made by `vec_of`.
    V(&'static Ty),
    /// A reference, made by `refer`. The type is what `Param::ty` would say.
    R(&'static (Ty, Mode)),
    /// `Option`, made by `option`.
    O(&'static Ty),
    /// `Result`, made by `result`.
    Re(&'static (Ty, Ty)),
    /// A tuple, made by `tuple`.
    T(&'static Vec<Ty>),
    /// What `parse` answers when it fails: index into `FAILS`.
    Fail(u8),
}
pub const FAILS: [&str; 3] = ["std::num::ParseIntError", "std::num::ParseFloatError", "std::str::ParseBoolError"];
pub const INTS: [Ty; 12] = [Ty::I32, Ty::U32, Ty::I64, Ty::U64, Ty::Usize, Ty::I8, Ty::U8, Ty::I16, Ty::U16, Ty::Isize, Ty::I128, Ty::U128];

type Kept<T> = Mutex<Option<HashSet<&'static T>>>;
/// Parts of types are kept forever, so that types stay plain values; there are few.
fn keep<T: Eq + std::hash::Hash>(all: &Kept<T>, t: T) -> &'static T {
    let mut all = all.lock().unwrap();
    let all = all.get_or_insert_default();
    all.get(&t).copied().unwrap_or_else(|| {
        let t: &'static T = Box::leak(Box::new(t));
        all.insert(t);
        t
    })
}
pub fn arr(e: Ty, n: usize) -> Ty {
    static ALL: Kept<(Ty, usize)> = Mutex::new(None);
    Ty::A(keep(&ALL, (e, n)))
}
pub fn vec_of(e: Ty) -> Ty {
    static ALL: Kept<Ty> = Mutex::new(None);
    Ty::V(keep(&ALL, e))
}
pub fn option(t: Ty) -> Ty {
    static ALL: Kept<Ty> = Mutex::new(None);
    Ty::O(keep(&ALL, t))
}
pub fn result(t: Ty, e: Ty) -> Ty {
    static ALL: Kept<(Ty, Ty)> = Mutex::new(None);
    Ty::Re(keep(&ALL, (t, e)))
}
pub fn tuple(t: Vec<Ty>) -> Ty {
    static ALL: Kept<Vec<Ty>> = Mutex::new(None);
    Ty::T(keep(&ALL, t))
}
/// Numbers of the variants that Rust brings along, and of their only part.
pub const NONE: u32 = u32::MAX;
pub const SOME: u32 = u32::MAX - 1;
pub const OK: u32 = u32::MAX - 2;
pub const ERR: u32 = u32::MAX - 3;
pub const INNER: u32 = u32::MAX - 4;
/// The parts of a tuple count down from here.
pub const FIRST: u32 = u32::MAX - 16;
/// Which part of a tuple this is.
pub fn nth(field: u32) -> Option<usize> {
    (field <= FIRST && field > FIRST - 100).then(|| (FIRST - field) as usize)
}
/// The type of a parameter or variable with this mode.
pub fn refer(t: Ty, mode: Mode) -> Ty {
    static ALL: Kept<(Ty, Mode)> = Mutex::new(None);
    if mode == Mode::Val { t } else { Ty::R(keep(&ALL, (t, mode))) }
}

impl Ty {
    /// Names of the types without parts.
    pub fn name(self) -> &'static str {
        match self {
            Ty::I8 => "i8",
            Ty::U8 => "u8",
            Ty::I16 => "i16",
            Ty::U16 => "u16",
            Ty::I32 => "i32",
            Ty::U32 => "u32",
            Ty::I64 => "i64",
            Ty::U64 => "u64",
            Ty::I128 => "i128",
            Ty::U128 => "u128",
            Ty::Isize => "isize",
            Ty::Usize => "usize",
            Ty::F32 => "f32",
            Ty::F64 => "f64",
            Ty::Bool => "bool",
            Ty::Unit => "()",
            Ty::S(_) => "struct",
            Ty::A(_) => "array",
            Ty::Char => "char",
            Ty::Text => "&'static str",
            Ty::Str => "String",
            Ty::V(_) => "vector",
            Ty::R(_) => "reference",
            Ty::O(_) => "Option",
            Ty::Re(_) => "Result",
            Ty::T(_) => "tuple",
            Ty::Fail(k) => FAILS[k as usize],
        }
    }
    pub fn is_int(self) -> bool {
        INTS.contains(&self)
    }
    pub fn is_float(self) -> bool {
        matches!(self, Ty::F32 | Ty::F64)
    }
    /// Types with parts, or that own memory.
    pub fn big(self) -> bool {
        matches!(self, Ty::S(_) | Ty::A(_) | Ty::Str | Ty::V(_)) || self.made()
    }
    /// Types of values that patterns take apart and that nobody declared.
    pub fn made(self) -> bool {
        matches!(self, Ty::O(_) | Ty::Re(_) | Ty::T(_) | Ty::Fail(_))
    }
    /// How many lifetimes stand in it when it is written. `'static` counts as well.
    fn lives(self) -> usize {
        match self {
            Ty::Text => 1,
            Ty::O(t) => t.lives(),
            Ty::Re(r) => r.0.lives() + r.1.lives(),
            Ty::T(t) => t.iter().map(|t| t.lives()).sum(),
            t => t.item().map_or(0, Ty::lives),
        }
    }
    /// Its parts, as `refer` takes them.
    pub fn split(self) -> (Ty, Mode) {
        if let Ty::R(r) = self { *r } else { (self, Mode::Val) }
    }
    /// An `Option`, `Result` or tuple with references in it: Tovi refuses `&mut` to it, through which other
    /// references could be put there. In a list or a struct they last forever.
    pub fn refers(self) -> bool {
        let inside = |t: Ty| t == Ty::Text || t.refers();
        match self {
            Ty::O(t) => inside(*t),
            Ty::Re(r) => inside(r.0) || inside(r.1),
            Ty::T(t) => t.iter().any(|t| inside(*t)),
            _ => false,
        }
    }
    /// Whether a struct or enum is somewhere in it.
    pub fn named(self) -> bool {
        match self {
            Ty::S(_) => true,
            Ty::O(t) => t.named(),
            Ty::Re(r) => r.0.named() || r.1.named(),
            Ty::T(t) => t.iter().any(|t| t.named()),
            t => t.item().is_some_and(Ty::named),
        }
    }
    pub fn textual(self) -> bool {
        matches!(self, Ty::Str | Ty::Text)
    }
    /// Type of the elements of an array or vector.
    pub fn item(self) -> Option<Ty> {
        match self {
            Ty::A(a) => Some(a.0),
            Ty::V(t) => Some(*t),
            _ => None,
        }
    }
    pub fn signed(self) -> bool {
        matches!(self, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::I128 | Ty::Isize)
    }
    pub fn bits(self) -> u32 {
        match self {
            Ty::I8 | Ty::U8 => 8,
            Ty::I16 | Ty::U16 => 16,
            Ty::I32 | Ty::U32 => 32,
            Ty::I128 | Ty::U128 => 128,
            _ => 64,
        }
    }
    pub fn min(self) -> i128 {
        if self.signed() { if self == Ty::I128 { i128::MIN } else { -(1i128 << (self.bits() - 1)) } } else { 0 }
    }
    pub fn max(self) -> i128 {
        if matches!(self, Ty::I128 | Ty::U128) { i128::MAX } else { (1i128 << (self.bits() - self.signed() as u32)) - 1 }
    }
    pub fn max_u128(self) -> u128 {
        if self == Ty::U128 { u128::MAX } else { self.max() as u128 }
    }
    /// Keep the low bits, as `as` and the wrapping methods do.
    pub fn wrap(self, v: i128) -> i128 {
        if self.bits() == 128 { return v }
        let m = v & ((1i128 << self.bits()) - 1);
        if self.signed() && m >> (self.bits() - 1) == 1 { m - (1i128 << self.bits()) } else { m }
    }
    /// The type with `f` applied to its innermost element type and to all that is around it.
    pub fn map(self, f: &dyn Fn(Ty) -> Ty) -> Ty {
        match self {
            Ty::A(a) => f(arr(a.0.map(f), a.1)),
            Ty::V(t) => f(vec_of(t.map(f))),
            Ty::R(r) => f(refer(r.0.map(f), r.1)),
            Ty::O(t) => f(option(t.map(f))),
            Ty::Re(r) => f(result(r.0.map(f), r.1.map(f))),
            Ty::T(t) => f(tuple(t.iter().map(|t| t.map(f)).collect())),
            t => f(t),
        }
    }
}

/// A variable name, as an index into an endless list of names.
pub type Var = u16;
pub const SELF: Var = u16::MAX;
const NAMES: [&str; 24] = [
    "a", "b", "x", "y", "acc", "n1", "_u", "iff", "truex", "i32x", "loop_", "r", "whiled", "mut_", "asx", "O0", "u32_", "fnn", "letter", "z9", "_0", "q",
    "breaks", "e1",
];
pub fn var_name(v: Var) -> String {
    if v == SELF {
        return "self".into();
    }
    let (i, n) = (v as usize % NAMES.len(), v as usize / NAMES.len());
    if n == 0 { NAMES[i].into() } else { format!("{}{n}", NAMES[i]) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    And,
    Or,
    Xor,
    Shl,
    Shr,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
}
pub const CMP: [Op; 6] = [Op::Eq, Op::Ne, Op::Lt, Op::Le, Op::Gt, Op::Ge];

impl Op {
    pub fn text(self) -> &'static str {
        use Op::*;
        match self {
            Add => "+",
            Sub => "-",
            Mul => "*",
            Div => "/",
            Rem => "%",
            And => "&",
            Or => "|",
            Xor => "^",
            Shl => "<<",
            Shr => ">>",
            Eq => "==",
            Ne => "!=",
            Lt => "<",
            Le => "<=",
            Gt => ">",
            Ge => ">=",
            AndAnd => "&&",
            OrOr => "||",
        }
    }
    pub fn prec(self) -> u8 {
        use Op::*;
        match self {
            Mul | Div | Rem => 9,
            Add | Sub => 8,
            Shl | Shr => 7,
            And => 6,
            Xor => 5,
            Or => 4,
            Eq | Ne | Lt | Le | Gt | Ge => 3,
            AndAnd => 2,
            OrOr => 1,
        }
    }
}

/// Constants that belong to a type: `MAX` and `MIN` of every number type, then f64's own.
pub const KNOWN: [&str; 8] = ["MAX", "MIN", "INFINITY", "NEG_INFINITY", "NAN", "EPSILON", "PI", "E"];
/// The f64 methods; the last two take an argument.
pub const MATH: [&str; 15] = ["sqrt", "abs", "floor", "ceil", "trunc", "round", "sin", "cos", "tan", "exp", "ln", "log2", "log10", "powf", "atan2"];

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Conv {
    #[default]
    Plain,
    Debug,
    /// `x`, `X`, `b` or `o`
    Radix(char),
}
/// What stands after the `:` in `{:*>+08.2}`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Fmt {
    pub kind: Conv,
    pub fill: Option<char>,
    /// `<`, `^` or `>`
    pub align: Option<char>,
    pub plus: bool,
    /// `#`
    pub alt: bool,
    pub zero: bool,
    pub width: Option<u8>,
    pub digits: Option<u8>,
}
impl Fmt {
    pub fn new(kind: Conv) -> Fmt {
        Fmt { kind, ..Fmt::default() }
    }
    fn text(&self) -> String {
        let mut s = String::from(":");
        if let Some(a) = self.align {
            s.extend(self.fill);
            s.push(a);
        }
        s.extend([(self.plus, '+'), (self.alt, '#'), (self.zero, '0')].iter().filter(|x| x.0).map(|x| x.1));
        s.extend(self.width.map(|w| w.to_string()));
        s.extend(self.digits.map(|w| format!(".{w}")));
        match self.kind {
            Conv::Plain => {}
            Conv::Debug => s.push('?'),
            Conv::Radix(c) => s.push(c),
        }
        if s == ":" { String::new() } else { s }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text(String),
    Arg(Expr, Fmt),
    Name(Var, Fmt),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Iter {
    Range(Box<Range>),
    /// `for x in v`, which takes the array or vector.
    Each(Box<Expr>),
    /// The elements by reference: index into `REFS`, the place, and the name of the number
    /// when `.enumerate()` follows.
    Refs(u8, Box<Expr>, Option<Var>),
    /// `s.chars()` and the like: method, text and argument, name of the first half of a pair.
    Text(&'static str, Vec<Expr>, Option<Var>),
}
/// How `Iter::Refs` is written. The odd ones change the elements.
pub const REFS: [(&str, &str); 4] = [("&", ""), ("&mut ", ""), ("", ".iter()"), ("", ".iter_mut()")];

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub from: Expr,
    pub to: Expr,
    /// `..=`
    pub closed: bool,
    pub rev: bool,
    pub step: Option<Expr>,
}

/// Where a print macro writes, and whether it ends the line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct To {
    pub line: bool,
    pub err: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Pat {
    Wild,
    /// `mode` is what the name becomes: a value or a reference to it. `word` asks for `ref` or `ref mut`,
    /// where the pattern alone would not make it one.
    Bind { v: Var, mode: Mode, word: bool, mutable: bool, sub: Option<Box<Pat>> },
    /// A number, character, bool or text.
    Lit(Box<Expr>),
    Const(u32),
    /// `a..=b`; the flag means `..=`.
    Range(Option<Box<Expr>>, Option<Box<Expr>>, bool),
    /// Struct or variant, and the parts that are looked at. The others become `_` or `..`.
    Parts(u32, Vec<(u32, Pat)>),
    Tuple(Vec<Pat>),
    Or(Vec<Pat>),
    /// `&p`
    Ref(Box<Pat>),
}
impl Pat {
    /// Call `f` on this pattern and those inside it.
    pub fn walk(&mut self, f: &mut dyn FnMut(&mut Pat)) {
        f(self);
        match self {
            Pat::Bind { sub: Some(p), .. } | Pat::Ref(p) => p.walk(f),
            Pat::Parts(_, v) => v.iter_mut().for_each(|p| p.1.walk(f)),
            Pat::Tuple(v) | Pat::Or(v) => v.iter_mut().for_each(|p| p.walk(f)),
            _ => {}
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub pat: Pat,
    pub guard: Option<Expr>,
    pub body: Expr,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// `suffix` says whether the type is written; `style` picks base and underscores.
    /// For F64 `v` holds the bits.
    Lit { v: u128, ty: Ty, suffix: bool, style: u8 },
    Bool(bool),
    Unit,
    /// A variable. For a reference parameter it stands for the reference or for what it
    /// refers to, whichever Rust makes of it there.
    Var(Var),
    Const(u32),
    /// `i32::MAX`, `f64::consts::PI`; the number is an index into `KNOWN`.
    Known(Ty, u8),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Deref(Box<Expr>),
    Ref(bool, Box<Expr>),
    Field(Box<Expr>, u32),
    Index(Box<Expr>, Box<Expr>),
    Len(Box<Expr>),
    Clone(Box<Expr>),
    /// Fields in the order they are written.
    New(u32, Vec<(u32, Expr)>),
    /// Element type and elements.
    Arr(Ty, Vec<Expr>),
    Repeat(Ty, Box<Expr>, usize),
    Char(char, u8),
    Text(String, u8),
    /// A vector of these elements. `how` picks a way to write it. With `typed` an empty one says what its
    /// elements would be.
    VecOf { ty: Ty, items: Vec<Expr>, how: u8, typed: bool },
    /// `vec![v; n]`
    VecRep(Ty, Box<Expr>, Box<Expr>),
    /// `v[a..b]`; the flag means `..=`.
    Sub(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>, bool),
    /// A method of the library with its receiver first. `+=` on a String is one of them.
    Meth(&'static str, Vec<Expr>),
    /// `String::new` and its sisters.
    Make(&'static str, Vec<Expr>),
    Format(Vec<Part>),
    Bin(Op, Box<Expr>, Box<Expr>),
    /// `wrapping_add`, `wrapping_sub`, `wrapping_mul`
    Wrap(Op, Box<Expr>, Box<Expr>),
    /// Index into `MATH`.
    Math(u8, Box<Expr>, Option<Box<Expr>>),
    Cast(Box<Expr>, Ty),
    /// For a method the first argument is the receiver, with the `&` that Rust adds by itself.
    Call(u32, Vec<Expr>),
    Block(Block),
    /// The last part is a `Block` or another `If`.
    If(Box<Expr>, Block, Option<Box<Expr>>),
    Loop(Block),
    While(Box<Expr>, Block),
    For(Var, Iter, Block),
    Break(Option<Box<Expr>>),
    Continue,
    Return(Option<Box<Expr>>),
    /// Place and value.
    Assign(Box<Expr>, Box<Expr>),
    OpAssign(Op, Box<Expr>, Box<Expr>),
    Print(To, Vec<Part>),
    /// The parts are the message; none if empty.
    Assert(Box<Expr>, Vec<Part>),
    AssertCmp(bool, Box<Expr>, Box<Expr>, Vec<Part>),
    Panic(Vec<Part>),
    /// `std::process::exit`
    Exit(Box<Expr>),
    /// A variant with its parts, in the order they are written. `typed` tells the type of what the parts do
    /// not show: `None::<i32>`, or a variable with that type.
    Variant { ty: Ty, id: u32, parts: Vec<(u32, Expr)>, typed: bool },
    Tuple(Vec<Expr>),
    Match(Box<Expr>, Vec<Arm>),
    /// `let p = e` as the condition of `if` and `while`, alone or between `&&`.
    Let(Pat, Box<Expr>),
    /// `matches!`, with a guard perhaps.
    Matches(Box<Expr>, Pat, Option<Box<Expr>>),
    /// `e?`
    Try(Box<Expr>),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Let { v: Var, mutable: bool, ty: Ty, typed: bool, init: Option<Expr> },
    /// `let p = e;`, with the block of an `else` perhaps.
    Split(Pat, Expr, Option<Expr>),
    /// The flag asks for a `;` after an `if`, loop or block that does not need one.
    Expr(Expr, bool),
    Comment(String),
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Val,
    Ref,
    Mut,
    /// `&[T]` and `&mut [T]`; the parameter's type is then the element type.
    Slice,
    SliceMut,
    /// `&str`; the type is then `Text`.
    Str,
}
impl Mode {
    /// `&mut` of any kind.
    pub fn writes(self) -> bool {
        matches!(self, Mode::Mut | Mode::SliceMut)
    }
    pub fn slice(self) -> bool {
        matches!(self, Mode::Slice | Mode::SliceMut)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    /// `SELF` makes the function a method.
    pub v: Var,
    pub ty: Ty,
    pub mutable: bool,
    pub mode: Mode,
    /// A reference in the result borrows from it.
    pub tied: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Func {
    pub id: u32,
    pub name: String,
    /// The struct whose `impl` holds it, and which of its `impl` blocks.
    pub owner: Option<(u32, u8)>,
    pub params: Vec<Param>,
    pub ret: Ty,
    pub body: Block,
    /// The first parameter that is not `self` counts down to zero, bounding the recursion.
    pub rec: bool,
    /// Text before `fn`, such as `#[inline] pub `.
    pub head: String,
    /// Printing order in the file.
    pub key: u32,
}

impl Func {
    pub fn method(&self) -> bool {
        self.params.first().is_some_and(|p| p.v == SELF)
    }
    /// Index of the parameter that counts down.
    pub fn counter(&self) -> Option<usize> {
        self.rec.then_some(self.method() as usize)
    }
    /// Whether the result would borrow from the same parameters if no lifetime were written.
    fn plain_lifetimes(&self) -> bool {
        let own = self.params.iter().filter(|p| p.tied).count() == 1;
        if self.params.first().is_some_and(|p| p.v == SELF && p.mode != Mode::Val) {
            return own && self.params[0].tied;
        }
        own && self.params.iter().map(|p| (p.mode != Mode::Val) as usize + p.ty.lives() * (p.mode != Mode::Str) as usize).sum::<usize>() == 1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub id: u32,
    pub name: String,
    pub ty: Ty,
    pub public: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Derives {
    pub clone: bool,
    pub copy: bool,
    pub debug: bool,
    pub eq: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Plain,
    Tuple,
    Named,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub id: u32,
    pub name: String,
    pub shape: Shape,
    pub fields: Vec<Field>,
    /// `A = 3`
    pub number: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Struct {
    pub id: u32,
    pub name: String,
    pub fields: Vec<Field>,
    /// If there are any it is an enum.
    pub variants: Vec<Variant>,
    pub derives: Derives,
    pub key: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Const {
    pub id: u32,
    pub name: String,
    pub ty: Ty,
    pub value: Expr,
    pub key: u32,
}

/// Declarations and functions, plus one or more alternative bodies for `main`.
#[derive(Clone, Debug, PartialEq)]
pub struct Prog {
    /// A struct uses only structs before it.
    pub structs: Vec<Struct>,
    pub consts: Vec<Const>,
    /// Array and vector types the generator likes to use.
    pub arrays: Vec<Ty>,
    pub fns: Vec<Func>,
    pub mains: Vec<Block>,
    /// Seed for comments and extra parentheses; 0 prints plainly.
    pub style: u64,
    /// The next unused number for an item or a field.
    pub next: u32,
}

impl Struct {
    pub fn all_fields(&self) -> impl Iterator<Item = &Field> {
        self.fields.iter().chain(self.variants.iter().flat_map(|v| &v.fields))
    }
    /// What `as` makes of each variant.
    pub fn number(&self, variant: usize) -> i64 {
        let (at, first) = self.variants[..=variant].iter().enumerate().rev().find_map(|(i, v)| Some((i, v.number?))).unwrap_or((0, 0));
        first + (variant - at) as i64
    }
}

impl Expr {
    pub fn block_like(&self) -> bool {
        matches!(self, Expr::Match(..) | Expr::Block(_) | Expr::If(..) | Expr::Loop(_) | Expr::While(..) | Expr::For(..))
    }
    pub fn lit(v: u128, ty: Ty) -> Expr {
        Expr::Lit { v, ty, suffix: true, style: 0 }
    }
    /// Whether it names a place in memory rather than making a value.
    pub fn is_place(&self) -> bool {
        match self {
            Expr::Var(_) | Expr::Deref(_) => true,
            Expr::Field(a, _) | Expr::Index(a, _) => a.is_place(),
            _ => false,
        }
    }
    /// A condition that binds names, around which no parentheses may stand.
    pub fn binds(&self) -> bool {
        match self {
            Expr::Let(..) => true,
            Expr::Bin(Op::AndAnd, a, b) => a.binds() || b.binds(),
            _ => false,
        }
    }
    fn prec(&self) -> u8 {
        match self {
            Expr::Bin(op, ..) => op.prec(),
            Expr::Cast(..) => 10,
            Expr::Neg(_) | Expr::Not(_) | Expr::Deref(_) | Expr::Ref(..) => 11,
            Expr::Break(_) | Expr::Return(_) | Expr::Assign(..) | Expr::OpAssign(..) | Expr::Continue | Expr::Meth("+=", _) => 0,
            _ => 13,
        }
    }
    /// A struct literal that is not inside brackets: not allowed right after `if` and `while`.
    fn bare_struct(&self) -> bool {
        match self {
            Expr::New(..) => true,
            Expr::Variant { id, parts, .. } => *id < INNER && !parts.is_empty(),
            Expr::Neg(a) | Expr::Not(a) | Expr::Deref(a) | Expr::Ref(_, a) | Expr::Cast(a, _) | Expr::Field(a, _) | Expr::Try(a) => a.bare_struct(),
            Expr::Index(a, _) | Expr::Sub(a, ..) | Expr::Len(a) | Expr::Clone(a) | Expr::Wrap(_, a, _) | Expr::Math(_, a, _) => a.bare_struct(),
            Expr::Call(_, args) | Expr::Meth(_, args) => args.first().is_some_and(Expr::bare_struct),
            Expr::Bin(_, a, b) | Expr::Assign(a, b) | Expr::OpAssign(_, a, b) => a.bare_struct() || b.bare_struct(),
            Expr::Break(Some(a)) | Expr::Return(Some(a)) => a.bare_struct(),
            _ => false,
        }
    }
    /// Call `f` on every direct child expression.
    pub fn children(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        match self {
            Expr::Neg(a) | Expr::Not(a) | Expr::Cast(a, _) | Expr::Deref(a) | Expr::Ref(_, a) | Expr::Exit(a) => f(a),
            Expr::Field(a, _) | Expr::Len(a) | Expr::Clone(a) | Expr::Repeat(_, a, _) | Expr::Math(_, a, None) | Expr::Let(_, a) | Expr::Try(a) | Expr::Matches(a, _, None) => f(a),
            Expr::Matches(a, _, Some(g)) => {
                f(a);
                f(g)
            }
            Expr::Match(a, arms) => {
                f(a);
                for x in arms {
                    x.guard.iter_mut().for_each(&mut *f);
                    f(&mut x.body);
                }
            }
            Expr::Bin(_, a, b) | Expr::Wrap(_, a, b) | Expr::Assign(a, b) | Expr::OpAssign(_, a, b) | Expr::Index(a, b) | Expr::Math(_, a, Some(b)) | Expr::VecRep(_, a, b) => {
                f(a);
                f(b)
            }
            Expr::Sub(a, x, y, _) => [Some(a), x.as_mut(), y.as_mut()].into_iter().flatten().for_each(|e| f(e)),
            Expr::Call(_, args) | Expr::Arr(_, args) | Expr::Meth(_, args) | Expr::Make(_, args) | Expr::VecOf { items: args, .. } | Expr::Tuple(args) => args.iter_mut().for_each(f),
            Expr::New(_, args) | Expr::Variant { parts: args, .. } => args.iter_mut().for_each(|a| f(&mut a.1)),
            Expr::Block(b) | Expr::Loop(b) => b.exprs(f),
            Expr::If(c, t, e) => {
                f(c);
                t.exprs(f);
                if let Some(e) = e {
                    f(e)
                }
            }
            Expr::While(c, b) => {
                f(c);
                b.exprs(f)
            }
            Expr::For(_, i, b) => {
                match i {
                    Iter::Range(r) => {
                        f(&mut r.from);
                        f(&mut r.to);
                        r.step.iter_mut().for_each(&mut *f);
                    }
                    Iter::Each(x) | Iter::Refs(_, x, _) => f(x),
                    Iter::Text(_, args, _) => args.iter_mut().for_each(&mut *f),
                }
                b.exprs(f)
            }
            Expr::Break(Some(a)) | Expr::Return(Some(a)) => f(a),
            Expr::Print(_, parts) | Expr::Format(parts) | Expr::Panic(parts) => part_exprs(parts, f),
            Expr::Assert(a, parts) => {
                f(a);
                part_exprs(parts, f)
            }
            Expr::AssertCmp(_, a, b, parts) => {
                f(a);
                f(b);
                part_exprs(parts, f)
            }
            _ => {}
        }
    }
    /// Call `f` on this expression and everything below it, parents first.
    pub fn walk(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        f(self);
        self.children(&mut |c| c.walk(f));
    }
    /// The same, children first: safe when `f` wraps the expression in another one.
    pub fn walk_up(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        self.children(&mut |c| c.walk_up(f));
        f(self);
    }
}

fn part_exprs(parts: &mut [Part], f: &mut dyn FnMut(&mut Expr)) {
    for p in parts {
        if let Part::Arg(a, _) = p {
            f(a)
        }
    }
}

impl Block {
    pub fn value(e: Expr) -> Block {
        Block { stmts: vec![], tail: Some(Box::new(e)) }
    }
    pub fn stmt(e: Expr) -> Block {
        Block { stmts: vec![Stmt::Expr(e, true)], tail: None }
    }
    /// Expressions directly in this block.
    pub fn exprs(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        for s in &mut self.stmts {
            match s {
                Stmt::Let { init: Some(e), .. } | Stmt::Expr(e, _) | Stmt::Split(_, e, None) => f(e),
                Stmt::Split(_, e, Some(other)) => {
                    f(e);
                    f(other)
                }
                _ => {}
            }
        }
        if let Some(t) = &mut self.tail {
            f(t)
        }
    }
    pub fn walk(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        self.exprs(&mut |e| e.walk(f));
    }
    /// Call `f` on every pattern below.
    pub fn patterns(&mut self, f: &mut dyn FnMut(&mut Pat)) {
        self.blocks(&mut |b| b.stmts.iter_mut().for_each(|s| if let Stmt::Split(p, ..) = s { p.walk(f) }));
        self.walk(&mut |e| match e {
            Expr::Let(p, _) | Expr::Matches(_, p, _) => p.walk(f),
            Expr::Match(_, arms) => arms.iter_mut().for_each(|a| a.pat.walk(f)),
            _ => {}
        });
    }
    /// Call `f` on this block and all blocks inside it.
    pub fn blocks(&mut self, f: &mut dyn FnMut(&mut Block)) {
        f(self);
        self.walk(&mut |e| match e {
            Expr::Block(b) | Expr::Loop(b) | Expr::While(_, b) | Expr::If(_, b, _) | Expr::For(_, _, b) => f(b),
            _ => {}
        });
    }
}

/// How often a value of some type is passed as an integer and as an f64.
type Regs = (usize, usize);

impl Prog {
    pub fn empty() -> Prog {
        Prog { structs: vec![], consts: vec![], arrays: vec![], fns: vec![], mains: vec![], style: 0, next: 1 }
    }
    pub fn id(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
    pub fn get(&self, id: u32) -> Option<&Struct> {
        self.structs.iter().find(|s| s.id == id)
    }
    fn all_fields(&self, t: Ty, flag: impl Fn(&Derives) -> bool + Copy) -> bool {
        match t {
            Ty::S(s) => self.get(s).is_some_and(|s| flag(&s.derives)),
            Ty::A(a) => self.all_fields(a.0, flag),
            Ty::V(t) | Ty::R((t, _)) | Ty::O(t) => self.all_fields(*t, flag),
            Ty::Re(r) => self.all_fields(r.0, flag) && self.all_fields(r.1, flag),
            Ty::T(t) => t.iter().all(|t| self.all_fields(*t, flag)),
            _ => true,
        }
    }
    pub fn copy(&self, t: Ty) -> bool {
        match t {
            Ty::Str | Ty::V(_) | Ty::Fail(_) => false,
            Ty::O(t) => self.copy(*t),
            Ty::Re(r) => self.copy(r.0) && self.copy(r.1),
            Ty::T(t) => t.iter().all(|t| self.copy(*t)),
            Ty::R(r) => !r.1.writes(),
            Ty::A(a) => self.copy(a.0),
            t => self.all_fields(t, |d| d.copy),
        }
    }
    pub fn clone_(&self, t: Ty) -> bool {
        self.all_fields(t, |d| d.clone)
    }
    /// What a value of this type may be: number of the variant, and numbers and types of its parts. For a
    /// struct or tuple there is one, with the number of the struct or 0.
    pub fn choices(&self, t: Ty) -> Vec<(u32, Vec<(u32, Ty)>)> {
        let list = |f: &[Field]| f.iter().map(|f| (f.id, f.ty)).collect();
        match t {
            Ty::O(t) => vec![(NONE, vec![]), (SOME, vec![(INNER, *t)])],
            Ty::Re(r) => vec![(OK, vec![(INNER, r.0)]), (ERR, vec![(INNER, r.1)])],
            Ty::T(t) => vec![(0, t.iter().enumerate().map(|(i, t)| (FIRST - i as u32, *t)).collect())],
            Ty::S(s) => match self.get(s) {
                Some(s) if s.variants.is_empty() => vec![(s.id, list(&s.fields))],
                Some(s) => s.variants.iter().map(|v| (v.id, list(&v.fields))).collect(),
                None => vec![],
            },
            _ => vec![],
        }
    }
    pub fn eq(&self, t: Ty) -> bool {
        self.all_fields(t, |d| d.eq)
    }
    pub fn debug(&self, t: Ty) -> bool {
        self.all_fields(t, |d| d.debug)
    }
    /// Scalars in a value: those that are not f64, and those that are.
    pub fn scalars(&self, t: Ty) -> Regs {
        let sum = |from: Regs, all: &mut dyn Iterator<Item = Ty>| all.map(|t| self.scalars(t)).fold(from, |a, b| (a.0 + b.0, a.1 + b.1));
        match t {
            Ty::Unit => (0, 0),
            Ty::F32 | Ty::F64 => (0, 1),
            Ty::I128 | Ty::U128 => (2, 0),
            // Of an enum all variants count, though some may share.
            Ty::S(s) => self.get(s).map_or((0, 0), |s| sum(((!s.variants.is_empty()) as usize, 0), &mut s.all_fields().map(|f| f.ty))),
            Ty::O(t) => sum((1, 0), &mut [*t].into_iter()),
            Ty::Re(r) => sum((1, 0), &mut [r.0, r.1].into_iter()),
            Ty::T(t) => sum((0, 0), &mut t.iter().copied()),
            Ty::A(a) => {
                let e = self.scalars(a.0);
                (e.0 * a.1, e.1 * a.1)
            }
            Ty::Text => (2, 0),
            Ty::Str | Ty::V(_) => (3, 0),
            Ty::R(r) if matches!(r.1, Mode::Ref | Mode::Mut) => (1, 0),
            Ty::R(_) => (2, 0),
            _ => (1, 0),
        }
    }
    /// Whether Tovi can pass these: at most 8 parameters and 8 + 8 machine arguments.
    pub fn callable(&self, params: &[Param], ret: Ty) -> bool {
        let r = self.scalars(ret);
        let mut n = ((r.0 + r.1 > 1) as usize, 0);
        for p in params {
            let k = match p.mode {
                Mode::Val => match self.scalars(p.ty) {
                    (a, b) if a + b > 4 => (1, 0),
                    k => k,
                },
                Mode::Ref | Mode::Mut => (1, 0),
                Mode::Slice | Mode::SliceMut | Mode::Str => (2, 0),
            };
            n = (n.0 + k.0, n.1 + k.1);
        }
        params.len() <= 8 && n.0 <= 8 && n.1 <= 8
    }
    pub fn walk(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        for x in &mut self.consts {
            x.value.walk(f);
        }
        for x in &mut self.fns {
            x.body.walk(f);
        }
        for m in &mut self.mains {
            m.walk(f);
        }
    }
    pub fn patterns(&mut self, f: &mut dyn FnMut(&mut Pat)) {
        self.fns.iter_mut().map(|x| &mut x.body).chain(&mut self.mains).for_each(|b| b.patterns(f));
    }
    pub fn walk_up(&mut self, f: &mut dyn FnMut(&mut Expr)) {
        for x in &mut self.fns {
            x.body.exprs(&mut |e| e.walk_up(f));
        }
        for m in &mut self.mains {
            m.exprs(&mut |e| e.walk_up(f));
        }
    }
    /// Replace every type written or implied anywhere.
    pub fn map_types(&mut self, f: &dyn Fn(Ty) -> Ty) {
        let g = |t: &mut Ty| *t = t.map(f);
        self.arrays.iter_mut().for_each(g);
        self.structs.iter_mut().for_each(|s| s.fields.iter_mut().chain(s.variants.iter_mut().flat_map(|v| &mut v.fields)).for_each(|x| g(&mut x.ty)));
        self.consts.iter_mut().for_each(|c| g(&mut c.ty));
        for x in &mut self.fns {
            x.params.iter_mut().for_each(|p| g(&mut p.ty));
            g(&mut x.ret);
        }
        self.walk(&mut |e| match e {
            Expr::Lit { ty, .. } | Expr::Known(ty, _) | Expr::Cast(_, ty) | Expr::Arr(ty, _) | Expr::Repeat(ty, ..) | Expr::VecOf { ty, .. } | Expr::VecRep(ty, ..) | Expr::Variant { ty, .. } => g(ty),
            _ => {}
        });
        let bodies = self.fns.iter_mut().map(|x| &mut x.body).chain(&mut self.mains);
        bodies.for_each(|b| {
            b.blocks(&mut |b| {
                for s in &mut b.stmts {
                    if let Stmt::Let { ty, .. } = s {
                        g(ty)
                    }
                }
            })
        });
    }
    /// Every item as text with its number (that of the first function for an `impl` block),
    /// in the order of the file. `main` is number 0.
    pub fn items(&self, which: usize) -> Vec<(u32, String)> {
        let mut p = Printer::new(self, self.style);
        let mut out: Vec<(u32, u32, String)> = vec![];
        let main = p.main("main", &self.mains[which]);
        for s in &self.structs {
            out.push((s.key, s.id, p.strukt(s)));
        }
        for c in &self.consts {
            out.push((c.key, c.id, p.constant(c)));
        }
        let mut fns: Vec<&Func> = self.fns.iter().collect();
        fns.sort_by_key(|f| f.key);
        let mut done = HashSet::new();
        for f in &fns {
            match f.owner {
                None => out.push((f.key, f.id, format!("{ALLOW}{}", p.func(f)))),
                Some(o) if done.insert(o) => {
                    let all: Vec<&Func> = fns.iter().filter(|g| g.owner == Some(o)).copied().collect();
                    out.push((f.key, f.id, format!("{ALLOW}{}", p.implement(o.0, &all))));
                }
                _ => {}
            }
        }
        out.sort_by_key(|x| x.0);
        let mut out: Vec<(u32, String)> = out.into_iter().map(|x| (x.1, x.2)).collect();
        let at = if self.style == 0 { out.len() } else { self.style as usize % (out.len() + 1) };
        out.insert(at, (0, main));
        out
    }
    /// The file given to Tovi: every item, and `main` with body number `which`.
    pub fn text(&self, which: usize) -> String {
        self.items(which).into_iter().map(|x| x.1).collect()
    }
    /// The file given to rustc: all bodies of `main` at once, chosen by an argument,
    /// so one slow compile judges many runs.
    pub fn judge_text(&self) -> String {
        let mut out: String = self.items(0).into_iter().filter(|x| x.0 != 0).map(|x| x.1).collect();
        let mut p = Printer::new(self, self.style);
        for (i, m) in self.mains.iter().enumerate() {
            out.push_str(&p.main(&format!("entry_{i}"), m));
        }
        out.push_str("fn main() {\n    match std::env::args().nth(1).unwrap().as_str() {\n");
        for i in 0..self.mains.len() {
            out.push_str(&format!("        \"{i}\" => entry_{i}(),\n"));
        }
        out + "        _ => unreachable!(),\n    }\n}\n"
    }
}

struct Callee {
    name: String,
    owner: Option<u32>,
    method: bool,
}

/// How a struct or variant is written.
#[derive(Clone)]
struct Maker {
    /// The enum it belongs to, if it is a variant.
    of: Option<u32>,
    shape: Shape,
    fields: Vec<u32>,
}

/// What always fails is there to see that it does, which is an error without this.
pub const ALLOW: &str = "#[allow(arithmetic_overflow, unconditional_panic)]\n";

pub struct Printer {
    r: Rng,
    /// See `Prog::style`.
    style: u64,
    /// Names of structs, fields and constants.
    names: HashMap<u32, String>,
    fns: HashMap<u32, Callee>,
    makers: HashMap<u32, Maker>,
    /// The struct whose `impl` block is being printed.
    here: Option<u32>,
    /// What stands after the `&` in the result of the function being printed.
    life: &'static str,
}

impl Printer {
    pub fn new(p: &Prog, style: u64) -> Printer {
        let mut names: HashMap<u32, String> = p.consts.iter().map(|c| (c.id, c.name.clone())).collect();
        for s in &p.structs {
            names.insert(s.id, s.name.clone());
            names.extend(s.all_fields().map(|f| (f.id, f.name.clone())));
            names.extend(s.variants.iter().map(|v| (v.id, v.name.clone())));
        }
        let ids = |f: &[Field]| f.iter().map(|f| f.id).collect();
        let mut makers: HashMap<u32, Maker> = p.structs.iter().map(|s| (s.id, Maker { of: None, shape: Shape::Named, fields: ids(&s.fields) })).collect();
        for (s, v) in p.structs.iter().flat_map(|s| s.variants.iter().map(move |v| (s, v))) {
            makers.insert(v.id, Maker { of: Some(s.id), shape: v.shape, fields: ids(&v.fields) });
        }
        for (id, name, n) in [(NONE, "None", 0), (SOME, "Some", 1), (OK, "Ok", 1), (ERR, "Err", 1)] {
            names.insert(id, name.into());
            makers.insert(id, Maker { of: None, shape: [Shape::Plain, Shape::Tuple][n], fields: vec![INNER; n] });
        }
        let fns = p.fns.iter().map(|f| (f.id, Callee { name: f.name.clone(), owner: f.owner.map(|o| o.0), method: f.method() })).collect();
        Printer { r: Rng::new(style), style, names, fns, makers, here: None, life: "" }
    }
    /// Spacing depends on nothing but the item itself, so that an edit elsewhere leaves its text as it was.
    fn start(&mut self, id: u32) {
        self.r = Rng::new(self.style ^ (id as u64) << 32);
    }
    fn extra(&mut self, per_mille: usize) -> bool {
        self.style != 0 && self.r.below(1000) < per_mille
    }
    /// A space, sometimes with a comment in it.
    fn sp(&mut self) -> &'static str {
        if self.extra(12) {
            *self.r.pick(&[" /* c */ ", "  ", " /* /* nested */ } \" */ ", "\n        ", " // end \"of line {\n", " /**/ ", "\t"])
        } else {
            " "
        }
    }
    /// An item the program has lost (while shrinking) prints as a name nothing declares.
    fn name(&self, id: u32) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| format!("lost_{id}"))
    }
    fn struct_name(&mut self, id: u32) -> String {
        if self.here == Some(id) && self.extra(500) { "Self".into() } else { self.name(id) }
    }
    fn ty(&mut self, t: Ty) -> String {
        match t {
            Ty::S(s) => self.struct_name(s),
            Ty::A(a) => format!("[{}; {}]", self.ty(a.0), a.1),
            Ty::V(t) => format!("Vec<{}>", self.ty(*t)),
            Ty::R(r) => self.reference(*r, self.life),
            Ty::O(t) => format!("Option<{}>", self.ty(*t)),
            Ty::Re(r) => format!("Result<{}, {}>", self.ty(r.0), self.ty(r.1)),
            Ty::T(t) => {
                let all: Vec<String> = t.iter().map(|t| self.ty(*t)).collect();
                format!("({}{})", all.join(", "), if all.len() == 1 { "," } else { "" })
            }
            t => t.name().into(),
        }
    }
    fn reference(&mut self, (t, mode): (Ty, Mode), life: &str) -> String {
        let t = if mode == Mode::Str { "str".into() } else { self.ty(t) };
        let t = if mode.slice() { format!("[{t}]") } else { t };
        format!("&{life}{}{t}", if mode.writes() { "mut " } else { "" })
    }
    /// The type of a constant or variable, where `&str` is enough.
    fn local_ty(&mut self, t: Ty) -> String {
        if t == Ty::Text && !self.extra(300) { "&str".into() } else { self.ty(t) }
    }
    fn main(&mut self, name: &str, body: &Block) -> String {
        self.start(0);
        format!("{ALLOW}fn {name}() {}\n", self.block(body, 0))
    }
    fn strukt(&mut self, s: &Struct) -> String {
        self.start(s.id);
        let d = s.derives;
        let mut on: Vec<&str> = [("Clone", d.clone), ("Copy", d.copy), ("Debug", d.debug), ("PartialEq", d.eq)].iter().filter(|x| x.1).map(|x| x.0).collect();
        if self.style != 0 {
            self.r.shuffle(&mut on);
        }
        let split = !on.is_empty() && self.extra(100);
        let derive = match on.len() {
            0 => String::new(),
            n if split => format!("#[derive({})]\n#[derive({})]\n", on[..n / 2].join(", "), on[n / 2..].join(", ")),
            _ => format!("#[derive({})]\n", on.join(", ")),
        };
        let head = if self.extra(300) { "pub " } else { "" };
        if !s.variants.is_empty() {
            let all: Vec<String> = s.variants.iter().map(|v| self.variant(v)).collect();
            let comma = if self.extra(500) { "," } else { "" };
            let (open, sep, close) = if self.extra(300) { (" ", ", ", " ") } else { ("\n    ", ",\n    ", "\n") };
            return format!("{derive}{head}enum {} {{{open}{}{comma}{close}}}\n", s.name, all.join(sep));
        }
        let fields: Vec<String> = s.fields.iter().map(|f| format!("{}{}: {}", if f.public { "pub " } else { "" }, f.name, self.ty(f.ty))).collect();
        let body = match (fields.is_empty(), self.extra(500)) {
            (true, _) => "{}".into(),
            (_, true) => format!("{{ {} }}", fields.join(", ")),
            _ => format!("{{\n    {},\n}}", fields.join(",\n    ")),
        };
        format!("{derive}{head}struct {} {body}\n", s.name)
    }
    fn variant(&mut self, v: &Variant) -> String {
        let named = v.shape == Shape::Named;
        let fields: Vec<String> = v.fields.iter().map(|f| if named { format!("{}: {}", f.name, self.ty(f.ty)) } else { self.ty(f.ty) }).collect();
        let fields = fields.join(", ");
        let body = match v.shape {
            Shape::Plain => String::new(),
            Shape::Tuple => format!("({fields})"),
            Shape::Named => format!(" {{ {fields} }}"),
        };
        format!("{}{body}{}", v.name, v.number.map_or(String::new(), |n| format!(" = {n}")))
    }
    /// The name of a struct or variant, as it is written to make or match one.
    fn maker(&mut self, id: u32) -> (String, Maker) {
        let m = self.makers.get(&id).cloned().unwrap_or(Maker { of: None, shape: Shape::Plain, fields: vec![] });
        let name = match m.of {
            Some(s) => format!("{}::{}", self.struct_name(s), self.name(id)),
            None if m.shape == Shape::Named => self.struct_name(id),
            None => self.name(id),
        };
        (name, m)
    }
    /// `{ a: x, b }` with these texts for the fields.
    fn fields(&mut self, all: Vec<(u32, String)>, rest: bool) -> String {
        let mut v = vec![];
        for (f, text) in all {
            let n = self.name(f);
            v.push(if text == n && self.extra(800) { n } else { format!("{n}: {text}") });
        }
        let comma = if !v.is_empty() && !rest && self.extra(100) { "," } else { "" };
        v.extend(rest.then(|| "..".into()));
        if v.is_empty() { " {}".into() } else { format!(" {{ {}{comma} }}", v.join(", ")) }
    }
    /// Without parentheses that nobody needs.
    fn exactly(&mut self, e: &Expr) -> String {
        let style = std::mem::take(&mut self.style);
        let s = self.bare(e, 0);
        self.style = style;
        s
    }
    fn pattern(&mut self, p: &Pat) -> String {
        match p {
            Pat::Wild => "_".into(),
            Pat::Bind { v, mode, word, mutable, sub } => {
                let head = if !word { if *mutable { "mut " } else { "" } } else if mode.writes() { "ref mut " } else { "ref " };
                let sub = sub.as_ref().map_or(String::new(), |p| {
                    let s = self.pattern(p);
                    if matches!(**p, Pat::Or(_)) { format!(" @ ({s})") } else { format!(" @ {s}") }
                });
                format!("{head}{}{sub}", var_name(*v))
            }
            Pat::Lit(e) => self.exactly(e),
            Pat::Const(c) => self.name(*c),
            Pat::Range(x, y, closed) => {
                let mut end = |e: &Option<Box<Expr>>| e.as_ref().map_or(String::new(), |e| self.exactly(e));
                let (x, y) = (end(x), end(y));
                format!("{x}{}{y}", if *closed { "..=" } else { ".." })
            }
            Pat::Tuple(v) => {
                let v: Vec<String> = v.iter().map(|p| self.pattern(p)).collect();
                format!("({}{})", v.join(", "), if v.len() == 1 { "," } else { "" })
            }
            Pat::Or(v) => {
                let v: Vec<String> = v.iter().map(|p| self.pattern(p)).collect();
                v.join(" | ")
            }
            Pat::Ref(p) => {
                let s = self.pattern(p);
                if matches!(**p, Pat::Or(_) | Pat::Range(..)) || s.starts_with("mut ") { format!("&({s})") } else { format!("&{s}") }
            }
            Pat::Parts(id, parts) => {
                let (name, m) = self.maker(*id);
                let mut text = |f: u32| parts.iter().find(|x| x.0 == f).map(|x| self.pattern(&x.1));
                match m.shape {
                    Shape::Plain => name,
                    Shape::Named => {
                        let v = parts.iter().map(|x| (x.0, text(x.0).unwrap())).collect();
                        name + &self.fields(v, parts.len() < m.fields.len())
                    }
                    Shape::Tuple => {
                        let last = m.fields.iter().rposition(|f| parts.iter().any(|x| x.0 == *f)).map_or(0, |i| i + 1);
                        let mut v: Vec<String> = m.fields[..last].iter().map(|f| text(*f).unwrap_or("_".into())).collect();
                        if last < m.fields.len() {
                            v.push(if last + 1 == m.fields.len() && !self.extra(300) { "_" } else { ".." }.into());
                        }
                        format!("{name}({})", v.join(", "))
                    }
                }
            }
        }
    }
    fn constant(&mut self, c: &Const) -> String {
        self.start(c.id);
        let head = if self.extra(200) { "pub " } else { "" };
        format!("{head}const {}: {} ={}{};\n", c.name, self.local_ty(c.ty), self.sp(), self.expr(&c.value, 0, 0))
    }
    fn implement(&mut self, owner: u32, fns: &[&Func]) -> String {
        let name = self.name(owner);
        self.here = Some(owner);
        let body: String = fns.iter().map(|f| self.func(f)).collect();
        self.here = None;
        format!("impl {name} {{\n{body}}}\n")
    }
    fn param(&mut self, p: &Param, life: &str) -> String {
        let m = if p.mutable { "mut " } else { "" };
        if p.v == SELF {
            let sign = if p.mode == Mode::Val { String::new() } else { format!("&{life}") };
            return format!("{sign}{}self", if p.mode == Mode::Mut { "mut " } else { m });
        }
        let t = if p.mode == Mode::Val { self.ty(p.ty) } else { self.reference((p.ty, p.mode), life) };
        format!("{m}{}: {t}", var_name(p.v))
    }
    pub fn func(&mut self, f: &Func) -> String {
        self.start(f.id);
        let borrows = matches!(f.ret, Ty::R(_));
        let named = borrows && (!f.plain_lifetimes() || self.extra(200));
        // The others may have a lifetime of their own.
        let other = named && f.params.iter().any(|p| !p.tied && p.mode != Mode::Val) && self.extra(300);
        let ps: Vec<String> = f.params.iter().map(|p| self.param(p, if p.tied && named { "'a " } else if other { "'b " } else { "" })).collect();
        self.life = if named { "'a " } else { "" };
        let comma = if !ps.is_empty() && self.extra(60) { "," } else { "" };
        let ret = if f.ret == Ty::Unit && !self.extra(100) { String::new() } else { format!("-> {} ", self.ty(f.ret)) };
        self.life = "";
        let lives = if other { "<'a, 'b>" } else if named { "<'a>" } else { "" };
        format!("{}fn {}{lives}({}{comma}) {ret}{}\n", f.head, f.name, ps.join(", "), self.block(&f.body, 0))
    }
    pub fn block(&mut self, b: &Block, ind: usize) -> String {
        if b.stmts.is_empty() {
            match &b.tail {
                None => return "{}".into(),
                Some(t) if !t.block_like() => return format!("{{ {} }}", self.lead(t, ind)),
                _ => {}
            }
        }
        let pad = "    ".repeat(ind + 1);
        let mut s = String::from("{\n");
        for st in &b.stmts {
            s.push_str(&pad);
            match st {
                Stmt::Let { v, mutable, ty, typed, init } => {
                    s.push_str(if *mutable { "let mut " } else { "let " });
                    s.push_str(&var_name(*v));
                    if *typed {
                        s.push_str(&format!(": {}", self.local_ty(*ty)));
                    }
                    if let Some(e) = init {
                        s.push_str(&format!(" ={}{}", self.sp(), self.expr(e, 0, ind + 1)));
                    }
                    s.push(';');
                }
                Stmt::Split(p, e, other) => {
                    let other = other.as_ref().map_or(String::new(), |o| format!(" else {}", self.bare(o, ind + 1)));
                    let e = self.expr(e, if other.is_empty() { 0 } else { 3 }, ind + 1);
                    // `let x = S {} else` could be misread.
                    let e = if !other.is_empty() && e.ends_with('}') { format!("({e})") } else { e };
                    let p = if let Pat::Or(_) = p { format!("({})", self.pattern(p)) } else { self.pattern(p) };
                    s.push_str(&format!("let {p} ={}{e}{other};", self.sp()));
                }
                Stmt::Expr(e, semi) => {
                    s.push_str(&self.lead(e, ind + 1));
                    if *semi || !e.block_like() {
                        s.push(';');
                    }
                }
                Stmt::Comment(c) => s.push_str(c),
                Stmt::Empty => s.push(';'),
            }
            s.push('\n');
        }
        if let Some(t) = &b.tail {
            s.push_str(&format!("{pad}{}\n", self.lead(t, ind + 1)));
        }
        s + &"    ".repeat(ind) + "}"
    }
    /// An expression at the start of a statement, where a leading `if`, loop or
    /// block would end the statement early.
    fn lead(&mut self, e: &Expr, ind: usize) -> String {
        if e.block_like() {
            return self.bare(e, ind);
        }
        let s = self.expr(e, 0, ind);
        // After a macro rustc forgets that a struct literal may stand here.
        let trap = ["{", "match ", "if ", "loop ", "while ", "for "].iter().any(|k| s.starts_with(k)) || ["vec![", "format!(", "matches!("].iter().any(|k| s.starts_with(k)) && s.contains('{');
        if trap { format!("({s})") } else { s }
    }
    /// The expression after `if`, `while` or `in`.
    fn head(&mut self, e: &Expr, ind: usize) -> String {
        let s = self.expr(e, 1, ind);
        if e.bare_struct() && !e.binds() { format!("({s})") } else { s }
    }
    fn expr(&mut self, e: &Expr, min: u8, ind: usize) -> String {
        let s = self.bare(e, ind);
        // `break` and friends may not get stray parentheses around nothing, but a pair is always legal.
        if !e.binds() && (e.prec() < min || self.extra(15)) { format!("({s})") } else { s }
    }
    fn args<'a>(&mut self, items: impl IntoIterator<Item = &'a Expr>, ind: usize) -> String {
        let v: Vec<String> = items.into_iter().map(|a| self.expr(a, 0, ind)).collect();
        let c = if !v.is_empty() && self.extra(20) { "," } else { "" };
        v.join(", ") + c
    }
    /// What stands before a dot. `2.` needs something else than a dot after it.
    fn dotted(&mut self, e: &Expr, ind: usize) -> String {
        let s = self.expr(e, 12, ind);
        if s.ends_with('.') { format!("({s})") } else { s }
    }
    /// The arguments of `println!` and its relatives.
    fn message(&mut self, parts: &[Part], ind: usize) -> String {
        let mut f = String::new();
        let mut args = vec![];
        for p in parts {
            match p {
                Part::Text(t) => f.push_str(&escape(t)),
                Part::Name(v, s) => f.push_str(&format!("{{{}{}}}", var_name(*v), s.text())),
                Part::Arg(a, s) => {
                    f.push_str(&format!("{{{}}}", s.text()));
                    args.push(a);
                }
            }
        }
        let sep = if args.is_empty() { "" } else { ", " };
        format!("\"{f}\"{sep}{}", self.args(args, ind))
    }
    fn last(&mut self, m: &[Part], ind: usize) -> String {
        if m.is_empty() { String::new() } else { format!(", {}", self.message(m, ind)) }
    }
    fn call(&mut self, id: u32, args: &[Expr], ind: usize) -> String {
        let Some(f) = self.fns.get(&id) else { return format!("lost_{id}()") };
        let (name, owner, method) = (f.name.clone(), f.owner, f.method);
        if method && !args.is_empty() {
            let to = match &args[0] {
                Expr::Ref(_, a) => a,
                // The dot follows references by itself.
                Expr::Deref(a) if matches!(**a, Expr::Var(_)) && self.extra(700) => a,
                a => a,
            };
            return format!("{}.{name}({})", self.expr(to, 12, ind), self.args(&args[1..], ind));
        }
        let path = owner.map_or(String::new(), |o| self.struct_name(o) + "::");
        format!("{path}{name}({})", self.args(args, ind))
    }
    fn bare(&mut self, e: &Expr, ind: usize) -> String {
        match e {
            Expr::Lit { v, ty: Ty::F64, suffix, style } => decimal(f64::from_bits(*v as u64), *suffix, *style),
            Expr::Lit { v, ty: Ty::F32, suffix, style } => decimal_f32(f32::from_bits(*v as u32), *suffix, *style),
            Expr::Lit { v, ty, suffix, style } => literal(*v, *ty, *suffix, *style),
            Expr::Bool(b) => b.to_string(),
            Expr::Unit => "()".into(),
            Expr::Var(v) => var_name(*v),
            Expr::Const(c) => self.name(*c),
            Expr::Known(t, k) => format!("{}{}::{}", if *k >= 6 { if *t == Ty::F32 { "std::f32::" } else { "std::f64::" } } else { "" }, if *k >= 6 { "consts" } else { t.name() }, KNOWN[*k as usize]),
            Expr::Neg(a) => format!("-{}", self.expr(a, 11, ind)),
            Expr::Not(a) => format!("!{}", self.expr(a, 11, ind)),
            Expr::Deref(a) => format!("*{}", self.expr(a, 11, ind)),
            Expr::Ref(m, a) => format!("&{}{}", if *m { "mut " } else { "" }, self.expr(a, 11, ind)),
            Expr::Field(a, f) => {
                let part = nth(*f).map_or_else(|| self.name(*f), |n| n.to_string());
                format!("{}.{part}", self.expr(a, 12, ind))
            }
            Expr::Index(a, i) => format!("{}[{}]", self.expr(a, 12, ind), self.expr(i, 0, ind)),
            Expr::Len(a) => format!("{}.len()", self.expr(a, 12, ind)),
            Expr::Clone(a) => format!("{}.clone()", self.dotted(a, ind)),
            Expr::New(s, fields) => {
                let name = self.struct_name(*s);
                let v = fields.iter().map(|(f, a)| (*f, self.expr(a, 0, ind))).collect();
                name + &self.fields(v, false)
            }
            Expr::Variant { ty, id, parts, typed } => {
                let (name, m) = self.maker(*id);
                match m.shape {
                    Shape::Plain => match ty {
                        Ty::O(t) if *typed => format!("{name}::<{}>", self.ty(**t)),
                        _ => name,
                    },
                    Shape::Tuple => {
                        let e = format!("{name}({})", self.args(parts.iter().map(|x| &x.1), ind));
                        match ty {
                            // Tovi refuses types in this call, but a value that borrows from a temporary
                            // may not go through a variable.
                            Ty::Re(r) if *typed && (if *id == OK { r.0 } else { r.1 }).lives() > 0 && !matches!(parts[0].1, Expr::Text(..)) => {
                                format!("{name}::<{}, {}>{}", self.ty(r.0), self.ty(r.1), &e[name.len()..])
                            }
                            Ty::Re(_) if *typed => format!("({{ let e_: {} = {e}; e_ }})", self.ty(*ty)),
                            _ => e,
                        }
                    }
                    Shape::Named => {
                        let v = parts.iter().map(|(f, a)| (*f, self.expr(a, 0, ind))).collect();
                        name + &self.fields(v, false)
                    }
                }
            }
            Expr::Tuple(v) if v.len() == 1 => format!("({},)", self.expr(&v[0], 0, ind)),
            Expr::Tuple(v) => format!("({})", self.args(v, ind)),
            Expr::Match(a, arms) => {
                let pad = "    ".repeat(ind + 1);
                let mut s = format!("match {} {{\n", self.head(a, ind));
                for x in arms {
                    let bar = if self.extra(20) { "| " } else { "" };
                    let guard = x.guard.as_ref().map_or(String::new(), |g| format!(" if {}", self.expr(g, 1, ind + 1)));
                    // `if a { b } else { c } + 1` would end before the `+`.
                    let body = self.lead(&x.body, ind + 1);
                    let comma = if matches!(x.body, Expr::Block(_)) && body.starts_with('{') && !self.extra(300) { "" } else { "," };
                    s.push_str(&format!("{pad}{bar}{}{guard} => {body}{comma}\n", self.pattern(&x.pat)));
                }
                s + &"    ".repeat(ind) + "}"
            }
            Expr::Let(p, a) => {
                // `&&` and `||` would end the value too early.
                let s = self.expr(a, 3, ind);
                format!("let {} = {}", self.pattern(p), if a.bare_struct() { format!("({s})") } else { s })
            }
            Expr::Matches(a, p, g) => {
                let guard = g.as_ref().map_or(String::new(), |g| format!(" if {}", self.expr(g, 1, ind)));
                let (e, p) = (self.expr(a, 0, ind), self.pattern(p));
                // The macro does not take a pattern that begins with dots.
                format!("matches!({e}, {}{guard})", if p.starts_with("..") { format!("({p})") } else { p })
            }
            Expr::Try(a) => format!("{}?", self.expr(a, 12, ind)),
            Expr::Arr(_, items) => format!("[{}]", self.args(items, ind)),
            Expr::Repeat(_, a, n) => format!("[{}; {n}]", self.expr(a, 0, ind)),
            Expr::Char(c, style) => format!("'{}'", quoted(*c, '\'', *style)),
            Expr::Text(t, style) => format!("\"{}\"", t.chars().map(|c| quoted(c, '"', *style)).collect::<String>()),
            Expr::VecOf { ty, items, how, typed } if items.is_empty() => {
                let e = ["Vec::new()", "vec![]", "Vec::with_capacity(3)"][*how as usize % 3];
                if *typed { format!("{{ let e_: Vec<{}> = {e}; e_ }}", self.ty(*ty)) } else { e.into() }
            }
            Expr::VecOf { items, how, .. } => {
                let items = self.args(items, ind);
                match how {
                    1 => format!("Vec::from([{items}])"),
                    2 => format!("[{items}].to_vec()"),
                    _ => format!("vec![{items}]"),
                }
            }
            Expr::VecRep(_, a, n) => format!("vec![{}; {}]", self.expr(a, 0, ind), self.expr(n, 0, ind)),
            Expr::Sub(a, x, y, closed) => {
                let mut end = |e: &Option<Box<Expr>>| e.as_ref().map_or(String::new(), |e| self.expr(e, 1, ind));
                let (x, y) = (end(x), end(y));
                format!("{}[{x}{}{y}]", self.dotted(a, ind), if *closed { "..=" } else { ".." })
            }
            Expr::Meth("+=", v) => format!("{} += {}", self.expr(&v[0], 11, ind), self.expr(&v[1], 1, ind)),
            Expr::Meth(name, v) => format!("{}.{name}({})", self.dotted(&v[0], ind), self.args(&v[1..], ind)),
            Expr::Make(name, v) => format!("String::{name}({})", self.args(v, ind)),
            Expr::Format(parts) => format!("format!({})", self.message(parts, ind)),
            Expr::Bin(op, a, b) => {
                let p = op.prec();
                // Comparisons do not chain.
                let mut l = self.expr(a, if p == 3 { 4 } else { p }, ind);
                // `x as u32 < y` would start generic arguments.
                if matches!(op, Op::Lt | Op::Shl) && INTS.iter().chain(&[Ty::F32, Ty::F64]).any(|t| l.ends_with(&format!("as {}", t.name()))) {
                    l = format!("({l})");
                }
                let (s1, s2) = (self.sp(), self.sp());
                let mut r = self.expr(b, p + 1, ind);
                if e.binds() {
                    // Nobody can put parentheses around the whole.
                    for (s, x) in [(&mut l, a), (&mut r, b)] {
                        if x.bare_struct() && !x.binds() {
                            *s = format!("({s})");
                        }
                    }
                }
                format!("{l}{s1}{}{s2}{r}", op.text())
            }
            Expr::Wrap(op, a, b) => {
                let m = match op {
                    Op::Add => "add",
                    Op::Sub => "sub",
                    _ => "mul",
                };
                format!("{}.wrapping_{m}({})", self.expr(a, 12, ind), self.args([&**b], ind))
            }
            Expr::Math(m, a, b) => format!("{}.{}({})", self.expr(a, 12, ind), MATH[*m as usize], self.args(b.as_deref(), ind)),
            Expr::Cast(a, t) => format!("{} as {}", self.expr(a, 10, ind), t.name()),
            Expr::Call(f, args) => self.call(*f, args, ind),
            Expr::Block(b) => self.block(b, ind),
            Expr::If(c, t, e) => {
                let mut s = format!("if {} {}", self.head(c, ind), self.block(t, ind));
                if let Some(e) = e {
                    s.push_str(" else ");
                    s.push_str(&self.bare(e, ind));
                }
                s
            }
            Expr::Loop(b) => format!("loop {}", self.block(b, ind)),
            Expr::While(c, b) => format!("while {} {}", self.head(c, ind), self.block(b, ind)),
            Expr::For(v, i, b) => {
                let mut first = None;
                let i = match i {
                    Iter::Range(r) => {
                        let (x, mut y) = (self.head(&r.from, ind), self.head(&r.to, ind));
                        // `for i in 0..{` is a range without an end and the body of the loop.
                        if y.starts_with('{') {
                            y = format!("({y})");
                        }
                        let mut s = format!("{x}{}{y}", if r.closed { "..=" } else { ".." });
                        if r.rev || r.step.is_some() {
                            s = format!("({s}){}", if r.rev { ".rev()" } else { "" });
                        }
                        r.step.as_ref().map_or(s.clone(), |n| format!("{s}.step_by({})", self.expr(n, 0, ind)))
                    }
                    Iter::Each(x) => self.head(x, ind),
                    Iter::Refs(how, x, n) => {
                        first = *n;
                        let (pre, post) = REFS[*how as usize];
                        let x = if post.is_empty() { self.expr(x, 11, ind) } else { self.dotted(x, ind) };
                        // `&S { .. }` would end the loop's head too early.
                        let x = if x.contains('{') { format!("({x})") } else { x };
                        format!("{pre}{x}{post}{}", if n.is_some() { ".enumerate()" } else { "" })
                    }
                    Iter::Text(name, v, n) => {
                        first = *n;
                        let x = self.dotted(&v[0], ind);
                        let x = if x.contains('{') { format!("({x})") } else { x };
                        format!("{x}.{name}({})", self.args(&v[1..], ind))
                    }
                };
                let v = first.map_or(var_name(*v), |n| format!("({}, {})", var_name(n), var_name(*v)));
                format!("for {v} in {i} {}", self.block(b, ind))
            }
            Expr::Break(None) => "break".into(),
            Expr::Break(Some(a)) => format!("break {}", self.expr(a, 1, ind)),
            Expr::Continue => "continue".into(),
            Expr::Return(None) => "return".into(),
            Expr::Return(Some(a)) => format!("return {}", self.expr(a, 1, ind)),
            Expr::Assign(p, a) => format!("{} ={}{}", self.expr(p, 11, ind), self.sp(), self.expr(a, 1, ind)),
            Expr::OpAssign(op, p, a) => format!("{} {}= {}", self.expr(p, 11, ind), op.text(), self.expr(a, 1, ind)),
            Expr::Print(out, parts) => {
                let name = format!("{}print{}", if out.err { "e" } else { "" }, if out.line { "ln" } else { "" });
                if parts.is_empty() && out.line && !self.extra(500) { format!("{name}!()") } else { format!("{name}!({})", self.message(parts, ind)) }
            }
            Expr::Assert(c, m) => format!("assert!({}{})", self.args([&**c], ind).trim_end_matches(','), self.last(m, ind)),
            Expr::AssertCmp(eq, a, b, m) => format!("assert_{}!({}{})", if *eq { "eq" } else { "ne" }, self.args([&**a, &**b], ind).trim_end_matches(','), self.last(m, ind)),
            Expr::Panic(m) => {
                let plain = m.iter().all(|p| matches!(p, Part::Text(_)));
                let name = if self.extra(400) { ["unreachable", "todo", "unimplemented"][self.extra(500) as usize + self.extra(500) as usize] } else { "panic" };
                if plain && self.extra(500) { format!("{name}!()") } else { format!("{name}!({})", self.message(m, ind)) }
            }
            Expr::Exit(a) => format!("std::process::exit({})", self.args([&**a], ind)),
        }
    }
}

/// Text as it must appear inside a format string.
fn escape(t: &str) -> String {
    t.chars().map(|c| if "{}".contains(c) { format!("{c}{c}") } else { quoted(c, '"', 0) }).collect()
}

/// A character as it is written between quotes of the kind `q`.
fn quoted(c: char, q: char, style: u8) -> String {
    match c {
        '\\' => "\\\\".into(),
        '\n' => "\\n".into(),
        '\t' => "\\t".into(),
        '\r' => "\\r".into(),
        '\0' => "\\0".into(),
        c if c == q => format!("\\{c}"),
        // Both quotes may be escaped in both places.
        '"' | '\'' if style == 1 => format!("\\{c}"),
        c if style == 2 && c.is_ascii() => format!("\\x{:02x}", c as u32),
        c if style == 1 && !c.is_ascii() || c.is_control() => format!("\\u{{{:x}}}", c as u32),
        c => c.into(),
    }
}

fn group(s: String, n: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % n == 0 {
            out.push('_');
        }
        out.push(c);
    }
    out
}

fn literal(v: u128, ty: Ty, suffix: bool, style: u8) -> String {
    let mut s = match style {
        1 => format!("0x{v:x}"),
        2 => format!("0x{}", group(format!("{v:X}"), 4)),
        3 => format!("0o{v:o}"),
        4 => format!("0b{v:b}"),
        5 => format!("0b{}", group(format!("{v:08b}"), 4)),
        6 => group(v.to_string(), 3),
        7 => format!("00{v}"),
        8 => format!("{v}_"),
        9 => format!("0x_{v:x}"),
        _ => v.to_string(),
    };
    if suffix {
        if style % 2 == 0 && style > 0 && !s.ends_with('_') {
            s.push('_');
        }
        s.push_str(ty.name());
    }
    s
}

/// A literal that reads back as exactly `v`, which is neither negative nor infinite.
fn decimal(v: f64, suffix: bool, style: u8) -> String {
    let s = format!("{v:?}");
    let whole = s.strip_suffix(".0").filter(|w| !w.contains('e'));
    let mut s = match (style, whole) {
        // `2.` needs something else than a name after it.
        (1, Some(w)) if !suffix => format!("{w}."),
        // `2f64`
        (1 | 2, Some(w)) if suffix => w.into(),
        (3, _) => format!("{v:e}"),
        (4, _) => format!("{v:E}"),
        (5, Some(w)) => group(w.into(), 3) + ".0",
        (6, Some(w)) => format!("{w}.0e+0"),
        (7, _) if !s.contains('e') => s + "00",
        (8, Some(w)) => format!("0{w}.0_0"),
        _ => s,
    };
    if suffix {
        s.push_str(if style % 2 == 0 && style > 0 { "_f64" } else { "f64" });
    }
    s
}

fn decimal_f32(v: f32, suffix: bool, style: u8) -> String {
    let s = format!("{v:?}");
    let whole = s.strip_suffix(".0").filter(|w| !w.contains('e'));
    let mut s = match (style, whole) {
        (1, Some(w)) if !suffix => format!("{w}."),
        (1 | 2, Some(w)) if suffix => w.into(),
        (3, _) => format!("{v:e}"),
        (4, _) => format!("{v:E}"),
        (5, Some(w)) => group(w.into(), 3) + ".0",
        (6, Some(w)) => format!("{w}.0e+0"),
        (7, _) if !s.contains('e') => s + "00",
        (8, Some(w)) => format!("0{w}.0_0"),
        _ => s,
    };
    if suffix {
        s.push_str(if style % 2 == 0 && style > 0 { "_f32" } else { "f32" });
    }
    s
}
